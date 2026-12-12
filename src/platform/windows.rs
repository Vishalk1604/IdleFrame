//! Windows backend: one child window per monitor, placed in the desktop's
//! wallpaper layer (behind the icons), painted with plain GDI from our own
//! pixel buffers. No GPU, no compositor work beyond a dirty-rect blit.
//!
//! Desktop layering differs by Windows build:
//! * up to 23H2: Progman spawns a separate WorkerW behind the icon layer; we
//!   become children of that WorkerW.
//! * 24H2 and later: the WorkerW lives inside Progman. We become layered
//!   children of Progman, ordered below the icon view (SHELLDLL_DefView) and
//!   above the WorkerW that paints the normal wallpaper.

use crate::canvas::{Canvas, Rect};
use crate::layout::Monitor;
use crate::render::Screen;
use crate::App;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct Wall {
    hwnd: HWND,
    mon: Monitor,
    screen: Screen,
    covered: bool,
}

thread_local! {
    static WALLS: RefCell<Vec<Wall>> = const { RefCell::new(Vec::new()) };
    static REBUILD_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    static RELOAD: Cell<bool> = const { Cell::new(false) };
    static WAKE: Cell<bool> = const { Cell::new(false) };
    static THEME_PICK: Cell<Option<usize>> = const { Cell::new(None) };
    static THEME_NOW: Cell<usize> = const { Cell::new(0) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

static HOST: AtomicIsize = AtomicIsize::new(0);

const WM_TRAY: u32 = WM_APP + 1;
const ID_RELOAD: usize = 1;
const ID_QUIT: usize = 2;
const ID_THEME0: usize = 100;

fn schedule_rebuild(ms: u64) {
    REBUILD_AT.with(|r| r.set(Some(Instant::now() + Duration::from_millis(ms))));
}

// ------------------------------------------------------------------ painting

unsafe fn blit(hdc: HDC, cv: &Canvas, r: Rect) {
    let r = r.intersect(&cv.bounds());
    if r.is_empty() {
        return;
    }
    let mut bmi: BITMAPINFO = std::mem::zeroed();
    bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = cv.w;
    bmi.bmiHeader.biHeight = -r.h; // top-down band of full-width rows
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let band = cv.px.as_ptr().add((r.y * cv.w) as usize);
    SetDIBitsToDevice(
        hdc,
        r.x,
        r.y,
        r.w as u32,
        r.h as u32,
        r.x,
        0,
        0,
        r.h as u32,
        band as *const c_void,
        &bmi,
        DIB_RGB_COLORS,
    );
}

unsafe extern "system" fn wall_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            WALLS.with(|w| {
                if let Ok(walls) = w.try_borrow() {
                    if let Some(wall) = walls.iter().find(|x| x.hwnd == hwnd) {
                        let rc = ps.rcPaint;
                        blit(
                            hdc,
                            &wall.screen.canvas,
                            Rect::new(rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top),
                        );
                    }
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_WINDOWPOSCHANGING => {
            // top-level fallback mode: always stay at the bottom
            if GetParent(hwnd).is_null() {
                let wpos = &mut *(lp as *mut WINDOWPOS);
                wpos.hwndInsertAfter = HWND_BOTTOM;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let tb = TASKBAR_CREATED.with(|t| t.get());
    if msg == tb && tb != 0 {
        // Explorer restarted: the desktop windows we lived in are gone.
        add_tray(hwnd);
        schedule_rebuild(1500);
        return 0;
    }
    match msg {
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            schedule_rebuild(800);
            0
        }
        WM_SETTINGCHANGE => {
            // work area (taskbar moved/resized) or wallpaper changed
            if wp == SPI_SETWORKAREA as usize || wp == SPI_SETDESKWALLPAPER as usize {
                schedule_rebuild(800);
            }
            0
        }
        WM_TRAY => {
            let ev = (lp & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU || ev == WM_LBUTTONUP {
                let menu = CreatePopupMenu();
                let r = wide("Reload config");
                let q = wide("Quit IdleFrame");
                let sub = CreatePopupMenu();
                let cur = THEME_NOW.with(|t| t.get());
                for (i, (_, label)) in crate::theme::THEMES.iter().enumerate() {
                    let l = wide(label);
                    let flags = if i == cur { MF_STRING | MF_CHECKED } else { MF_STRING };
                    AppendMenuW(sub, flags, ID_THEME0 + i, l.as_ptr());
                }
                let tl = wide("Theme");
                AppendMenuW(menu, MF_POPUP, sub as usize, tl.as_ptr());
                AppendMenuW(menu, MF_STRING, ID_RELOAD, r.as_ptr());
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                AppendMenuW(menu, MF_STRING, ID_QUIT, q.as_ptr());
                let mut pt = POINT { x: 0, y: 0 };
                GetCursorPos(&mut pt);
                SetForegroundWindow(hwnd);
                let cmd = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    pt.x,
                    pt.y,
                    0,
                    hwnd,
                    std::ptr::null(),
                );
                DestroyMenu(menu);
                match cmd as usize {
                    ID_RELOAD => {
                        RELOAD.with(|r| r.set(true));
                        schedule_rebuild(0);
                    }
                    ID_QUIT => {
                        DestroyWindow(hwnd);
                    }
                    c if c >= ID_THEME0 && c < ID_THEME0 + crate::theme::THEMES.len() => {
                        THEME_PICK.with(|t| t.set(Some(c - ID_THEME0)));
                        schedule_rebuild(0);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn add_tray(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
    let tip = wide("IdleFrame");
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn remove_tray(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe extern "system" fn on_foreground(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    WAKE.with(|w| w.set(true));
}

unsafe extern "system" fn on_ctrl(_: u32) -> BOOL {
    let h = HOST.load(Ordering::SeqCst);
    if h != 0 {
        PostMessageW(h as HWND, WM_CLOSE, 0, 0);
    }
    1
}

// ------------------------------------------------------------------ monitors

unsafe extern "system" fn enum_mon(hm: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let out = &mut *(data as *mut Vec<Monitor>);
    let mut mi: MONITORINFOEXW = std::mem::zeroed();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hm, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO) != 0 {
        let r = mi.monitorInfo.rcMonitor;
        let w = mi.monitorInfo.rcWork;
        let end = mi
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(mi.szDevice.len());
        out.push(Monitor {
            id: String::from_utf16_lossy(&mi.szDevice[..end]),
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
            work: Rect::new(
                w.left - r.left,
                w.top - r.top,
                w.right - w.left,
                w.bottom - w.top,
            ),
            primary: mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    1
}

pub fn monitors() -> Vec<Monitor> {
    let mut v: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(enum_mon),
            &mut v as *mut _ as LPARAM,
        );
    }
    crate::layout::sort_monitors(&mut v);
    v
}

// ------------------------------------------------------------------ desktop layer

#[derive(Clone, Copy)]
enum Host {
    /// pre-24H2: children of the WorkerW behind the icons
    WorkerW(HWND),
    /// 24H2+: layered children of Progman, between DefView and WorkerW
    Progman {
        progman: HWND,
        defview: HWND,
        workerw: HWND,
    },
    /// couldn't find the desktop: bottom-most top-level windows
    TopLevel,
}

unsafe extern "system" fn find_defview_parent(top: HWND, data: LPARAM) -> BOOL {
    let shell = wide("SHELLDLL_DefView");
    if !FindWindowExW(top, std::ptr::null_mut(), shell.as_ptr(), std::ptr::null()).is_null() {
        *(data as *mut HWND) = top;
        return 0;
    }
    1
}

unsafe fn find_host() -> Host {
    let progman_c = wide("Progman");
    let workerw_c = wide("WorkerW");
    let defview_c = wide("SHELLDLL_DefView");
    let progman = FindWindowW(progman_c.as_ptr(), std::ptr::null());
    if progman.is_null() {
        return Host::TopLevel;
    }
    // Ask Progman to create the wallpaper WorkerW.
    let mut res: usize = 0;
    SendMessageTimeoutW(progman, 0x052C, 0xD, 0x1, SMTO_NORMAL, 1000, &mut res);
    SendMessageTimeoutW(progman, 0x052C, 0, 0, SMTO_NORMAL, 1000, &mut res);

    // 24H2+: DefView and WorkerW are both children of Progman.
    let dv = FindWindowExW(
        progman,
        std::ptr::null_mut(),
        defview_c.as_ptr(),
        std::ptr::null(),
    );
    if !dv.is_null() {
        let ww = FindWindowExW(
            progman,
            std::ptr::null_mut(),
            workerw_c.as_ptr(),
            std::ptr::null(),
        );
        if !ww.is_null() {
            return Host::Progman {
                progman,
                defview: dv,
                workerw: ww,
            };
        }
    }
    // Legacy: the top-level window holding DefView, then the WorkerW after it.
    let mut top: HWND = std::ptr::null_mut();
    EnumWindows(Some(find_defview_parent), &mut top as *mut HWND as LPARAM);
    if !top.is_null() {
        let ww = FindWindowExW(
            std::ptr::null_mut(),
            top,
            workerw_c.as_ptr(),
            std::ptr::null(),
        );
        if !ww.is_null() {
            return Host::WorkerW(ww);
        }
    }
    Host::TopLevel
}

unsafe fn host_parent(h: Host) -> HWND {
    match h {
        Host::WorkerW(w) => w,
        Host::Progman { progman, .. } => progman,
        Host::TopLevel => std::ptr::null_mut(),
    }
}

unsafe fn refresh_wallpaper() {
    let mut buf = [0u16; 520];
    if SystemParametersInfoW(
        SPI_GETDESKWALLPAPER,
        buf.len() as u32,
        buf.as_mut_ptr() as *mut c_void,
        0,
    ) != 0
        && buf[0] != 0
    {
        SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, buf.as_mut_ptr() as *mut c_void, 0);
    }
}

struct Backend {
    host: Host,
    hinst: HINSTANCE,
    class: Vec<u16>,
}

impl Backend {
    unsafe fn destroy_walls(&self) {
        let hwnds: Vec<HWND> = WALLS.with(|w| w.borrow_mut().drain(..).map(|x| x.hwnd).collect());
        for h in hwnds {
            DestroyWindow(h);
        }
    }

    unsafe fn build(&mut self, app: &mut App) {
        let cur = crate::theme::THEMES.iter().position(|t| t.0 == app.theme.name).unwrap_or(0);
        THEME_NOW.with(|t| t.set(cur));
        self.destroy_walls();
        let mons = monitors();
        self.host = find_host();
        let parent = host_parent(self.host);
        let screens = app.build_screens(&mons);
        let mut walls = Vec::new();
        let mut last: HWND = std::ptr::null_mut();
        for (m, screen) in mons.into_iter().zip(screens) {
            let mut pt = POINT { x: m.x, y: m.y };
            let (style, ex) = match self.host {
                Host::TopLevel => (WS_POPUP | WS_VISIBLE, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE),
                Host::Progman { .. } => (
                    WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS,
                    WS_EX_LAYERED | WS_EX_NOACTIVATE,
                ),
                Host::WorkerW(_) => (WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS, WS_EX_NOACTIVATE),
            };
            if !parent.is_null() {
                ScreenToClient(parent, &mut pt);
            }
            let title = wide("IdleFrame");
            let hwnd = CreateWindowExW(
                ex,
                self.class.as_ptr(),
                title.as_ptr(),
                style,
                pt.x,
                pt.y,
                m.w,
                m.h,
                parent,
                std::ptr::null_mut(),
                self.hinst,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                crate::log(&format!(
                    "CreateWindowExW failed for {} (error {})",
                    m.id,
                    GetLastError()
                ));
                continue;
            }
            match self.host {
                Host::Progman { defview, .. } => {
                    SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                    SetWindowPos(
                        hwnd,
                        defview,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                Host::TopLevel => {
                    SetWindowPos(
                        hwnd,
                        HWND_BOTTOM,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
                _ => {}
            }
            last = hwnd;
            walls.push(Wall {
                hwnd,
                mon: m,
                screen,
                covered: false,
            });
        }
        if let Host::Progman { workerw, .. } = self.host {
            if !last.is_null() {
                // The normal wallpaper's WorkerW goes to the very bottom of
                // Progman's children, below every one of our windows. (Putting
                // it just below the last one hid the first monitor's window.)
                SetWindowPos(
                    workerw,
                    HWND_BOTTOM,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
        let kind = match self.host {
            Host::WorkerW(_) => "WorkerW (legacy)",
            Host::Progman { .. } => "Progman (24H2+)",
            Host::TopLevel => "top-level fallback",
        };
        crate::log(&format!("attached {} wall(s) via {kind}", walls.len()));
        WALLS.with(|w| *w.borrow_mut() = walls);
        // first frame
        self.render(app, true);
    }

    unsafe fn update_covered(&self, pause: bool) {
        let fg = GetForegroundWindow();
        let mut cover: Option<RECT> = None;
        if pause && !fg.is_null() {
            let mut cls = [0u16; 64];
            let n = GetClassNameW(fg, cls.as_mut_ptr(), cls.len() as i32) as usize;
            let name = String::from_utf16_lossy(&cls[..n]);
            let shell = matches!(
                name.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "NotifyIconOverflowWindow"
            );
            if !shell && IsWindowVisible(fg) != 0 && IsIconic(fg) == 0 {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(fg, &mut r);
                cover = Some(r);
                if IsZoomed(fg) != 0 {
                    // maximised: covers its monitor's work area
                    let hm = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                    let mut mi: MONITORINFO = std::mem::zeroed();
                    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                    GetMonitorInfoW(hm, &mut mi);
                    cover = Some(mi.rcMonitor);
                }
            }
        }
        WALLS.with(|w| {
            for wall in w.borrow_mut().iter_mut() {
                wall.covered = match cover {
                    Some(r) => {
                        let m = &wall.mon;
                        // covered if the window spans at least the work area of this monitor
                        let wx = m.x + m.work.x;
                        let wy = m.y + m.work.y;
                        r.left <= wx
                            && r.top <= wy
                            && r.right >= wx + m.work.w
                            && r.bottom >= wy + m.work.h
                    }
                    None => false,
                };
            }
        });
    }

    unsafe fn render(&self, app: &mut App, full: bool) {
        let jobs: Vec<(HWND, Vec<Rect>)> = WALLS.with(|w| {
            let mut walls = w.borrow_mut();
            walls
                .iter_mut()
                .filter(|wall| full || !wall.covered)
                .map(|wall| {
                    let dirty = app.render(&mut wall.screen);
                    (
                        wall.hwnd,
                        if full {
                            vec![wall.screen.canvas.bounds()]
                        } else {
                            dirty
                        },
                    )
                })
                .collect()
        });
        for (hwnd, rects) in jobs {
            let hdc = GetDC(hwnd);
            if hdc.is_null() {
                continue;
            }
            WALLS.with(|w| {
                if let Some(wall) = w.borrow().iter().find(|x| x.hwnd == hwnd) {
                    for r in &rects {
                        blit(hdc, &wall.screen.canvas, *r);
                    }
                }
            });
            ReleaseDC(hwnd, hdc);
        }
    }

    unsafe fn healthy(&self) -> bool {
        let parent = host_parent(self.host);
        if !parent.is_null() && IsWindow(parent) == 0 {
            return false;
        }
        WALLS.with(|w| w.borrow().iter().all(|x| IsWindow(x.hwnd) != 0))
    }
}

pub fn run(mut app: App) {
    unsafe {
        let name = wide("Local\\IdleFrame.Singleton");
        let _mutex = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            crate::log("IdleFrame is already running");
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Be a good neighbour: low priority and EcoQoS (efficiency mode).
        let proc_ = GetCurrentProcess();
        SetPriorityClass(proc_, BELOW_NORMAL_PRIORITY_CLASS);
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        SetProcessInformation(
            proc_,
            ProcessPowerThrottling,
            &state as *const _ as *const c_void,
            std::mem::size_of_val(&state) as u32,
        );

        let hinst = GetModuleHandleW(std::ptr::null());
        let wall_class = wide("IdleFrameWall");
        let host_class = wide("IdleFrameHost");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wall_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = wall_class.as_ptr();
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        wc.lpfnWndProc = Some(host_proc);
        wc.lpszClassName = host_class.as_ptr();
        RegisterClassW(&wc);

        let tb = wide("TaskbarCreated");
        TASKBAR_CREATED.with(|t| t.set(RegisterWindowMessageW(tb.as_ptr())));

        // Hidden top-level window: receives display/setting broadcasts and the tray.
        let title = wide("IdleFrame Host");
        let host = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            host_class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        HOST.store(host as isize, Ordering::SeqCst);
        SetConsoleCtrlHandler(Some(on_ctrl), 1);
        add_tray(host);
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            std::ptr::null_mut(),
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );

        let mut be = Backend {
            host: Host::TopLevel,
            hinst,
            class: wall_class.clone(),
        };
        app.tick();
        be.build(&mut app);
        let mut last_mons = monitors();
        let mut next_mon_check = Instant::now() + Duration::from_secs(5);
        let mut next_tick = Instant::now();

        let mut msg: MSG = std::mem::zeroed();
        'outer: loop {
            let now = Instant::now();
            if let Some(t) = REBUILD_AT.with(|r| r.get()) {
                if now >= t {
                    REBUILD_AT.with(|r| r.set(None));
                    if RELOAD.with(|r| r.replace(false)) {
                        app.reload_config();
                    }
                    if let Some(i) = THEME_PICK.with(|t| t.take()) {
                        app.set_theme(crate::theme::THEMES[i].0);
                    }
                    be.build(&mut app);
                    last_mons = monitors();
                }
            }
            if now >= next_mon_check {
                next_mon_check = now + Duration::from_secs(5);
                let m = monitors();
                if m != last_mons || !be.healthy() {
                    schedule_rebuild(300);
                }
            }
            let woke = WAKE.with(|w| w.replace(false));
            if now >= next_tick || woke {
                if now >= next_tick {
                    app.tick();
                    if app.take_rebuild() {
                        schedule_rebuild(0);
                    }
                }
                be.update_covered(app.cfg.pause_when_covered);
                be.render(&mut app, false);
                let iv = app.cfg.interval_ms.clamp(250, 60_000);
                let ms = if iv == 1000 {
                    // align to the wall clock so seconds tick on time
                    1000 - chrono::Local::now().timestamp_subsec_millis().min(999) as u64 + 8
                } else {
                    iv
                };
                next_tick = Instant::now() + Duration::from_millis(ms);
            }
            let mut wait = next_tick.saturating_duration_since(Instant::now());
            if let Some(t) = REBUILD_AT.with(|r| r.get()) {
                wait = wait.min(t.saturating_duration_since(Instant::now()));
            }
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, wait.as_millis() as u32, QS_ALLINPUT);
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if !hook.is_null() {
            UnhookWinEvent(hook);
        }
        be.destroy_walls();
        remove_tray(host);
        refresh_wallpaper();
    }
}

/// Start with Windows (current user only).
pub fn set_autostart(enable: bool) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        let name = wide("IdleFrame");
        if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let val = wide(&format!("\"{}\"", exe.display()));
            let r = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                val.as_ptr() as *const c_void,
                (val.len() * 2) as u32,
            );
            if r != 0 {
                return Err(format!("registry error {r}"));
            }
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
        }
    }
    Ok(())
}

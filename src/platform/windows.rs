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

use crate::canvas::{mix, Canvas, Rect};
use super::win_settings::SettingsWindow;
use crate::layout::{Monitor, Widget};
use crate::render::Screen;
use crate::ui::Action;
use crate::App;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub(super) fn wide(s: &str) -> Vec<u16> {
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
    static WAKE: Cell<bool> = const { Cell::new(false) };
    static COMMAND: Cell<usize> = const { Cell::new(0) };
    static MENU: Cell<MenuState> = const { Cell::new(MenuState { theme: 0, paused: false }) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

#[derive(Clone, Copy)]
struct MenuState {
    theme: usize,
    paused: bool,
}

static HOST: AtomicIsize = AtomicIsize::new(0);

const WM_TRAY: u32 = WM_APP + 1;
/// Sent by a second launch of the exe: show the settings window.
const WM_SHOW_SETTINGS: u32 = WM_APP + 2;

const ID_SETTINGS: usize = 1;
const ID_QUIT: usize = 2;
const ID_PAUSE: usize = 3;
const ID_AUTOSTART: usize = 4;
const ID_CARDS: usize = 5;
const ID_UPDATES: usize = 6;
const ID_THEME0: usize = 100;
const ID_DISPLAY0: usize = 200;
const ID_DISPLAY_TAB: usize = 7;
const ID_DISPLAY_RESET: usize = 8;

const RELEASES_URL: &str = "https://github.com/Vishalk1604/IdleFrame/releases";

fn schedule_rebuild(ms: u64) {
    REBUILD_AT.with(|r| r.set(Some(Instant::now() + Duration::from_millis(ms))));
}

// ------------------------------------------------------------------ painting

pub(super) unsafe fn blit(hdc: HDC, cv: &Canvas, r: Rect) {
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
            if ev == WM_LBUTTONUP {
                COMMAND.with(|c| c.set(ID_SETTINGS));
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                let cmd = tray_menu(hwnd);
                if cmd != 0 {
                    COMMAND.with(|c| c.set(cmd));
                }
            }
            0
        }
        WM_SHOW_SETTINGS => {
            COMMAND.with(|c| c.set(ID_SETTINGS));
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

unsafe fn tray_menu(hwnd: HWND) -> usize {
    let st = MENU.with(|m| m.get());
    let menu = CreatePopupMenu();
    let item = |m: HMENU, flags: u32, id: usize, text: &str| {
        let t = wide(text);
        AppendMenuW(m, MF_STRING | flags, id, t.as_ptr());
    };
    let check = |on: bool| if on { MF_CHECKED } else { 0 };
    let sep = |m: HMENU| AppendMenuW(m, MF_SEPARATOR, 0, std::ptr::null());
    item(menu, 0, ID_SETTINGS, "Settings…");
    let sub = CreatePopupMenu();
    for (i, entry) in crate::theme::THEMES.iter().enumerate() {
        item(sub, check(i == st.theme), ID_THEME0 + i, entry.title);
    }
    let tl = wide("Theme");
    AppendMenuW(menu, MF_POPUP, sub as usize, tl.as_ptr());
    // saved display modes, one click each
    let dsub = CreatePopupMenu();
    let modes = crate::display::Displays::load();
    let now = super::display::current().map(|c| c.0);
    let active = now.as_ref().and_then(|n| modes.matching(n));
    for (i, p) in modes.profiles.iter().enumerate().take(50) {
        item(dsub, check(Some(i) == active), ID_DISPLAY0 + i, &p.name);
    }
    if !modes.profiles.is_empty() {
        sep(dsub);
    }
    item(dsub, 0, ID_DISPLAY_RESET, "Reset screens (fixes a stuck or sideways pointer)");
    item(dsub, 0, ID_DISPLAY_TAB, "Set up display modes…");
    let dl = wide("Display mode");
    AppendMenuW(menu, MF_POPUP, dsub as usize, dl.as_ptr());
    sep(menu);
    item(menu, check(st.paused), ID_PAUSE, "Pause updates");
    item(menu, check(autostart_enabled()), ID_AUTOSTART, "Start with Windows");
    item(menu, 0, ID_CARDS, "Open card pictures folder");
    item(menu, 0, ID_UPDATES, "Check for updates");
    sep(menu);
    item(menu, 0, ID_QUIT, "Quit IdleFrame");
    SetMenuDefaultItem(menu, ID_SETTINGS as u32, 0);
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null());
    DestroyMenu(menu);
    cmd as usize
}

/// The exe's own icon (resource 1) at the given pixel size.
pub(super) unsafe fn load_icon(hinst: HINSTANCE, size: i32) -> HICON {
    let h = LoadImageW(hinst, 1 as *const u16, IMAGE_ICON, size, size, LR_DEFAULTCOLOR) as HICON;
    if h.is_null() {
        LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
    } else {
        h
    }
}

unsafe fn open_path(target: &str) {
    let verb = wide("open");
    let t = wide(target);
    ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), t.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
}

fn on_battery() -> bool {
    unsafe {
        let mut p: SYSTEM_POWER_STATUS = std::mem::zeroed();
        GetSystemPowerStatus(&mut p) != 0 && p.ACLineStatus == 0
    }
}

/// True if the mouse is over the bare desktop (not another window).
unsafe fn over_desktop(pt: POINT) -> bool {
    let w = WindowFromPoint(pt);
    if w.is_null() {
        return false;
    }
    let root = GetAncestor(w, GA_ROOT);
    let mut cls = [0u16; 64];
    let n = GetClassNameW(root, cls.as_mut_ptr(), cls.len() as i32) as usize;
    matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Progman" | "WorkerW" | "IdleFrameWall")
}

/// The tile under the mouse, as (wall index, widget).
unsafe fn tile_under_mouse() -> Option<(usize, Widget)> {
    let mut pt = POINT { x: 0, y: 0 };
    if GetCursorPos(&mut pt) == 0 {
        return None;
    }
    let found = WALLS.with(|w| {
        w.borrow().iter().enumerate().find_map(|(i, wall)| {
            let (x, y) = (pt.x - wall.mon.x, pt.y - wall.mon.y);
            wall.screen
                .layout
                .widgets
                .iter()
                .find(|(k, r)| !matches!(k, Widget::Card | Widget::Clock) && x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
                .map(|(k, _)| (i, *k))
        })
    })?;
    over_desktop(pt).then_some(found)
}

unsafe fn add_tray(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = load_icon(GetModuleHandleW(std::ptr::null()), GetSystemMetrics(SM_CXSMICON));
    let tip = wide("IdleFrame");
    nid.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

/// A balloon from the tray icon.
unsafe fn notify(hwnd: HWND, title: &str, text: &str) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_INFO;
    let t = wide(title);
    let n = t.len().min(nid.szInfoTitle.len());
    nid.szInfoTitle[..n].copy_from_slice(&t[..n]);
    let b = wide(text);
    let n = b.len().min(nid.szInfo.len() - 1);
    nid.szInfo[..n].copy_from_slice(&b[..n]);
    Shell_NotifyIconW(NIM_MODIFY, &nid);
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

#[derive(Clone, Copy, PartialEq)]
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

    /// Redraw everything for new settings, cross-fading from what is on screen.
    /// The windows are kept, so nothing flashes.
    unsafe fn restyle(&mut self, app: &mut App) {
        let mons = monitors();
        let same = WALLS.with(|w| w.borrow().iter().map(|x| &x.mon).eq(mons.iter()));
        if !same || !self.healthy() {
            self.build(app);
            return;
        }
        let mut next = app.build_screens(&mons);
        for s in next.iter_mut() {
            app.render(s);
        }
        let targets: Vec<(HWND, bool)> = WALLS.with(|w| w.borrow().iter().map(|x| (x.hwnd, x.covered)).collect());
        const STEPS: u32 = 10;
        let fade = if app.cfg.motion { STEPS } else { 0 };
        for step in 1..fade {
            let a = step * 255 / STEPS;
            let started = Instant::now();
            for (i, (hwnd, covered)) in targets.iter().enumerate() {
                if *covered {
                    continue;
                }
                let mixed = WALLS.with(|w| {
                    let walls = w.borrow();
                    let old = &walls[i].screen.canvas;
                    let mut cv = Canvas::new(old.w, old.h);
                    for (p, (o, n)) in cv.px.iter_mut().zip(old.px.iter().zip(&next[i].canvas.px)) {
                        *p = mix(*o, *n, a);
                    }
                    cv
                });
                let hdc = GetDC(*hwnd);
                if !hdc.is_null() {
                    blit(hdc, &mixed, mixed.bounds());
                    ReleaseDC(*hwnd, hdc);
                }
            }
            std::thread::sleep(Duration::from_millis(22).saturating_sub(started.elapsed()));
        }
        WALLS.with(|w| {
            for (wall, screen) in w.borrow_mut().iter_mut().zip(next) {
                wall.screen = screen;
            }
        });
        for (i, (hwnd, _)) in targets.iter().enumerate() {
            let hdc = GetDC(*hwnd);
            if !hdc.is_null() {
                WALLS.with(|w| blit(hdc, &w.borrow()[i].screen.canvas, w.borrow()[i].screen.canvas.bounds()));
                ReleaseDC(*hwnd, hdc);
            }
        }
    }

    /// After a display or desktop change that left the screens as they were:
    /// put the windows back in place and repaint. False if they have to be
    /// rebuilt.
    unsafe fn settle(&self, mons: &[Monitor]) -> bool {
        let same = WALLS.with(|w| w.borrow().iter().map(|x| &x.mon).eq(mons.iter()));
        if mons.is_empty() || !same || !self.healthy() || find_host() != self.host {
            return false;
        }
        let parent = host_parent(self.host);
        WALLS.with(|w| {
            for wall in w.borrow().iter() {
                let mut pt = POINT { x: wall.mon.x, y: wall.mon.y };
                if !parent.is_null() {
                    ScreenToClient(parent, &mut pt);
                }
                let (after, keep) = match self.host {
                    Host::Progman { defview, .. } => (defview, 0),
                    Host::TopLevel => (HWND_BOTTOM, 0),
                    Host::WorkerW(_) => (std::ptr::null_mut(), SWP_NOZORDER),
                };
                SetWindowPos(wall.hwnd, after, pt.x, pt.y, wall.mon.w, wall.mon.h, SWP_NOACTIVATE | keep);
                InvalidateRect(wall.hwnd, std::ptr::null(), 0);
            }
        });
        if let Host::Progman { workerw, .. } = self.host {
            SetWindowPos(workerw, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        true
    }

    unsafe fn build(&mut self, app: &mut App) {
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

    /// Which walls are behind a full-screen window; true if all are.
    unsafe fn update_covered(&self, pause: bool) -> bool {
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
            !w.borrow().is_empty() && w.borrow().iter().all(|x| x.covered)
        })
    }

    unsafe fn render(&self, app: &mut App, full: bool) {
        self.render_some(app, full, &|_, _| true);
    }

    unsafe fn render_some(&self, app: &mut App, full: bool, which: &dyn Fn(usize, Widget) -> bool) {
        let jobs: Vec<(HWND, Vec<Rect>)> = WALLS.with(|w| {
            let mut walls = w.borrow_mut();
            walls
                .iter_mut()
                .enumerate()
                .filter(|(_, wall)| full || !wall.covered)
                .map(|(i, wall)| {
                    let dirty = app.render_some(&mut wall.screen, &|k| which(i, k));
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

/// Be a good neighbour: low priority and EcoQoS (efficiency mode).
unsafe fn go_quiet() {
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
}

pub fn run(mut app: App, mut want_settings: bool) {
    let started = Instant::now();
    unsafe {
        let name = wide("Local\\IdleFrame.Singleton");
        let _mutex = CreateMutexW(std::ptr::null(), 1, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // a second launch just brings up the settings of the first one
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let cls = wide("IdleFrameHost");
            let other = FindWindowW(cls.as_ptr(), std::ptr::null());
            if !other.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(other, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(other, WM_SHOW_SETTINGS, 0, 0);
            }
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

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
        // the sensors can take seconds to open on a cold start: they do that
        // on their own thread while the wallpaper goes up
        app.open_sensors();
        // show the wallpaper now if its art is cached; otherwise prepare it
        // in the background first
        let startup_art = if app.art_ready(&monitors()) {
            be.build(&mut app);
            crate::log(&format!("wallpaper up in {} ms", started.elapsed().as_millis()));
            None
        } else {
            Some((app.prewarm(&monitors()), true))
        };
        refresh_autostart();
        // the tint of the display mode last switched to
        if let Some(t) = crate::display::Displays::load().active_tint {
            super::tint::set(Some(t));
        }
        // clean copies of the theme art, for use anywhere else
        std::thread::spawn(|| {
            crate::rt::idle_priority();
            crate::plates::export_clean();
        });
        if !crate::config::settings_path().exists() {
            // first run: show the settings so people know they are there
            app.set("welcomed", toml::Value::Boolean(true));
            want_settings = true;
        }

        let mut settings: Option<SettingsWindow> = None;
        let mut paused = false;
        let mut restyle = false;
        let mut want_tab: Option<u8> = None;
        let mut hover: Option<(usize, Widget, f32)> = None;
        let mut last_mons = monitors();
        let mut next_mon_check = Instant::now() + Duration::from_secs(5);
        let mut next_tick = Instant::now();
        let mut next_hover = Instant::now();
        let mut battery = on_battery();
        let mut hidden = false; // every screen is behind a full-screen window

        let mut msg: MSG = std::mem::zeroed();
        // art being ray traced in the background: (finished, then rebuild rather than restyle)
        let mut art: Option<(std::sync::Arc<std::sync::atomic::AtomicBool>, bool)> = startup_art;
        // full speed until everything is up, then low priority and EcoQoS
        let mut quiet = false;
        'outer: loop {
            let arrived = app.sensors_arrived();
            if !quiet && !app.opening() && art.is_none() {
                quiet = true;
                go_quiet();
            }
            let theme = crate::theme::THEMES.iter().position(|t| t.name == app.theme.name).unwrap_or(0);
            MENU.with(|m| m.set(MenuState { theme, paused }));
            let motion = app.cfg.motion && !(battery && app.cfg.battery_saver) && !paused;

            // ---- commands from the tray menu and the settings window
            let mut action = settings.as_mut().and_then(|w| w.take_click());
            match COMMAND.with(|c| c.replace(0)) {
                ID_SETTINGS => want_settings = true,
                ID_DISPLAY_RESET => {
                    if let Err(e) = super::display::reset() {
                        crate::log(&format!("reset screens: {e}"));
                        notify(host, "Couldn't reset the screens", &e);
                    }
                }
                ID_DISPLAY_TAB => {
                    want_settings = true;
                    want_tab = Some(1);
                }
                c if (ID_DISPLAY0..ID_DISPLAY0 + 50).contains(&c) => {
                    let modes = crate::display::Displays::load();
                    if let Some(p) = modes.profiles.get(c - ID_DISPLAY0) {
                        if let Err(e) = super::display::apply(p) {
                            crate::log(&format!("display mode \"{}\": {e}", p.name));
                            notify(host, "Couldn't switch display mode", &format!("{}: {e}", p.name));
                        }
                    }
                }
                ID_QUIT => action = Some(Action::Quit),
                ID_PAUSE => paused = !paused,
                ID_AUTOSTART => action = Some(Action::Autostart(!autostart_enabled())),
                ID_CARDS => action = Some(Action::OpenCards),
                ID_UPDATES => action = Some(Action::Updates),
                c if c >= ID_THEME0 && c < ID_THEME0 + crate::theme::THEMES.len() => {
                    let name = crate::theme::THEMES[c - ID_THEME0].name;
                    action = Some(Action::Set("theme", toml::Value::String(name.into())));
                }
                _ => {}
            }
            match action {
                Some(Action::Set(key, value)) => {
                    app.set(key, value);
                    restyle = true;
                    if let Some(w) = settings.as_mut() {
                        w.refresh();
                        w.update(&mut app); // show the new state before the fade
                    }
                }
                Some(Action::Autostart(on)) => {
                    if let Err(e) = set_autostart(on) {
                        crate::log(&format!("autostart: {e}"));
                    }
                    if let Some(w) = settings.as_mut() {
                        w.refresh();
                    }
                }
                Some(Action::OpenRenders) => {
                    crate::plates::export_clean();
                    open_path(&crate::plates::folder().to_string_lossy());
                }
                Some(Action::OpenCards) => {
                    let d = crate::config::cards_dir(&app.cfg);
                    let _ = std::fs::create_dir_all(&d);
                    open_path(&d.to_string_lossy());
                }
                Some(Action::OpenConfig) => {
                    let d = crate::config::config_dir();
                    let _ = std::fs::create_dir_all(&d);
                    open_path(&d.to_string_lossy());
                }
                Some(Action::Updates) => open_path(RELEASES_URL),
                Some(Action::Quit) => {
                    DestroyWindow(host);
                }
                // handled inside the settings window
                Some(Action::Category(_) | Action::Tab(_) | Action::Ui(_) | Action::ApplyDisplay(_) | Action::KeepDisplay | Action::RevertDisplay) => {}
                None => {}
            }
            if std::mem::take(&mut want_settings) {
                match settings.as_ref() {
                    Some(w) if !w.closed() => w.focus(),
                    _ => settings = SettingsWindow::open(hinst),
                }
                if let (Some(t), Some(w)) = (want_tab.take(), settings.as_mut()) {
                    w.show_tab(t);
                }
            }
            if settings.as_ref().is_some_and(|w| w.closed()) {
                settings = None;
                app.fonts.clear_cache();
            }
            if let Some(w) = settings.as_mut() {
                w.update(&mut app);
            }
            // a new look is shown once its art is ready; ray tracing runs on
            // a background thread so the desktop and this window never stall
            if std::mem::take(&mut restyle) {
                let mons = monitors();
                if app.art_ready(&mons) {
                    hover = None;
                    be.restyle(&mut app);
                    art = None;
                } else {
                    art = Some((app.prewarm(&mons), false));
                }
            }
            if let Some((done, rebuild)) = &art {
                if done.load(std::sync::atomic::Ordering::SeqCst) {
                    let rebuild = *rebuild;
                    art = None;
                    if !app.art_ready(&monitors()) {
                        // the screens changed meanwhile: go again
                        art = Some((app.prewarm(&monitors()), rebuild));
                    } else if rebuild {
                        hover = None;
                        be.build(&mut app);
                        last_mons = monitors();
                    } else {
                        hover = None;
                        be.restyle(&mut app);
                    }
                }
            }

            // ---- rebuilds, monitors and the once-a-second sample
            let now = Instant::now();
            if let Some(t) = REBUILD_AT.with(|r| r.get()) {
                if now >= t {
                    REBUILD_AT.with(|r| r.set(None));
                    let mons = monitors();
                    if be.settle(&mons) {
                        // nothing really changed (a game switching modes, a
                        // new wallpaper picture): the windows stay
                        last_mons = mons;
                    } else if app.art_ready(&mons) {
                        hover = None;
                        be.build(&mut app);
                        last_mons = mons;
                    } else {
                        art = Some((app.prewarm(&mons), true));
                    }
                }
            }
            if now >= next_mon_check {
                next_mon_check = now + Duration::from_secs(5);
                battery = on_battery();
                let m = monitors();
                if m != last_mons || !be.healthy() {
                    schedule_rebuild(300);
                }
            }
            let woke = WAKE.with(|w| w.replace(false));
            if now >= next_tick || woke || arrived {
                hidden = be.update_covered(app.cfg.pause_when_covered);
                if now >= next_tick && !paused {
                    app.tick();
                    if motion && !hidden {
                        app.start_animation();
                    }
                    if app.take_rebuild() {
                        restyle = true; // a new day: new moon, date and card
                    }
                }
                app.animate();
                if !paused {
                    be.render(&mut app, false);
                }
                if now >= next_tick {
                    let iv = app.cfg.interval_ms.clamp(250, 60_000);
                    let ms = if iv == 1000 {
                        // align to the wall clock so seconds tick on time
                        1000 - chrono::Local::now().timestamp_subsec_millis().min(999) as u64 + 8
                    } else {
                        iv
                    };
                    next_tick = Instant::now() + Duration::from_millis(ms);
                }
            } else if app.animating() {
                app.animate();
                be.render_some(&mut app, false, &|_, k| matches!(k, Widget::Cpu | Widget::Gpu));
            }

            // ---- hover highlight
            if motion && !hidden && now >= next_hover {
                let under = tile_under_mouse();
                let fading = match (hover, under) {
                    (None, None) => false,
                    (None, Some((i, k))) => {
                        hover = Some((i, k, 0.0));
                        true
                    }
                    (Some((i, k, a)), u) => {
                        let on = u == Some((i, k));
                        let next = (a + if on { 0.25 } else { -0.25 }).clamp(0.0, 1.0);
                        if next != a {
                            WALLS.with(|w| {
                                if let Some(wall) = w.borrow_mut().get_mut(i) {
                                    wall.screen.hover = (next > 0.0).then_some((k, next));
                                }
                            });
                            be.render_some(&mut app, false, &|j, w| j == i && w == k);
                        }
                        hover = if next > 0.0 || on { Some((i, k, next)) } else { None };
                        next != a
                    }
                };
                next_hover = now + Duration::from_millis(if fading { 30 } else { 120 });
            }

            // ---- sleep until the next thing to do
            let mut until = next_tick;
            if let Some(t) = REBUILD_AT.with(|r| r.get()) {
                until = until.min(t);
            }
            if motion && !hidden {
                until = until.min(next_hover);
            }
            let mut wait = until.saturating_duration_since(Instant::now());
            if app.animating() {
                wait = wait.min(Duration::from_millis(45));
            }
            if art.is_some() || app.opening() {
                wait = wait.min(Duration::from_millis(100));
            }
            if settings.as_ref().is_some_and(|w| w.animating()) {
                wait = wait.min(Duration::from_millis(16));
            }
            if COMMAND.with(|c| c.get()) == 0 {
                MsgWaitForMultipleObjects(0, std::ptr::null(), 0, wait.as_millis() as u32, QS_ALLINPUT);
            }
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'outer;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if let Some(w) = settings.as_ref() {
            w.close();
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

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// The command registered to run at sign-in, if any.
fn autostart_command() -> Option<String> {
    use windows_sys::Win32::System::Registry::*;
    let (key, name) = (wide(RUN_KEY), wide("IdleFrame"));
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut c_void, &mut len) };
    (r == 0).then(|| String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]))
}

pub fn autostart_enabled() -> bool {
    autostart_command().is_some()
}

/// If the exe was moved or replaced since autostart was switched on, point the
/// entry at this one.
fn refresh_autostart() {
    if let Some(cmd) = autostart_command() {
        if !std::path::Path::new(cmd.trim_matches('"')).exists() {
            let _ = set_autostart(true);
        }
    }
}

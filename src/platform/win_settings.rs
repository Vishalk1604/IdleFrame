//! The settings window: a fixed-size Win32 window showing `ui`'s drawing.
//! The window procedure only records what happened; the main loop, which owns
//! the app, draws frames and applies clicks.

use super::windows::{blit, load_icon, wide};
use crate::canvas::{Canvas, Rect};
use crate::ui::{Action, State, HEIGHT, WIDTH};
use crate::App;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "IdleFrameSettings";
const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
const WM_MOUSELEAVE_: u32 = 0x02A3;

thread_local! {
    static FRAME: RefCell<Option<Canvas>> = const { RefCell::new(None) };
    static MOUSE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static WHEEL: Cell<i32> = const { Cell::new(0) };
    static CLICK: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static PRESSED: Cell<bool> = const { Cell::new(false) };
    static CHARS: RefCell<Vec<char>> = const { RefCell::new(Vec::new()) };
    static EDITING: Cell<bool> = const { Cell::new(false) };
    static CLOSED: Cell<bool> = const { Cell::new(false) };
}

fn point(lp: LPARAM) -> (i32, i32) {
    ((lp & 0xFFFF) as i16 as i32, (lp >> 16 & 0xFFFF) as i16 as i32)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            FRAME.with(|f| {
                if let Some(cv) = f.borrow().as_ref() {
                    blit(hdc, cv, Rect::new(0, 0, cv.w, cv.h));
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEWHEEL => {
            let (x,y) = point(lp);
            let mut pt = POINT { x, y };
            ScreenToClient(hwnd, &mut pt);
            MOUSE.with(|m| m.set(Some((pt.x, pt.y))));
            WHEEL.with(|d| d.set(d.get().saturating_add((wp >> 16) as i16 as i32)));
            DIRTY.with(|d| d.set(true));
            0
        }
        WM_MOUSEMOVE => {
            MOUSE.with(|m| m.set(Some(point(lp))));
            DIRTY.with(|d| d.set(true));
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            0
        }
        WM_MOUSELEAVE_ => {
            MOUSE.with(|m| m.set(None));
            DIRTY.with(|d| d.set(true));
            0
        }
        WM_LBUTTONDOWN => {
            MOUSE.with(|m| m.set(Some(point(lp))));
            PRESSED.with(|p| p.set(true));
            SetCapture(hwnd);
            DIRTY.with(|d| d.set(true));
            0
        }
        WM_LBUTTONUP => {
            PRESSED.with(|p| p.set(false));
            ReleaseCapture();
            CLICK.with(|c| c.set(Some(point(lp))));
            DIRTY.with(|d| d.set(true));
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE as usize => {
            if EDITING.with(|e| e.get()) {
                CHARS.with(|c| c.borrow_mut().push('\u{1b}'));
                DIRTY.with(|d| d.set(true));
            } else {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp as u32) {
                if c != '\u{1b}' {
                    CHARS.with(|v| v.borrow_mut().push(c));
                    DIRTY.with(|d| d.set(true));
                }
            }
            0
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            DIRTY.with(|d| d.set(true));
            0
        }
        WM_DESTROY => {
            CLOSED.with(|c| c.set(true));
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub struct SettingsWindow {
    hwnd: HWND,
    ui: State,
    hits: Vec<(Rect, Action)>,
    autostart: bool,
    /// After switching the screens: the layout to go back to, and when.
    revert: Option<(crate::display::Profile, std::time::Instant)>,
    next_display_read: std::time::Instant,
}

impl SettingsWindow {
    /// Create the window centred on the monitor the mouse is on.
    pub unsafe fn open(hinst: HINSTANCE) -> Option<SettingsWindow> {
        let class = wide(CLASS);
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        wc.hIcon = load_icon(hinst, 32);
        RegisterClassW(&wc); // fails harmlessly the second time

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let work = mi.rcWork;
        // shrink below the monitor's scale if the window wouldn't fit
        let fit = ((work.right - work.left) as f32 / WIDTH as f32).min((work.bottom - work.top) as f32 / (HEIGHT + 40) as f32);
        let s = (dx as f32 / 96.0).min(fit);
        let mut r = RECT { left: 0, top: 0, right: (WIDTH as f32 * s) as i32, bottom: (HEIGHT as f32 * s) as i32 };
        AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dx);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let title = wide("IdleFrame Settings");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            STYLE,
            work.left + (work.right - work.left - w) / 2,
            work.top + (work.bottom - work.top - h) / 2,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return None;
        }
        // dark title bar (DWMWA_USE_IMMERSIVE_DARK_MODE)
        let on: i32 = 1;
        DwmSetWindowAttribute(hwnd, 20, &on as *const i32 as *const c_void, 4);
        // square corners (DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND)
        let square: i32 = 1;
        DwmSetWindowAttribute(hwnd, 33, &square as *const i32 as *const c_void, 4);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, load_icon(hinst, 16 * dx as i32 / 96) as LPARAM);
        CLOSED.with(|c| c.set(false));
        CLICK.with(|c| c.set(None));
        WHEEL.with(|d| d.set(0));
        DIRTY.with(|d| d.set(true));
        PRESSED.with(|p| p.set(false));
        Some(SettingsWindow { hwnd, ui: State::new(), hits: vec![], autostart: super::windows::autostart_enabled(), revert: None, next_display_read: std::time::Instant::now() })
    }

    pub unsafe fn focus(&self) {
        ShowWindow(self.hwnd, SW_RESTORE);
        SetForegroundWindow(self.hwnd);
    }

    pub fn closed(&self) -> bool {
        CLOSED.with(|c| c.get())
    }

    pub unsafe fn close(&self) {
        if !self.closed() {
            DestroyWindow(self.hwnd);
        }
    }

    pub fn refresh(&mut self) {
        self.autostart = super::windows::autostart_enabled();
        DIRTY.with(|d| d.set(true));
    }

    pub fn animating(&self) -> bool {
        self.ui.moving()
    }

    /// Open on a tab (0 wallpaper, 1 display).
    pub fn show_tab(&mut self, tab: u8) {
        self.ui.tab = tab;
        if tab == 1 {
            self.read_display();
        }
        DIRTY.with(|d| d.set(true));
    }

    /// Read the screens' layout now, and remember what each can do.
    fn read_display(&mut self) {
        if let Some((now, known)) = super::display::current() {
            let d = &mut self.ui.disp;
            d.ensure_loaded();
            if d.file.learn(&known) {
                d.file.save();
            }
            d.now = Some(now);
        }
        self.next_display_read = std::time::Instant::now() + std::time::Duration::from_secs(3);
        DIRTY.with(|d| d.set(true));
    }

    /// Switch the screens.
    unsafe fn switch_display(&mut self, p: crate::display::Profile) {
        // the new layout stays: no "keep?" question
        let d = &mut self.ui.disp;
        match super::display::apply(&p) {
            Ok(()) => {
                d.status = format!("Switched to \"{}\".", p.name);
            }
            Err(e) => d.status = format!("Couldn't switch: {e}."),
        }
        self.read_display();
        // the window may now be on a screen that moved or went off
        self.focus();
    }

    unsafe fn go_back(&mut self) {
        if let Some((b, _)) = self.revert.take() {
            if let Err(e) = super::display::apply(&b) {
                self.ui.disp.status = format!("Couldn't go back: {e}.");
            } else {
                self.ui.disp.status = "Went back to the layout before.".into();
            }
        }
        self.ui.disp.pending = None;
        self.read_display();
    }

    /// The action under a click since the last call, if any. Clicks the
    /// window handles itself (tabs, editing display modes) return None.
    pub unsafe fn take_click(&mut self) -> Option<Action> {
        let (x, y) = CLICK.with(|c| c.take())?;
        if self.ui.gallery.dragging() {
            return None;
        }
        let a = self.hits.iter().find(|(r, _)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom()).map(|h| h.1.clone())?;
        DIRTY.with(|d| d.set(true));
        match a {
            Action::Category(category) => self.ui.gallery.select(category),
            Action::Tab(t) => self.show_tab(t),
            Action::Ui(u) => self.ui.disp.handle(u),
            Action::ApplyDisplay(p) => self.switch_display(p),
            Action::KeepDisplay => {
                self.revert = None;
                self.ui.disp.pending = None;
                self.ui.disp.status = "Kept.".into();
            }
            Action::RevertDisplay => self.go_back(),
            a => return Some(a),
        }
        None
    }

    /// Redraw if something changed.
    pub unsafe fn update(&mut self, app: &mut App) {
        // typing (renaming a mode)
        let chars: Vec<char> = CHARS.with(|c| std::mem::take(&mut *c.borrow_mut()));
        for c in chars {
            self.ui.disp.key(c);
        }
        EDITING.with(|e| e.set(self.ui.disp.editing.is_some()));
        // the countdown after switching the screens
        if let Some((_, at)) = &self.revert {
            let left = at.saturating_duration_since(std::time::Instant::now()).as_secs_f32().ceil() as u32;
            if left == 0 {
                self.go_back();
            } else if self.ui.disp.pending != Some(left) {
                self.ui.disp.pending = Some(left);
                DIRTY.with(|d| d.set(true));
            }
        }
        if self.ui.tab == 1 && std::time::Instant::now() >= self.next_display_read && !PRESSED.with(|p| p.get()) {
            self.read_display();
        }
        let moved = self.ui.step();
        if !DIRTY.with(|d| d.replace(false)) && !moved {
            return;
        }
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(self.hwnd, &mut rc);
        if rc.right <= 0 || rc.bottom <= 0 {
            return;
        }
        let s = (rc.right as f32 / WIDTH as f32).min(GetDpiForWindow(self.hwnd) as f32 / 96.0);
        let wheel = WHEEL.with(|d| d.take());
        if wheel != 0 && self.ui.tab == 0 {
            self.ui.gallery.wheel(wheel, MOUSE.with(|m| m.get()), s);
        }
        let mut cv = Canvas::new(rc.right, rc.bottom);
        self.hits = self.ui.draw(&mut cv, &mut app.fonts, &app.cfg, self.autostart, MOUSE.with(|m| m.get()), PRESSED.with(|p| p.get()), s);
        FRAME.with(|f| *f.borrow_mut() = Some(cv));
        InvalidateRect(self.hwnd, std::ptr::null(), 0);
        UpdateWindow(self.hwnd);
        // first frame: only now show the window, so it never flashes white
        if IsWindowVisible(self.hwnd) == 0 {
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
        }
    }
}

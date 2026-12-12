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
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "IdleFrameSettings";
const STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
const WM_MOUSELEAVE_: u32 = 0x02A3;

thread_local! {
    static FRAME: RefCell<Option<Canvas>> = const { RefCell::new(None) };
    static MOUSE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static CLICK: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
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
        WM_LBUTTONUP => {
            CLICK.with(|c| c.set(Some(point(lp))));
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE as usize => {
            DestroyWindow(hwnd);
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
        DIRTY.with(|d| d.set(true));
        Some(SettingsWindow { hwnd, ui: State::new(), hits: vec![], autostart: super::windows::autostart_enabled() })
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

    /// The action under a click since the last call, if any.
    pub fn take_click(&mut self) -> Option<Action> {
        let (x, y) = CLICK.with(|c| c.take())?;
        self.hits.iter().find(|(r, _)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom()).map(|h| h.1.clone())
    }

    /// Redraw if something changed.
    pub unsafe fn update(&mut self, app: &mut App) {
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
        let mut cv = Canvas::new(rc.right, rc.bottom);
        self.hits = self.ui.draw(&mut cv, &mut app.fonts, &app.cfg, self.autostart, MOUSE.with(|m| m.get()), s);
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

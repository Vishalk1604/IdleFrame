//! A colour tint over every screen, through the Magnification API's
//! full-screen colour effect (what screen filter apps use). It lasts while
//! IdleFrame runs, and must be set from the thread that runs the tray loop.

use crate::display::Tint;
use std::cell::Cell;
use windows_sys::Win32::UI::Magnification::{MagInitialize, MagSetFullscreenColorEffect, MAGCOLOREFFECT};

thread_local! {
    static READY: Cell<bool> = const { Cell::new(false) };
}

/// Put a tint on (or take it off with None). False if Windows refused.
pub fn set(t: Option<Tint>) -> bool {
    unsafe {
        if !READY.with(|r| r.get()) {
            if MagInitialize() == 0 {
                return false;
            }
            READY.with(|r| r.set(true));
        }
        let g = t.map(|t| t.gains()).unwrap_or([1.0; 3]);
        let mut m = [0.0f32; 25];
        m[0] = g[0];
        m[6] = g[1];
        m[12] = g[2];
        m[18] = 1.0;
        m[24] = 1.0;
        MagSetFullscreenColorEffect(&MAGCOLOREFFECT { transform: m }) != 0
    }
}

/// Switch to a mode's tint and remember it, so it comes back after a restart.
pub fn apply(t: Option<Tint>) -> bool {
    let ok = set(t);
    let mut d = crate::display::Displays::load();
    if d.active_tint != t {
        d.active_tint = t;
        d.save();
    }
    ok
}

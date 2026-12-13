//! Linux/X11 backend: one `_NET_WM_WINDOW_TYPE_DESKTOP` window per RandR
//! monitor (the same mechanism conky and most desktop widgets use), painted
//! with PutImage from our own buffers. Monitor hot-plug and rotation arrive as
//! RandR events and trigger a re-layout.

use crate::canvas::Rect;
use crate::layout::Monitor;
use crate::render::Screen;
use crate::App;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

struct Wall {
    win: Window,
    gc: Gcontext,
    screen: Screen,
}

fn atom(c: &RustConnection, name: &str) -> Res<Atom> {
    Ok(c.intern_atom(false, name.as_bytes())?.reply()?.atom)
}

pub fn monitors_of(c: &RustConnection, root: Window, sw: u16, sh: u16) -> Vec<Monitor> {
    let mut out = Vec::new();
    if let Ok(cookie) = c.randr_get_monitors(root, true) {
        if let Ok(r) = cookie.reply() {
            for m in r.monitors {
                let name = c
                    .get_atom_name(m.name)
                    .ok()
                    .and_then(|ck| ck.reply().ok())
                    .map(|n| String::from_utf8_lossy(&n.name).into_owned())
                    .unwrap_or_default();
                out.push(Monitor {
                    id: name,
                    x: m.x as i32,
                    y: m.y as i32,
                    w: m.width as i32,
                    h: m.height as i32,
                    work: Rect::new(0, 0, m.width as i32, m.height as i32),
                    primary: m.primary,
                });
            }
        }
    }
    if out.is_empty() {
        out.push(Monitor {
            id: "screen".into(),
            x: 0,
            y: 0,
            w: sw as i32,
            h: sh as i32,
            work: Rect::new(0, 0, sw as i32, sh as i32),
            primary: true,
        });
    }
    if !out.iter().any(|m| m.primary) {
        out[0].primary = true;
    }
    // Clip each monitor's work area by _NET_WORKAREA (panels/docks).
    if let Ok(a) = atom(c, "_NET_WORKAREA") {
        if let Ok(Ok(p)) = c
            .get_property(false, root, a, AtomEnum::CARDINAL, 0, 4)
            .map(|ck| ck.reply())
        {
            let v: Vec<u32> = p.value32().map(|i| i.collect()).unwrap_or_default();
            if v.len() >= 4 {
                let wa = Rect::new(v[0] as i32, v[1] as i32, v[2] as i32, v[3] as i32);
                for m in &mut out {
                    let r = Rect::new(m.x, m.y, m.w, m.h).intersect(&wa);
                    if !r.is_empty() {
                        m.work = Rect::new(r.x - m.x, r.y - m.y, r.w, r.h);
                    }
                }
            }
        }
    }
    crate::layout::sort_monitors(&mut out);
    out
}

/// Monitor list for export mode (None when there's no X server).
pub fn monitors() -> Option<Vec<Monitor>> {
    let (c, n) = x11rb::connect(None).ok()?;
    let s = &c.setup().roots[n];
    Some(monitors_of(
        &c,
        s.root,
        s.width_in_pixels,
        s.height_in_pixels,
    ))
}

fn put(c: &RustConnection, w: &Wall, depth: u8, r: Rect) -> Res<()> {
    let cv = &w.screen.canvas;
    let r = r.intersect(&cv.bounds());
    if r.is_empty() {
        return Ok(());
    }
    let max = c.maximum_request_bytes().saturating_sub(64).max(4096);
    let rows_per = (max / (r.w as usize * 4)).max(1) as i32;
    let mut y = r.y;
    while y < r.bottom() {
        let h = rows_per.min(r.bottom() - y);
        let px = cv.copy_rect(Rect::new(r.x, y, r.w, h));
        let bytes: Vec<u8> = px.iter().flat_map(|p| p.to_le_bytes()).collect();
        c.put_image(
            ImageFormat::Z_PIXMAP,
            w.win,
            w.gc,
            r.w as u16,
            h as u16,
            r.x as i16,
            y as i16,
            0,
            depth,
            &bytes,
        )?;
        y += h;
    }
    Ok(())
}

struct Backend {
    c: RustConnection,
    root: Window,
    depth: u8,
    sw: u16,
    sh: u16,
    walls: Vec<Wall>,
}

impl Backend {
    fn destroy(&mut self) {
        for w in self.walls.drain(..) {
            let _ = self.c.free_gc(w.gc);
            let _ = self.c.destroy_window(w.win);
        }
        let _ = self.c.flush();
    }

    fn build(&mut self, app: &mut App) -> Res<()> {
        self.destroy();
        // screen size may have changed after a RandR event
        if let Ok(g) = self.c.get_geometry(self.root)?.reply() {
            self.sw = g.width;
            self.sh = g.height;
        }
        let mons = monitors_of(&self.c, self.root, self.sw, self.sh);
        let screens = app.build_screens(&mons);
        let wtype = atom(&self.c, "_NET_WM_WINDOW_TYPE")?;
        let wdesk = atom(&self.c, "_NET_WM_WINDOW_TYPE_DESKTOP")?;
        let wstate = atom(&self.c, "_NET_WM_STATE")?;
        let states = [
            atom(&self.c, "_NET_WM_STATE_BELOW")?,
            atom(&self.c, "_NET_WM_STATE_STICKY")?,
            atom(&self.c, "_NET_WM_STATE_SKIP_TASKBAR")?,
            atom(&self.c, "_NET_WM_STATE_SKIP_PAGER")?,
        ];
        let wdesktop = atom(&self.c, "_NET_WM_DESKTOP")?;
        for (m, screen) in mons.iter().zip(screens) {
            let win = self.c.generate_id()?;
            self.c.create_window(
                x11rb::COPY_DEPTH_FROM_PARENT,
                win,
                self.root,
                m.x as i16,
                m.y as i16,
                m.w as u16,
                m.h as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new()
                    .background_pixel(0x050505)
                    .event_mask(EventMask::EXPOSURE),
            )?;
            self.c
                .change_property32(PropMode::REPLACE, win, wtype, AtomEnum::ATOM, &[wdesk])?;
            self.c
                .change_property32(PropMode::REPLACE, win, wstate, AtomEnum::ATOM, &states)?;
            self.c.change_property32(
                PropMode::REPLACE,
                win,
                wdesktop,
                AtomEnum::CARDINAL,
                &[0xFFFF_FFFF],
            )?;
            self.c.change_property8(
                PropMode::REPLACE,
                win,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                b"IdleFrame",
            )?;
            self.c.change_property8(
                PropMode::REPLACE,
                win,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                b"idleframe\0IdleFrame\0",
            )?;
            self.c.map_window(win)?;
            self.c.configure_window(
                win,
                &ConfigureWindowAux::new()
                    .x(m.x)
                    .y(m.y)
                    .stack_mode(StackMode::BELOW),
            )?;
            let gc = self.c.generate_id()?;
            self.c
                .create_gc(gc, win, &CreateGCAux::new().graphics_exposures(0))?;
            self.walls.push(Wall { win, gc, screen });
        }
        crate::log(&format!("attached {} desktop window(s)", self.walls.len()));
        for i in 0..self.walls.len() {
            let w = &mut self.walls[i];
            app.render(&mut w.screen);
            let full = w.screen.canvas.bounds();
            put(&self.c, &self.walls[i], self.depth, full)?;
        }
        self.c.flush()?;
        Ok(())
    }
}

pub fn run(mut app: App) -> Res<()> {
    std::thread::spawn(crate::plates::export_clean);
    let (c, n) = x11rb::connect(None)?;
    let s = c.setup().roots[n].clone();
    if c.setup().image_byte_order != ImageOrder::LSB_FIRST
        || (s.root_depth != 24 && s.root_depth != 32)
    {
        return Err("unsupported X visual (need 24/32-bit little-endian TrueColor)".into());
    }
    let _ = c.randr_select_input(
        s.root,
        randr::NotifyMask::SCREEN_CHANGE
            | randr::NotifyMask::CRTC_CHANGE
            | randr::NotifyMask::OUTPUT_CHANGE,
    );
    let mut be = Backend {
        c,
        root: s.root,
        depth: s.root_depth,
        sw: s.width_in_pixels,
        sh: s.height_in_pixels,
        walls: vec![],
    };
    app.tick();
    be.build(&mut app)?;

    let mut rebuild_at: Option<Instant> = None;
    let mut next_tick = Instant::now() + Duration::from_millis(1000);
    let fd = be.c.stream().as_raw_fd();
    loop {
        while let Some(ev) = be.c.poll_for_event()? {
            match ev {
                Event::Expose(e) => {
                    if let Some(w) = be.walls.iter().find(|w| w.win == e.window) {
                        put(
                            &be.c,
                            w,
                            be.depth,
                            Rect::new(e.x as i32, e.y as i32, e.width as i32, e.height as i32),
                        )?;
                    }
                }
                Event::RandrScreenChangeNotify(_) | Event::RandrNotify(_) => {
                    rebuild_at = Some(Instant::now() + Duration::from_millis(800));
                }
                _ => {}
            }
        }
        let now = Instant::now();
        if rebuild_at.map_or(false, |t| now >= t) {
            rebuild_at = None;
            be.build(&mut app)?;
        }
        if now >= next_tick {
            app.tick();
            if app.take_rebuild() {
                rebuild_at = Some(Instant::now());
            }
            for i in 0..be.walls.len() {
                let dirty = app.render(&mut be.walls[i].screen);
                for r in dirty {
                    put(&be.c, &be.walls[i], be.depth, r)?;
                }
            }
            let iv = app.cfg.interval_ms.clamp(250, 60_000);
            let ms = if iv == 1000 {
                1000 - chrono::Local::now().timestamp_subsec_millis().min(999) as u64 + 8
            } else {
                iv
            };
            next_tick = Instant::now() + Duration::from_millis(ms);
        }
        be.c.flush()?;
        let mut wait = next_tick.saturating_duration_since(Instant::now());
        if let Some(t) = rebuild_at {
            wait = wait.min(t.saturating_duration_since(Instant::now()));
        }
        let mut pfd = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        unsafe {
            libc::poll(&mut pfd, 1, wait.as_millis().min(60_000) as i32);
        }
    }
}

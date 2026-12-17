//! The settings window's Display tab: saved display modes, a preview to
//! arrange the screens by dragging, and each screen's orientation,
//! resolution, refresh rate and HDR. Edits are saved as they're made; the
//! platform switches the screens when asked (`Action::ApplyDisplay`).

use crate::canvas::{mix, Canvas, Rect};
use crate::display::{self, Displays, Output, Profile};
use crate::font::{Face, Fonts};
use crate::ui::{Action, State, CARD, DIM, FAINT, TEXT, TRACK, WIDTH};

/// Edits the window makes itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Ui {
    Profile(usize),
    Screen(usize),
    SaveCurrent,
    Delete,
    Rename,
    Enabled,
    Primary,
    Rotate(u32),
    Resolution(i32),
    Refresh(i32),
    Hdr,
    TintOn,
    TintColor(u32),
    TintStrength(i32),
}

/// A screen being dragged in the preview: which, where it was grabbed (in
/// desktop pixels from its corner), and the preview's scale and origin,
/// frozen while dragging.
#[derive(Clone, Copy, Debug)]
struct Drag {
    idx: usize,
    grab: (f32, f32),
    k: f32,
    origin: (f32, f32),
    moved: bool,
}

#[derive(Default)]
pub struct DisplayTab {
    pub file: Displays,
    loaded: bool,
    /// The layout the screens are in now.
    pub now: Option<Profile>,
    pub sel: usize,
    pub screen: usize,
    drag: Option<Drag>,
    /// The name being typed, while renaming.
    pub editing: Option<String>,
    confirm_delete: bool,
    /// Seconds left to keep a layout just switched to, before going back.
    pub pending: Option<u32>,
    /// A line of feedback (an error from switching, say).
    pub status: String,
    /// The preview's scale and origin as last drawn.
    view: (f32, f32, f32),
    /// Pictures and tests: never write the file.
    dry: bool,
}

impl DisplayTab {
    pub fn ensure_loaded(&mut self) {
        if !self.loaded {
            self.file = Displays::load();
            self.loaded = true;
        }
    }

    /// For pictures of the window: show these modes without touching the
    /// saved file.
    pub fn preview(&mut self, now: Profile, known: Vec<crate::display::Known>, modes: Vec<Profile>) {
        self.file = Displays { profiles: modes, known, active_tint: None };
        self.loaded = true;
        self.dry = true;
        self.now = Some(now);
    }

    pub fn profile(&self) -> Option<&Profile> {
        self.file.profiles.get(self.sel)
    }

    fn save(&mut self) {
        if let Some(p) = self.file.profiles.get_mut(self.sel) {
            display::normalize(p);
        }
        self.write();
    }

    fn write(&self) {
        if !self.dry {
            self.file.save();
        }
    }

    /// A new mode from the layout the screens are in now.
    fn save_current(&mut self) {
        let Some(now) = self.now.clone() else {
            self.status = "Couldn't read the screens.".into();
            return;
        };
        let base = display::describe(&now);
        let mut name = base.clone();
        let mut n = 2;
        while self.file.profiles.iter().any(|p| p.name == name) {
            name = format!("{base} ({n})");
            n += 1;
        }
        let mut p = now;
        p.name = name;
        p.tint = self.file.active_tint;
        self.file.profiles.push(p);
        self.sel = self.file.profiles.len() - 1;
        self.screen = 0;
        self.status = "Saved. Rename it, change it, or switch to it from the tray.".into();
        self.save();
    }

    /// Resolutions a screen offers (largest first), and refresh rates at one.
    fn resolutions(&self, key: &str) -> Vec<(u32, u32)> {
        let mut v: Vec<(u32, u32)> = Vec::new();
        for m in self.file.known(key).map(|k| k.modes.as_slice()).unwrap_or(&[]) {
            if !v.contains(&(m.0, m.1)) {
                v.push((m.0, m.1));
            }
        }
        v
    }

    fn rates(&self, key: &str, w: u32, h: u32) -> Vec<f32> {
        let mut v: Vec<f32> = self.file.known(key).map(|k| k.modes.iter().filter(|m| m.0 == w && m.1 == h).map(|m| m.2 as f32 / 1000.0).collect()).unwrap_or_default();
        v.sort_by(|a, b| b.partial_cmp(a).unwrap());
        v.dedup();
        v
    }

    pub fn handle(&mut self, u: Ui) {
        self.ensure_loaded();
        if u != Ui::Delete {
            self.confirm_delete = false;
        }
        if !matches!(u, Ui::Rename) {
            self.commit_name();
        }
        match u {
            Ui::Profile(i) => {
                self.sel = i;
                self.screen = 0;
                self.status.clear();
            }
            Ui::Screen(i) => self.screen = i,
            Ui::SaveCurrent => self.save_current(),
            Ui::Delete => {
                if self.confirm_delete {
                    if self.sel < self.file.profiles.len() {
                        self.file.profiles.remove(self.sel);
                        self.sel = self.sel.saturating_sub(1);
                        self.write();
                    }
                    self.confirm_delete = false;
                } else {
                    self.confirm_delete = true;
                }
            }
            Ui::Rename => {
                if let Some(p) = self.profile() {
                    self.editing = Some(p.name.clone());
                }
            }
            Ui::TintOn | Ui::TintColor(_) | Ui::TintStrength(_) => self.edit_tint(u),
            _ => self.edit_screen(u),
        }
    }

    fn edit_tint(&mut self, u: Ui) {
        let Some(p) = self.file.profiles.get_mut(self.sel) else { return };
        let t = p.tint.unwrap_or(display::Tint { color: display::TINTS[0].1, strength: 0.4 });
        p.tint = match u {
            Ui::TintOn => match p.tint {
                Some(_) => None,
                None => Some(t),
            },
            Ui::TintColor(c) => Some(display::Tint { color: c, ..t }),
            Ui::TintStrength(d) => Some(display::Tint { strength: ((t.strength * 10.0).round() + d as f32).clamp(1.0, 10.0) / 10.0, ..t }),
            _ => p.tint,
        };
        self.write();
    }

    fn edit_screen(&mut self, u: Ui) {
        let (sel, screen) = (self.sel, self.screen);
        let Some(p) = self.file.profiles.get(sel) else { return };
        let Some(o) = p.outputs.get(screen).cloned() else { return };
        let mut o2 = o.clone();
        match u {
            Ui::Enabled => {
                let others_on = p.outputs.iter().enumerate().any(|(i, q)| i != screen && q.enabled);
                if o.enabled && !others_on {
                    self.status = "At least one screen has to stay on.".into();
                    return;
                }
                o2.enabled = !o.enabled;
                if o2.enabled {
                    // put it back beside the others
                    let right = p.outputs.iter().filter(|q| q.enabled).map(|q| q.x + q.size().0).max().unwrap_or(0);
                    o2.x = right;
                    o2.y = 0;
                    if let Some(&(w, h)) = self.resolutions(&o.key).first() {
                        if self.file.known(&o.key).is_some() && (o2.width, o2.height) == (1920, 1080) {
                            o2.width = w;
                            o2.height = h;
                        }
                    }
                } else if o.primary {
                    o2.primary = false;
                }
            }
            Ui::Primary => {
                if !o.enabled {
                    return;
                }
                o2.primary = true;
            }
            Ui::Rotate(deg) => {
                // turn about the screen's centre
                let (w0, h0) = o.size();
                o2.rotation = deg;
                let (w1, h1) = o2.size();
                o2.x = o.x + (w0 - w1) / 2;
                o2.y = o.y + (h0 - h1) / 2;
            }
            Ui::Resolution(d) => {
                let list = self.resolutions(&o.key);
                if list.is_empty() {
                    return;
                }
                let i = list.iter().position(|r| *r == (o.width, o.height)).unwrap_or(0) as i32;
                let j = (i + d).clamp(0, list.len() as i32 - 1) as usize;
                (o2.width, o2.height) = list[j];
                let rates = self.rates(&o.key, o2.width, o2.height);
                if !rates.iter().any(|r| (r - o.hz).abs() < 0.6) {
                    o2.hz = rates.first().copied().unwrap_or(60.0);
                }
            }
            Ui::Refresh(d) => {
                let rates = self.rates(&o.key, o.width, o.height);
                if rates.is_empty() {
                    return;
                }
                let i = rates.iter().position(|r| (r - o.hz).abs() < 0.6).unwrap_or(0) as i32;
                // the list runs fastest first: "up" means faster
                o2.hz = rates[(i - d).clamp(0, rates.len() as i32 - 1) as usize];
            }
            Ui::Hdr => {
                if self.file.known(&o.key).is_some_and(|k| k.hdr) {
                    o2.hdr = !o.hdr;
                }
            }
            _ => return,
        }
        let p = &mut self.file.profiles[sel];
        if o2.primary && !o.primary {
            for q in p.outputs.iter_mut() {
                q.primary = false;
            }
        }
        p.outputs[screen] = o2;
        self.save();
    }

    fn commit_name(&mut self) {
        if let Some(name) = self.editing.take() {
            let name = name.trim().to_string();
            if !name.is_empty() {
                if let Some(p) = self.file.profiles.get_mut(self.sel) {
                    p.name = name;
                }
                self.write();
            }
        }
    }

    /// A key typed while renaming. Returns false if not renaming.
    pub fn key(&mut self, c: char) -> bool {
        let Some(name) = self.editing.as_mut() else { return false };
        match c {
            '\r' | '\n' => self.commit_name(),
            '\u{1b}' => self.editing = None,
            '\u{8}' => {
                name.pop();
            }
            c if !c.is_control() && name.chars().count() < 32 => name.push(c),
            _ => {}
        }
        true
    }
}

fn rot_name(deg: u32) -> &'static str {
    match deg {
        90 => "Portrait",
        180 => "Landscape (flipped)",
        270 => "Portrait (flipped)",
        _ => "Landscape",
    }
}

impl State {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_display(&mut self, cv: &mut Canvas, f: &mut Fonts, accent: u32, mouse: Option<(i32, i32)>, pressed: bool, s: f32, hits: &mut Vec<(Rect, Action)>) {
        let px = |v: f32| v * s;
        let rect = |x: f32, y: f32, w: f32, h: f32| Rect::new((x * s).round() as i32, (y * s).round() as i32, (w * s).round() as i32, (h * s).round() as i32);
        let hot = |r: Rect| mouse.is_some_and(|(x, y)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom());
        let label = |f: &mut Fonts, cv: &mut Canvas, x: f32, y: f32, t: &str| {
            f.draw(cv, Face::Mono, px(9.5), px(x), px(y), t, DIM, px(1.8));
        };
        let button = |f: &mut Fonts, cv: &mut Canvas, r: Rect, t: &str, primary: bool| {
            if primary {
                cv.fill(r, if hot(r) { mix(accent, 0xffffff, 40) } else { accent });
                f.draw_center(cv, Face::Mono, px(10.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0 + px(4.0), t, 0x0a0a0a, px(0.4));
            } else {
                cv.fill(r, if hot(r) { 0x262626 } else { CARD });
                cv.frame(r, 1, 0xffffff, 30, 14);
                f.draw_center(cv, Face::Mono, px(10.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0 + px(4.0), t, TEXT, px(0.4));
            }
        };
        let d = &mut self.disp;
        d.ensure_loaded();
        let active = d.now.as_ref().and_then(|n| d.file.matching(n));

        // ---- left: the saved modes
        label(f, cv, 24.0, 104.0, "SAVED MODES");
        let list_w = 210.0;
        let n = d.file.profiles.len();
        for (i, p) in d.file.profiles.iter().enumerate().take(9) {
            let r = rect(24.0, 114.0 + i as f32 * 48.0, list_w, 42.0);
            let sel = i == d.sel;
            cv.fill(r, if sel { mix(CARD, 0xffffff, 10) } else if hot(r) { 0x1c1c1c } else { CARD });
            if sel {
                cv.fill(Rect::new(r.x, r.y, px(3.0).round() as i32, r.h), accent);
            }
            let name: String = if p.name.chars().count() > 23 { p.name.chars().take(22).chain(['…']).collect() } else { p.name.clone() };
            f.draw(cv, Face::Mono, px(11.0), r.x as f32 + px(12.0), r.y as f32 + px(18.0), &name, if sel { TEXT } else { DIM }, px(0.3));
            let sub = if Some(i) == active { "IN USE NOW".to_string() } else { display::describe(p).to_uppercase() };
            f.draw(cv, Face::Mono, px(8.5), r.x as f32 + px(12.0), r.y as f32 + px(33.0), &sub, if Some(i) == active { accent } else { FAINT }, px(1.0));
            hits.push((r, Action::Ui(Ui::Profile(i))));
        }
        let y_btn = 114.0 + n.min(9) as f32 * 48.0 + 6.0;
        let r = rect(24.0, y_btn, list_w, 34.0);
        button(f, cv, r, "+ Save current layout", n == 0);
        hits.push((r, Action::Ui(Ui::SaveCurrent)));
        if n == 0 {
            let lines = [
                "Set your screens up the way",
                "you like in Windows, then save",
                "it here. Save each setup you",
                "use (portrait, landscape,",
                "one screen for games...) and",
                "switch between them here or",
                "from the tray icon.",
            ];
            for (i, l) in lines.iter().enumerate() {
                f.draw(cv, Face::Mono, px(9.5), px(26.0), px(y_btn + 60.0 + i as f32 * 17.0), l, FAINT, px(0.2));
            }
        }

        // ---- right: the selected mode
        let x0 = 24.0 + list_w + 20.0;
        let w0 = WIDTH as f32 - 24.0 - x0;
        let Some(p) = d.file.profiles.get(d.sel).cloned() else {
            let r = rect(x0, 114.0, w0, 530.0);
            cv.frame(r, 1, 0xffffff, 20, 10);
            f.draw_center(cv, Face::Mono, px(11.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + r.h as f32 / 2.0, "No saved modes yet", DIM, px(0.4));
            self.footer(cv, f, accent, mouse, s, hits);
            return;
        };
        let d = &mut self.disp;
        d.screen = d.screen.min(p.outputs.len().saturating_sub(1));

        // name (click to rename) and the buttons
        label(f, cv, x0, 104.0, "MODE");
        let name_r = rect(x0, 112.0, w0 - 250.0, 32.0);
        if let Some(t) = &d.editing {
            cv.fill(name_r, 0x1c1c1c);
            cv.frame(name_r, 1, accent, 255, 255);
            let shown = format!("{t}_");
            f.draw(cv, Face::Mono, px(13.0), name_r.x as f32 + px(8.0), name_r.y as f32 + px(21.0), &shown, TEXT, px(0.3));
        } else {
            if hot(name_r) {
                cv.fill(name_r, 0x181818);
            }
            let name: String = p.name.chars().take(26).collect();
            f.draw(cv, Face::Mono, px(13.0), name_r.x as f32 + px(8.0), name_r.y as f32 + px(21.0), &name, TEXT, px(0.3));
            if hot(name_r) {
                f.draw(cv, Face::Mono, px(8.5), name_r.right() as f32 - px(56.0), name_r.y as f32 + px(20.0), "RENAME", FAINT, px(1.0));
            }
        }
        hits.push((name_r, Action::Ui(Ui::Rename)));
        let del = rect(x0 + w0 - 240.0, 112.0, 110.0, 32.0);
        button(f, cv, del, if d.confirm_delete { "Sure? Delete" } else { "Delete" }, false);
        hits.push((del, Action::Ui(Ui::Delete)));
        let apply = rect(x0 + w0 - 120.0, 112.0, 120.0, 32.0);
        button(f, cv, apply, "Switch to it", true);
        hits.push((apply, Action::ApplyDisplay(p.clone())));

        // ---- the mode's tint: on/off, colour, strength
        let ty = 152.0;
        f.draw(cv, Face::Mono, px(11.0), px(x0), px(ty + 20.0), "Screen tint", TEXT, px(0.4));
        let tog = rect(x0 + 110.0, ty + 6.0, 40.0, 21.0);
        let on_t = p.tint.is_some();
        cv.fill(tog, if on_t { accent } else { TRACK });
        cv.fill(rect(x0 + 113.0 + if on_t { 19.0 } else { 0.0 }, ty + 9.0, 15.0, 15.0), if on_t { 0x0c0c0c } else { 0x9a9a9a });
        hits.push((rect(x0, ty, 156.0, 34.0), Action::Ui(Ui::TintOn)));
        if let Some(t) = p.tint {
            for (j, (_, c)) in display::TINTS.iter().enumerate() {
                let r = rect(x0 + 168.0 + j as f32 * 28.0, ty + 5.0, 22.0, 22.0);
                if t.color == *c || hot(r) {
                    cv.frame(r, px(1.5).round() as i32, *c, 255, 255);
                }
                cv.fill(r.inset(px(if t.color == *c { 4.0 } else { 5.0 }) as i32), *c);
                hits.push((r, Action::Ui(Ui::TintColor(*c))));
            }
            let sx = x0 + w0 - 150.0;
            let all = rect(sx, ty + 3.0, 150.0, 28.0);
            cv.fill(all, TRACK);
            f.draw_center(cv, Face::Mono, px(10.0), all.x as f32 + all.w as f32 / 2.0, all.y as f32 + px(19.0), &format!("{} %", (t.strength * 100.0).round()), TEXT, px(0.4));
            for (j, (sym, d)) in [("‹", -1), ("›", 1)].into_iter().enumerate() {
                let r = rect(sx + j as f32 * 116.0, ty + 3.0, 34.0, 28.0);
                if hot(r) {
                    cv.fill_alpha(r.inset(px(3.0) as i32), 0xffffff, 22);
                }
                f.draw_center(cv, Face::Mono, px(14.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(20.0), sym, DIM, 0.0);
                hits.push((r, Action::Ui(Ui::TintStrength(d))));
            }
        } else {
            f.draw(cv, Face::Mono, px(8.5), px(x0 + 168.0), px(ty + 21.0), "OFF IN THIS MODE", FAINT, px(1.0));
        }

        // ---- the arrangement, dragged like in Windows Settings
        let area = rect(x0, 194.0, w0, 170.0);
        cv.fill(area, 0x101010);
        cv.frame(area, 1, 0xffffff, 18, 10);
        let on: Vec<(usize, &Output)> = p.outputs.iter().enumerate().filter(|(_, o)| o.enabled).collect();
        let (mut bx0, mut by0, mut bx1, mut by1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for (_, o) in &on {
            let (w, h) = o.size();
            bx0 = bx0.min(o.x);
            by0 = by0.min(o.y);
            bx1 = bx1.max(o.x + w);
            by1 = by1.max(o.y + h);
        }
        let (k, ox, oy) = match d.drag {
            Some(g) => (g.k, g.origin.0, g.origin.1),
            None if !on.is_empty() => {
                let k = ((area.w as f32 * 0.8) / (bx1 - bx0) as f32).min((area.h as f32 * 0.78) / (by1 - by0) as f32);
                let ox = area.x as f32 + (area.w as f32 - (bx1 - bx0) as f32 * k) / 2.0 - bx0 as f32 * k;
                let oy = area.y as f32 + (area.h as f32 - (by1 - by0) as f32 * k) / 2.0 - by0 as f32 * k;
                (k, ox, oy)
            }
            None => (1.0, 0.0, 0.0),
        };
        d.view = (k, ox, oy);
        // dragging: follow the mouse; on release, snap edge to edge
        if let (Some(mut g), Some((mx, my))) = (d.drag, mouse) {
            if pressed {
                let (mx, my) = (mx as f32, my as f32);
                let nx = ((mx - ox) / k - g.grab.0).round() as i32;
                let ny = ((my - oy) / k - g.grab.1).round() as i32;
                let o = &mut d.file.profiles[d.sel].outputs[g.idx];
                if (nx, ny) != (o.x, o.y) {
                    o.x = nx;
                    o.y = ny;
                    g.moved = true;
                    d.drag = Some(g);
                }
            }
        }
        if !pressed {
            if let Some(g) = d.drag.take() {
                if g.moved {
                    d.save();
                }
            }
        } else if d.drag.is_none() {
            // a press on a screen starts dragging it
            if let Some((mx, my)) = mouse {
                for (i, o) in &on {
                    let (w, h) = o.size();
                    let r = Rect::new((ox + o.x as f32 * k) as i32, (oy + o.y as f32 * k) as i32, (w as f32 * k) as i32, (h as f32 * k) as i32);
                    if mx >= r.x && mx < r.right() && my >= r.y && my < r.bottom() {
                        d.screen = *i;
                        d.drag = Some(Drag { idx: *i, grab: ((mx as f32 - ox) / k - o.x as f32, (my as f32 - oy) / k - o.y as f32), k, origin: (ox, oy), moved: false });
                    }
                }
            }
        }
        let p = d.file.profiles[d.sel].clone();
        cv.set_clip(area);
        for (i, o) in p.outputs.iter().enumerate().filter(|(_, o)| o.enabled) {
            let (w, h) = o.size();
            let r = Rect::new((ox + o.x as f32 * k) as i32, (oy + o.y as f32 * k) as i32, (w as f32 * k) as i32, (h as f32 * k) as i32).inset(px(1.5) as i32);
            let sel = i == d.screen;
            cv.fill(r, if sel { 0x3a3a3a } else { 0x262626 });
            cv.frame(r, if sel { px(2.0).round() as i32 } else { 1 }, if sel { accent } else { 0xffffff }, if sel { 255 } else { 50 }, if sel { 255 } else { 30 });
            let cx = r.x as f32 + r.w as f32 / 2.0;
            let cy = r.y as f32 + r.h as f32 / 2.0;
            f.draw_center(cv, Face::Display, px(24.0), cx, cy + px(4.0), &(i + 1).to_string(), TEXT, 0.0);
            let nm = display::short(&o.name).to_uppercase();
            f.draw_center(cv, Face::Mono, px(8.0), cx, cy + px(22.0), &nm, DIM, px(1.0));
            if o.primary {
                f.draw_center(cv, Face::Mono, px(7.5), cx, r.bottom() as f32 - px(8.0), "MAIN", accent, px(1.2));
            }
            hits.push((r, Action::Ui(Ui::Screen(i))));
        }
        cv.reset_clip();
        f.draw(cv, Face::Mono, px(8.5), px(x0 + 10.0), px(194.0 + 160.0), "DRAG TO ARRANGE  ·  SCREENS SNAP EDGE TO EDGE", FAINT, px(1.0));

        // ---- one tab per screen
        let tabs_y = 376.0;
        let tw = (w0 - 8.0 * (p.outputs.len().max(1) - 1) as f32) / p.outputs.len().max(1) as f32;
        for (i, o) in p.outputs.iter().enumerate() {
            let r = rect(x0 + i as f32 * (tw + 8.0), tabs_y, tw, 30.0);
            let sel = i == d.screen;
            cv.fill(r, if sel { mix(CARD, 0xffffff, 10) } else if hot(r) { 0x1c1c1c } else { CARD });
            if sel {
                cv.fill(Rect::new(r.x, r.bottom() - px(2.0).round() as i32, r.w, px(2.0).round() as i32), accent);
            }
            let t = format!("{}  {}{}", i + 1, display::short(&o.name), if o.enabled { "" } else { " (off)" });
            f.draw_center(cv, Face::Mono, px(10.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(19.0), &t, if sel { TEXT } else { DIM }, px(0.3));
            hits.push((r, Action::Ui(Ui::Screen(i))));
        }

        // ---- the selected screen's settings
        let Some(o) = p.outputs.get(d.screen).cloned() else { return };
        let known = d.file.known(&o.key).cloned();
        let panel = rect(x0, 414.0, w0, 230.0);
        cv.grad_fill(panel, mix(CARD, 0xffffff, 5), CARD, 255);
        cv.frame(panel, 1, 0xffffff, 26, 10);
        let row = |i: usize| 422.0 + i as f32 * 36.0;
        let name = |f: &mut Fonts, cv: &mut Canvas, y: f32, t: &str| {
            f.draw(cv, Face::Mono, px(11.0), px(x0 + 16.0), px(y + 20.0), t, TEXT, px(0.4));
        };
        let toggle = |cv: &mut Canvas, y: f32, on: bool, enabled: bool| -> Rect {
            let track = rect(x0 + w0 - 60.0, y + 8.0, 40.0, 21.0);
            cv.fill(track, if !enabled { 0x1a1a1a } else if on { accent } else { TRACK });
            let knob = rect(x0 + w0 - 57.0 + if on { 19.0 } else { 0.0 }, y + 11.0, 15.0, 15.0);
            cv.fill(knob, if !enabled { 0x333333 } else if on { 0x0c0c0c } else { 0x9a9a9a });
            rect(x0 + 8.0, y + 2.0, w0 - 16.0, 34.0)
        };
        // on / main
        name(f, cv, row(0), "Use this screen");
        let r = toggle(cv, row(0), o.enabled, true);
        hits.push((r, Action::Ui(Ui::Enabled)));
        name(f, cv, row(1), "Main screen");
        let r = toggle(cv, row(1), o.primary, o.enabled);
        if o.enabled && !o.primary {
            hits.push((r, Action::Ui(Ui::Primary)));
        }
        // orientation
        name(f, cv, row(2), "Orientation");
        let seg_x = x0 + 170.0;
        let seg_w = w0 - 170.0 - 16.0;
        cv.fill(rect(seg_x, row(2) + 4.0, seg_w, 28.0), TRACK);
        for (j, (deg, t)) in [(0u32, "Land."), (90, "Portrait"), (180, "Land. flip"), (270, "Port. flip")].iter().enumerate() {
            let r = rect(seg_x + j as f32 * seg_w / 4.0, row(2) + 4.0, seg_w / 4.0, 28.0);
            let pill = r.inset(px(3.0) as i32);
            let on = o.rotation == *deg;
            if on {
                cv.fill(pill, accent);
            } else if hot(r) {
                cv.fill_alpha(pill, 0xffffff, 18);
            }
            f.draw_center(cv, Face::Mono, px(9.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(18.0), t, if on { 0x0a0a0a } else { DIM }, px(0.3));
            if !on {
                hits.push((r, Action::Ui(Ui::Rotate(*deg))));
            }
        }
        // resolution and refresh: steppers through what the screen offers
        let stepper = |f: &mut Fonts, cv: &mut Canvas, hits: &mut Vec<(Rect, Action)>, y: f32, text: &str, dec: Ui, inc: Ui, can: bool| {
            let all = rect(seg_x, y + 4.0, seg_w, 28.0);
            cv.fill(all, TRACK);
            f.draw_center(cv, Face::Mono, px(10.5), all.x as f32 + all.w as f32 / 2.0, all.y as f32 + px(19.0), text, TEXT, px(0.4));
            if can {
                for (j, (t, a)) in [("‹", dec), ("›", inc)].into_iter().enumerate() {
                    let r = rect(seg_x + j as f32 * (seg_w - 34.0), y + 4.0, 34.0, 28.0);
                    if hot(r) {
                        cv.fill_alpha(r.inset(px(3.0) as i32), 0xffffff, 22);
                    }
                    f.draw_center(cv, Face::Mono, px(14.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(20.0), t, DIM, 0.0);
                    hits.push((r, Action::Ui(a)));
                }
            }
        };
        let has_modes = known.as_ref().is_some_and(|k| !k.modes.is_empty());
        name(f, cv, row(3), "Resolution");
        stepper(f, cv, hits, row(3), &format!("{} × {}", o.width, o.height), Ui::Resolution(1), Ui::Resolution(-1), has_modes);
        name(f, cv, row(4), "Refresh rate");
        let hz = if (o.hz - o.hz.round()).abs() < 0.05 { format!("{} Hz", o.hz.round()) } else { format!("{:.2} Hz", o.hz) };
        stepper(f, cv, hits, row(4), &hz, Ui::Refresh(-1), Ui::Refresh(1), has_modes);
        // HDR, where the screen has it
        name(f, cv, row(5), "HDR");
        if known.as_ref().is_some_and(|k| k.hdr) {
            let r = toggle(cv, row(5), o.hdr, o.enabled);
            hits.push((r, Action::Ui(Ui::Hdr)));
        } else {
            let t = if known.is_some() { "NOT SUPPORTED BY THIS SCREEN" } else { "TURN THIS SCREEN ON ONCE TO SEE" };
            let w = f.measure(Face::Mono, px(8.5), t, px(1.0));
            f.draw(cv, Face::Mono, px(8.5), px(x0 + w0 - 18.0) - w, px(row(5) + 21.0), t, FAINT, px(1.0));
        }
        let _ = rot_name;
        self.footer(cv, f, accent, mouse, s, hits);
    }

    /// The Display tab's bottom line: the keep-or-go-back question after
    /// switching, or the last message.
    fn footer(&mut self, cv: &mut Canvas, f: &mut Fonts, accent: u32, mouse: Option<(i32, i32)>, s: f32, hits: &mut Vec<(Rect, Action)>) {
        let px = |v: f32| v * s;
        let rect = |x: f32, y: f32, w: f32, h: f32| Rect::new((x * s).round() as i32, (y * s).round() as i32, (w * s).round() as i32, (h * s).round() as i32);
        let hot = |r: Rect| mouse.is_some_and(|(x, y)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom());
        let d = &self.disp;
        if let Some(left) = d.pending {
            let bar = rect(24.0, 660.0, WIDTH as f32 - 48.0, 44.0);
            cv.fill(bar, mix(CARD, accent, 30));
            cv.frame(bar, 1, accent, 200, 200);
            let t = format!("Keep these display settings? Going back in {left} s");
            f.draw(cv, Face::Mono, px(11.0), px(40.0), px(687.0), &t, TEXT, px(0.3));
            for (j, (t, a, primary)) in [("Go back", Action::RevertDisplay, false), ("Keep", Action::KeepDisplay, true)].into_iter().enumerate() {
                let r = rect(WIDTH as f32 - 24.0 - 12.0 - 100.0 * (2 - j) as f32 - 8.0 * (1 - j) as f32, 667.0, 100.0, 30.0);
                if primary {
                    cv.fill(r, if hot(r) { mix(accent, 0xffffff, 40) } else { accent });
                } else {
                    cv.fill(r, if hot(r) { 0x262626 } else { CARD });
                    cv.frame(r, 1, 0xffffff, 40, 20);
                }
                f.draw_center(cv, Face::Mono, px(10.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(19.0), t, if primary { 0x0a0a0a } else { TEXT }, px(0.4));
                hits.push((r, a));
            }
        } else {
            let t = if d.status.is_empty() { "Saved modes are also in the tray menu: right-click the IdleFrame icon." } else { d.status.as_str() };
            f.draw(cv, Face::Mono, px(9.5), px(26.0), px(686.0), t, DIM, px(0.3));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(key: &str, x: i32, y: i32, rot: u32, primary: bool) -> Output {
        Output { key: key.into(), name: key.into(), enabled: true, primary, x, y, width: 1920, height: 1080, rotation: rot, hz: 144.0, hdr: false }
    }

    #[test]
    fn edits_and_drag() {
        let now = Profile { name: "now".into(), tint: None, outputs: vec![out("side", -1080, -325, 90, false), out("main", 0, 0, 0, true)] };
        let known = vec![crate::display::Known { key: "side".into(), name: "side".into(), modes: vec![(1920, 1080, 144000), (1920, 1080, 60000), (1280, 720, 60000)], hdr: true }];
        let mut st = State::new();
        st.tab = 1;
        st.disp.preview(now.clone(), known, vec![]);
        st.disp.handle(Ui::SaveCurrent);
        assert_eq!(st.disp.file.profiles.len(), 1);
        // turn the side screen landscape: it turns about its centre and snaps back beside the main one
        st.disp.handle(Ui::Screen(0));
        st.disp.handle(Ui::Rotate(0));
        let p = &st.disp.file.profiles[0];
        assert_eq!(p.outputs[0].size(), (1920, 1080));
        assert_eq!(p.outputs[0].x + 1920, 0, "touches the main screen's left edge");
        // refresh rate steps down, resolution steps down and picks a rate it has
        st.disp.handle(Ui::Refresh(-1));
        assert_eq!(st.disp.file.profiles[0].outputs[0].hz, 60.0);
        st.disp.handle(Ui::Resolution(1));
        assert_eq!((st.disp.file.profiles[0].outputs[0].width, st.disp.file.profiles[0].outputs[0].height), (1280, 720));
        st.disp.handle(Ui::Hdr);
        assert!(st.disp.file.profiles[0].outputs[0].hdr);
        // the main screen can't be turned off while it's the only one... it isn't, so it can
        st.disp.handle(Ui::Screen(1));
        st.disp.handle(Ui::Enabled);
        assert!(!st.disp.file.profiles[0].outputs[1].enabled);
        st.disp.handle(Ui::Screen(0));
        st.disp.handle(Ui::Enabled);
        assert!(st.disp.file.profiles[0].outputs[0].enabled, "the last screen on stays on");
        st.disp.handle(Ui::Screen(1));
        st.disp.handle(Ui::Enabled);
        // drag the side screen far up in the preview: on release it snaps to an edge
        let mut fonts = crate::font::Fonts::load("", "").unwrap();
        let cfg = crate::config::Config::default();
        let mut cv = Canvas::new(crate::ui::WIDTH, crate::ui::HEIGHT);
        st.draw(&mut cv, &mut fonts, &cfg, false, None, false, 1.0);
        let (k, ox, oy) = st.disp.view;
        let o = st.disp.file.profiles[0].outputs[0].clone();
        let rel0 = st.disp.file.profiles[0].outputs[1].y - o.y;
        let (w, h) = o.size();
        let at = |x: f32, y: f32| ((ox + x * k) as i32, (oy + y * k) as i32);
        let start = at(o.x as f32 + w as f32 / 2.0, o.y as f32 + h as f32 / 2.0);
        st.draw(&mut cv, &mut fonts, &cfg, false, Some(start), true, 1.0);
        let end = (start.0, start.1 - (300.0 * k) as i32);
        st.draw(&mut cv, &mut fonts, &cfg, false, Some(end), true, 1.0);
        st.draw(&mut cv, &mut fonts, &cfg, false, Some(end), false, 1.0);
        let p = &st.disp.file.profiles[0];
        let (a, b) = (&p.outputs[0], &p.outputs[1]);
        assert!(((b.y - a.y) - (rel0 + 300)).abs() <= 2, "kept the new height: {} vs {}", b.y - a.y, rel0 + 300);
        let (aw, ah) = a.size();
        let touching = a.x + aw == b.x || b.x + b.size().0 == a.x || a.y + ah == b.y || b.y + b.size().1 == a.y;
        assert!(touching, "snapped edge to edge");
        // renaming by typing
        st.disp.handle(Ui::Rename);
        for _ in 0..40 {
            st.disp.key('\u{8}');
        }
        for c in "Games".chars() {
            st.disp.key(c);
        }
        st.disp.key('\r');
        assert_eq!(st.disp.file.profiles[0].name, "Games");
        assert!(crate::display::same_layout(&now, &now));
        st.disp.handle(Ui::TintOn);
        st.disp.handle(Ui::TintColor(crate::display::TINTS[2].1));
        st.disp.handle(Ui::TintStrength(2));
        let t = st.disp.file.profiles[0].tint.unwrap();
        assert_eq!(t.color, crate::display::TINTS[2].1);
        assert!((t.strength - 0.6).abs() < 1e-4);
        st.disp.handle(Ui::TintOn);
        assert!(st.disp.file.profiles[0].tint.is_none());
    }
}

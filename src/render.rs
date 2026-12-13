//! Drawing. The scene, hairlines and the art card are drawn once per layout;
//! each tick only the small widget rectangles are restored from a saved copy
//! of the scene, redrawn, and sent to the screen.

use crate::art;
use crate::canvas::{mix, Canvas, Rect};
use crate::config::Config;
use crate::font::{Face, Fonts};
use crate::layout::{MonitorLayout, Widget};
use crate::sensors::{fmt_gb, fmt_rate, History, PeakKind, Peaks, Series, Snapshot};
use crate::theme::{CardArt, Palette, Scene, Skin, Theme};
use chrono::{DateTime, Datelike, Local, Timelike};
use std::path::PathBuf;

pub enum CardSource {
    Art(CardArt),
    Image(PathBuf),
}

pub struct Frame<'a> {
    pub snap: &'a Snapshot,
    pub hist: &'a History,
    pub peaks: &'a Peaks,
    pub now: DateTime<Local>,
    pub cfg: &'a Config,
    /// IdleFrame's own estimated draw (W) and lifetime energy (Wh).
    pub own_w: Option<f32>,
    pub own_wh: f64,
}

pub struct Screen {
    pub canvas: Canvas,
    pub layout: MonitorLayout,
    saved: Vec<(Rect, Vec<u32>)>,
    /// Tile under the mouse and how far its highlight has faded in (0..1).
    pub hover: Option<(Widget, f32)>,
}

const DASH: &str = "—";

fn opt(v: Option<f32>, dec: usize) -> String {
    match v {
        Some(x) => format!("{:.*}", dec, x),
        None => DASH.into(),
    }
}

fn short_cpu(n: &str) -> String {
    let mut s = n.to_string();
    for junk in ["(R)", "(TM)", "(tm)", "Processor", "CPU", "AMD ", "Intel ", "Core "] {
        s = s.replace(junk, "");
    }
    for cut in [" w/", "@", " with "] {
        if let Some(i) = s.find(cut) {
            s.truncate(i);
        }
    }
    if let Some(i) = s.find("-Core") {
        if let Some(sp) = s[..i].rfind(' ') {
            s.truncate(sp);
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase()
}

fn short_gpu(n: &str) -> String {
    n.replace("NVIDIA ", "").replace("GeForce ", "").replace(" GPU", "").to_uppercase()
}

fn fmt_uptime(s: u64) -> String {
    let d = s / 86400;
    let h = (s % 86400) / 3600;
    let m = (s % 3600) / 60;
    if d > 0 {
        format!("{d}D {h:02}H")
    } else {
        format!("{h:02}H {m:02}M")
    }
}

/// A temperature in the unit the user picked (colours stay based on Celsius).
fn temp(cfg: &Config, c: f32) -> f32 {
    if cfg.fahrenheit {
        c * 9.0 / 5.0 + 32.0
    } else {
        c
    }
}

fn temp_unit(cfg: &Config) -> &'static str {
    if cfg.fahrenheit {
        "°F"
    } else {
        "°C"
    }
}

fn temp_color(p: &Palette, t: Option<f32>) -> u32 {
    match t {
        Some(v) if v >= 90.0 => p.hot,
        Some(v) if v >= 80.0 => p.warm,
        _ => p.text,
    }
}

struct P<'a, 'b> {
    cv: &'a mut Canvas,
    f: &'a mut Fonts,
    c: &'a Palette,
    u: f32,
    fr: &'a Frame<'b>,
    skin: Skin,
}

/// Polished-chrome type: bright sky at the top, a hard dark horizon just
/// under the middle, the floor brightening towards the baseline.
fn chrome_at(t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let v = if t < 0.5 { 246.0 - 104.0 * (t / 0.5).powf(1.5) } else { 46.0 + 168.0 * ((t - 0.5) / 0.5).powf(1.25) };
    let c = |d: f32| (v + d).clamp(0.0, 255.0) as u32;
    c(-4.0) << 16 | c(-1.0) << 8 | c(5.0)
}

impl<'a, 'b> P<'a, 'b> {
    fn px(&self, v: f32) -> f32 {
        v * self.u
    }
    fn pi(&self, v: f32) -> i32 {
        (v * self.u).round().max(1.0) as i32
    }
    fn mono(&mut self, x: f32, y: f32, size: f32, t: &str, col: u32) -> f32 {
        let (px, tr) = (self.px(size), self.px(size * 0.14));
        self.f.draw(self.cv, Face::Mono, px, x, y, t, col, tr)
    }
    fn mono_r(&mut self, right: f32, y: f32, size: f32, t: &str, col: u32) -> f32 {
        let (px, tr) = (self.px(size), self.px(size * 0.14));
        self.f.draw_right(self.cv, Face::Mono, px, right, y, t, col, tr)
    }
    fn disp(&mut self, x: f32, y: f32, size: f32, t: &str, col: u32) -> f32 {
        let px = self.px(size);
        if self.skin == Skin::Chrome && col == self.c.text {
            let cap = self.f.cap_height(Face::Display, px).max(1.0);
            let top = y - cap;
            return self.f.draw_fill(self.cv, Face::Display, px, x, y, t, 0.0, &move |_, py| chrome_at((py as f32 + 0.5 - top) / cap));
        }
        self.f.draw(self.cv, Face::Display, px, x, y, t, col, 0.0)
    }
    fn disp_center(&mut self, cx: f32, y: f32, size: f32, t: &str, col: u32) -> f32 {
        let w = self.f.measure(Face::Display, self.px(size), t, 0.0);
        self.disp(cx - w / 2.0, y, size, t, col)
    }

    /// Without a tile, the hovered widget gets a bright rule along its top.
    fn lift(&mut self, r: Rect, hover: f32) {
        if hover <= 0.0 {
            return;
        }
        let len = (self.px(64.0) * hover) as i32;
        self.cv.fill(Rect::new(r.x, r.y, len, self.pi(2.0)), self.c.accent);
    }

    /// A square card with a soft gradient, a hairline edge and bright corner
    /// ticks. `hover` (0..1) lifts it under the mouse.
    fn tile(&mut self, r: Rect, shade: u32, alpha: u32, hover: f32) {
        let top = mix(shade, 0xffffff, (7.0 + 10.0 * hover) as u32);
        self.cv.grad_fill(r, top, shade, alpha);
        self.cv.frame(r, 1, 0xffffff, 34, 12);
        let t = self.pi(10.0);
        let w = self.px(1.4).round().max(1.0) as i32;
        let col = mix(self.c.dim, self.c.accent, (255.0 * hover) as u32);
        self.cv.fill(Rect::new(r.x, r.y, t, w), col);
        self.cv.fill(Rect::new(r.x, r.y, w, t), col);
        self.cv.fill(Rect::new(r.right() - t, r.bottom() - w, t, w), col);
        self.cv.fill(Rect::new(r.right() - w, r.bottom() - t, w, t), col);
        if hover > 0.0 {
            self.cv.frame(r, w, self.c.accent, (170.0 * hover) as u32, (60.0 * hover) as u32);
        }
    }

    fn header(&mut self, r: Rect, title: &str, right: &str) {
        let y = r.y as f32 + self.px(24.0);
        let x = r.x as f32 + self.px(16.0);
        let dot = self.pi(6.0);
        let (mx, my, h) = (x + dot as f32 / 2.0, y - self.px(4.0), dot as f32 / 2.0 + self.px(1.0));
        if self.skin == Skin::Chrome {
            // a pinched four-point star instead of the diamond
            let (a, b) = (h * 1.7, h * 0.32);
            self.cv.fill_poly(&[(mx, my - a), (mx + b, my - b), (mx + a, my), (mx + b, my + b), (mx, my + a), (mx - b, my + b), (mx - a, my), (mx - b, my - b)], self.c.text, 255);
        } else {
            self.cv.fill_poly(&[(mx, my - h), (mx + h, my), (mx, my + h), (mx - h, my)], self.c.accent, 255);
        }
        self.mono(x + self.px(13.0), y, 10.0, title, self.c.dim);
        if !right.is_empty() {
            let mut s = right.to_string();
            let max = r.w as f32 * 0.62;
            while s.len() > 3 && self.f.measure(Face::Mono, self.px(9.0), &s, self.px(1.26)) > max {
                s.pop();
            }
            self.mono_r(r.right() as f32 - self.px(16.0), y, 9.0, &s, self.c.label);
        }
    }

    /// Diamond gauge: the edge fills clockwise from the top with the load.
    fn dial(&mut self, r: Rect, value: Option<f32>, note: &str, col: u32) {
        let (cx, cy) = (r.x as f32 + self.px(64.0), r.y as f32 + self.px(89.0));
        let frac = (value.unwrap_or(0.0) / 100.0).clamp(0.0, 1.0);
        let (rad, th) = (self.px(48.0), self.px(8.0));
        let corner = |k: usize, r: f32| {
            let (dx, dy) = [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)][k % 4];
            (cx + dx * r, cy + dy * r)
        };
        let lerp = |a: (f32, f32), b: (f32, f32), t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
        for k in 0..4 {
            let (o0, o1, i0, i1) = (corner(k, rad), corner(k + 1, rad), corner(k, rad - th), corner(k + 1, rad - th));
            self.cv.fill_poly(&[o0, o1, i1, i0], self.c.line, 255);
            let t = (frac * 4.0 - k as f32).clamp(0.0, 1.0);
            if t > 0.0 {
                self.cv.fill_poly(&[o0, lerp(o0, o1, t), lerp(i0, i1, t), i0], col, 255);
            }
        }
        // needle ticks off the four points
        for k in 0..4 {
            let (a, b) = (corner(k, rad + self.px(2.0)), corner(k, rad + self.px(9.0)));
            self.cv.line_aa(a.0, a.1, b.0, b.1, self.c.faint);
        }
        let v = opt(value, 0);
        self.disp_center(cx, cy + self.px(10.0), 31.0, &v, self.c.text);
        let px = self.px(8.5);
        let tr = self.px(1.2);
        self.f.draw_center(self.cv, Face::Mono, px, cx, r.bottom() as f32 - self.px(5.0), note, self.c.label, tr);
    }

    fn bar(&mut self, x: i32, y: i32, w: i32, h: i32, frac: f32, col: u32) {
        self.cv.fill(Rect::new(x, y, w, h), self.c.line);
        self.cv.fill(Rect::new(x, y, (w as f32 * frac.clamp(0.0, 1.0)).round() as i32, h), col);
    }

    fn cells(&mut self, r: Rect, n: i32, frac: f32, col: u32) {
        let gap = self.pi(2.0);
        let sw = ((r.w - gap * (n - 1)) as f32 / n as f32).max(1.0);
        let lit = (frac.clamp(0.0, 1.0) * n as f32).round() as i32;
        for i in 0..n {
            let x = r.x as f32 + i as f32 * (sw + gap as f32);
            self.cv.fill(Rect::new(x.round() as i32, r.y, sw.round() as i32, r.h), if i < lit { col } else { self.c.line });
        }
    }

    /// Line graph of a series (newest on the right), optional area fill.
    fn spark(&mut self, g: Rect, s: &Series, max: f32, col: u32, area: bool) {
        let cap = s.cap();
        let vals: Vec<f32> = s.iter().collect();
        if vals.len() < 2 || g.w < 4 || g.h < 4 {
            return;
        }
        let max = max.max(1e-3);
        let off = cap - vals.len();
        let xs = |i: usize| g.x as f32 + (i + off) as f32 / (cap - 1) as f32 * (g.w - 1) as f32;
        let ys = |v: f32| g.bottom() as f32 - 1.0 - (v / max).clamp(0.0, 1.0) * (g.h - 2) as f32;
        if area {
            for px in xs(0).ceil() as i32..g.right() {
                let t = (px - g.x) as f32 / (g.w - 1) as f32 * (cap - 1) as f32 - off as f32;
                let i = (t.floor() as isize).clamp(0, vals.len() as isize - 1) as usize;
                let j = (i + 1).min(vals.len() - 1);
                let v = vals[i] + (vals[j] - vals[i]) * (t - i as f32).clamp(0.0, 1.0);
                let y = ys(v).round() as i32;
                for yy in y..g.bottom() - 1 {
                    let a = 64 - 58 * (yy - g.y) / g.h.max(1);
                    self.cv.blend(px, yy, col, a.max(0) as u32);
                }
            }
        }
        for i in 1..vals.len() {
            self.cv.line_aa(xs(i - 1), ys(vals[i - 1]), xs(i), ys(vals[i]), col);
        }
    }
}

impl Screen {
    pub fn new(layout: MonitorLayout) -> Screen {
        Screen { canvas: Canvas::new(layout.w, layout.h), layout, saved: vec![], hover: None }
    }

    pub fn draw_static(&mut self, f: &mut Fonts, t: &Theme, card: &CardSource, now: DateTime<Local>) {
        let l = self.layout.clone();
        let age = art::moon_age(now.timestamp());
        crate::theme::draw_scene(t, &mut self.canvas, &l, age);
        let u = l.u;
        let pal = &t.pal;
        let cv = &mut self.canvas;

        let mut rng = art::Rng::new((l.w as u64) << 20 ^ l.h as u64 ^ l.index as u64);
        match t.scene {
            Scene::Ridge => ridge_lines(cv, f, &l, pal, &mut rng),
            Scene::Lunar => lunar_lines(cv, f, &l, pal, &mut rng),
            Scene::Starfield => star_lines(cv, &l, pal, &mut rng),
            Scene::Mono => mono_lines(cv, f, &l, pal, &mut rng),
            _ => {}
        }
        // the skin's static parts: shadows behind loose text, rules, rails
        // chrome parts are rendered a widget at a time, so each lights only
        // its own small patch of the screen
        let mut look = crate::metal::Look::new(l.index as u64 + 7);
        look.glints = 1;
        look.glow = 0.35;
        look.shadow = 0.45;
        for (w, r) in &l.widgets {
            if *w == Widget::Card {
                continue;
            }
            let mut chrome = crate::metal::Metal::new();
            let r = *r;
            match t.skin {
                Skin::Tile => {}
                Skin::Loose | Skin::Rail | Skin::Chrome => {
                    scrim(cv, r, 56.0 * u, if t.skin == Skin::Chrome { 0.5 } else { 0.34 });
                }
            }
            if *w == Widget::Clock {
                if t.skin == Skin::Chrome {
                    // mirrored blades under the time
                    let (cx, y) = (clock_mid(&l, r), r.y as f32 + 140.0 * u);
                    let half = r.w as f32 * 0.46;
                    crate::sigil::needle(&mut chrome, (cx - 10.0 * u, y), (cx - half, y), 4.2 * u, crate::sigil::Taper::Blade, 0.0);
                    crate::sigil::needle(&mut chrome, (cx + 10.0 * u, y), (cx + half, y), 4.2 * u, crate::sigil::Taper::Blade, 0.0);
                    crate::sigil::spark(&mut chrome, cx, y, 6.0 * u, 13.0 * u, 1.0 * u);
                    chrome.render(cv, look);
                }
                continue;
            }
            let (x0, y0) = (r.x as f32, r.y as f32);
            match t.skin {
                Skin::Loose => {
                    cv.hline(r.x, r.x + (r.w as f32 * 0.72) as i32, r.y, pal.line);
                    cv.fill(Rect::new(r.x, r.y, (26.0 * u) as i32, (1.6 * u).max(1.0) as i32), pal.faint);
                }
                Skin::Rail => {
                    let x = r.x - (14.0 * u) as i32;
                    cv.vline(x, r.y, r.bottom(), pal.line);
                    cv.fill(Rect::new(x - (1.0 * u) as i32, r.y, (3.0 * u).max(2.0) as i32, (22.0 * u) as i32), pal.dim);
                    cv.hline(x, x + (6.0 * u) as i32, r.bottom(), pal.faint);
                }
                Skin::Chrome => {
                    // a blade along the top, thorn brackets on two corners
                    crate::sigil::rule(&mut chrome, (x0 + 6.0 * u, y0 + 1.0 * u), (x0 + r.w as f32 * 0.86, y0 + 1.0 * u), 3.4 * u);
                    let right_side = r.x + r.w / 2 > l.w / 2;
                    let (cx, dir) = if right_side { (x0 + r.w as f32, 1.0) } else { (x0, -1.0) };
                    crate::sigil::bracket(&mut chrome, cx + dir * 6.0 * u, r.bottom() as f32 + 6.0 * u, 26.0 * u, (dir, 1.0));
                }
                Skin::Tile => {}
            }
            chrome.render(cv, look);
        }
        if t.skin == Skin::Chrome {
            if !matches!(t.scene, Scene::Thorn | Scene::Liquid | Scene::Mercury) {
                // the axis everything mirrors about
                // broken wherever a widget sits on it
                let x = l.w / 2;
                let clear = (24.0 * u) as i32;
                let mut y = (l.h as f32 * 0.04) as i32;
                let end = (l.h as f32 * 0.96) as i32;
                let step = (7.0 * u).max(3.0) as i32;
                while y < end {
                    let under = cv.px[(y * cv.w + x) as usize];
                    let lit = (under >> 16 & 255).max(under >> 8 & 255) > 48;
                    if !lit && !l.widgets.iter().any(|(_, r)| x >= r.x - clear && x < r.right() + clear && y >= r.y - clear && y < r.bottom() + clear) {
                        cv.blend(x, y, pal.line, 255);
                    }
                    y += step;
                }
            }
        }
        // footer
        let foot = format!("IDLEFRAME / {} / {}·{}", t.name.to_uppercase(), l.index + 1, l.count);
        let fy = l.work.bottom() as f32 - 14.0 * u;
        f.draw_right(cv, Face::Mono, 8.5 * u, l.work.right() as f32 - 18.0 * u, fy, &foot, pal.faint, 1.6 * u);

        // the art card is static
        if let Some((_, r)) = l.widgets.iter().find(|w| w.0 == Widget::Card) {
            draw_card(cv, f, pal, *r, u, card, now, l.index as u32);
        }

        // remember the scene under each live widget
        self.saved = l.widgets.iter().filter(|w| w.0 != Widget::Card).map(|w| (w.1, self.canvas.copy_rect(w.1))).collect();
    }

    /// Redraw the live widgets that `which` selects; returns what changed.
    pub fn draw_dynamic(&mut self, f: &mut Fonts, t: &Theme, fr: &Frame, which: &dyn Fn(Widget) -> bool) -> Vec<Rect> {
        let mut dirty = Vec::new();
        let u = self.layout.u;
        let widgets = self.layout.widgets.clone();
        let mut shade_i = 0;
        for (w, r) in widgets {
            if w == Widget::Card {
                continue;
            }
            let shade = t.pal.tiles[shade_i % 4];
            if w != Widget::Clock {
                shade_i += 1;
            }
            if !which(w) {
                continue;
            }
            if let Some((sr, px)) = self.saved.iter().find(|s| s.0 == r) {
                let sr = sr.intersect(&self.canvas.bounds());
                for (j, y) in (sr.y..sr.bottom()).enumerate() {
                    let d = (y * self.canvas.w + sr.x) as usize;
                    let s = j * sr.w as usize;
                    self.canvas.px[d..d + sr.w as usize].copy_from_slice(&px[s..s + sr.w as usize]);
                }
            }
            self.canvas.set_clip(r);
            let mut p = P { cv: &mut self.canvas, f, c: &t.pal, u, fr, skin: t.skin };
            let hover = self.hover.filter(|h| h.0 == w).map_or(0.0, |h| h.1);
            if w != Widget::Clock {
                if t.skin == Skin::Tile {
                    p.tile(r, shade, t.pal.tile_alpha, hover);
                } else {
                    p.lift(r, hover);
                }
            }
            match w {
                Widget::Clock => clock(&mut p, r),
                Widget::Cpu => cpu(&mut p, r),
                Widget::Gpu => gpu(&mut p, r),
                Widget::System => system(&mut p, r),
                Widget::Activity => activity(&mut p, r),
                Widget::Peaks => peaks(&mut p, r),
                Widget::Card => {}
            }
            self.canvas.reset_clip();
            dirty.push(r);
        }
        dirty
    }
}


// ------------------------------------------------------------------ scene lines

/// Middle of the clock's content (chrome clocks are centred in their box).
fn clock_mid(_l: &MonitorLayout, r: Rect) -> f32 {
    r.x as f32 + r.w as f32 / 2.0
}

/// Darken softly behind loose text so it reads over the art.
fn scrim(cv: &mut Canvas, r: Rect, feather: f32, strength: f32) {
    let fe = feather.max(1.0);
    let o = r.inset(-(fe as i32));
    let o = o.intersect(&cv.bounds());
    for y in o.y..o.bottom() {
        let dy = (r.y - y).max(y - (r.bottom() - 1)).max(0) as f32;
        for x in o.x..o.right() {
            let dx = (r.x - x).max(x - (r.right() - 1)).max(0) as f32;
            let d = (dx * dx + dy * dy).sqrt() / fe;
            if d >= 1.0 {
                continue;
            }
            let k = 1.0 - d;
            let a = strength * k * k * (3.0 - 2.0 * k);
            let i = (y * cv.w + x) as usize;
            cv.px[i] = mix(cv.px[i], 0, (a * 255.0) as u32);
        }
    }
}

fn right_half(l: &MonitorLayout, r: &Rect) -> bool {
    r.x + r.w / 2 > l.w / 2
}

/// Ridge: survey lines. Contours run from each widget out to the screen
/// edge, and plumb lines drop from the sky to the ridges with altitudes.
fn ridge_lines(cv: &mut Canvas, f: &mut Fonts, l: &MonitorLayout, pal: &Palette, rng: &mut art::Rng) {
    let u = l.u;
    for (w, r) in &l.widgets {
        if *w == Widget::Card {
            continue;
        }
        let y = r.y - (12.0 * u) as i32;
        if right_half(l, r) {
            cv.hline(r.right() - (40.0 * u) as i32, l.w - 1, y, pal.line);
            cv.vline(r.right() - (40.0 * u) as i32, y - (4.0 * u) as i32, y + (4.0 * u) as i32, pal.faint);
        } else {
            cv.hline(0, r.x + (40.0 * u) as i32, y, pal.line);
            cv.vline(r.x + (40.0 * u) as i32, y - (4.0 * u) as i32, y + (4.0 * u) as i32, pal.faint);
        }
    }
    let busy = |x: i32, y0: i32, y1: i32| l.widgets.iter().any(|(_, r)| x > r.x - (30.0 * u) as i32 && x < r.right() + (30.0 * u) as i32 && y1 > r.y && y0 < r.bottom());
    let mut made = 0;
    for _ in 0..30 {
        if made == 3 {
            break;
        }
        let x = (rng.range(0.25, 0.9) * l.w as f32) as i32;
        let (y0, y1) = ((rng.range(0.06, 0.2) * l.h as f32) as i32, (rng.range(0.48, 0.62) * l.h as f32) as i32);
        if busy(x, y0, y1) {
            continue;
        }
        made += 1;
        cv.vdash(x, y0, y1, (2.0 * u).max(1.0) as i32, (4.0 * u) as i32, pal.line);
        cv.cross(x, y1, (4.0 * u) as i32, pal.faint);
        let alt = 900 + (rng.f() * 2600.0) as i32;
        f.draw(cv, Face::Mono, 8.5 * u, x as f32 + 7.0 * u, y1 as f32 + 3.0 * u, &format!("ALT {} {:03} M", alt / 1000, alt % 1000), pal.faint, 1.2 * u);
        f.draw(cv, Face::Mono, 8.0 * u, x as f32 + 7.0 * u, y0 as f32 + 3.0 * u, &format!("{:02}°{:02}'N", 30 + (rng.f() * 20.0) as i32, (rng.f() * 59.0) as i32), pal.line, 1.2 * u);
    }
}

/// Where the lunar scene puts the moon (keep in step with theme.rs).
fn moon_at(l: &MonitorLayout) -> (f32, f32, f32) {
    crate::theme::lunar_moon(l)
}

/// Lunar: bearing rays out of the moon and leaders from each widget to the
/// orbit ring.
fn lunar_lines(cv: &mut Canvas, f: &mut Fonts, l: &MonitorLayout, pal: &Palette, rng: &mut art::Rng) {
    let u = l.u;
    let (cx, cy, r) = moon_at(l);
    let toward_left = cx > l.w as f32 / 2.0;
    for k in 0..4 {
        let base = if toward_left { 180.0 } else { 0.0 };
        let deg: f32 = base + [-34.0, -12.0, 15.0, 38.0][k] + rng.range(-4.0, 4.0);
        let a = deg.to_radians();
        let (dx, dy) = (a.cos(), -a.sin());
        let (r0, r1) = (r * 1.75, r * rng.range(2.3, 3.1));
        let (x0, y0, x1, y1) = (cx + dx * r0, cy + dy * r0, cx + dx * r1, cy + dy * r1);
        cv.line_aa(x0, y0, x1, y1, pal.line);
        let lab = format!("{:03.0}°", (360.0 + 90.0 - deg).rem_euclid(360.0));
        f.draw(cv, Face::Mono, 8.0 * u, x1 + 4.0 * u, y1 + 3.0 * u, &lab, pal.faint, 1.2 * u);
    }
    let ring = r * 1.32;
    for (w, rc) in &l.widgets {
        if *w == Widget::Card {
            continue;
        }
        let y = rc.y as f32 + 24.0 * u;
        let dy = y - cy;
        if dy.abs() >= ring * 0.95 {
            continue;
        }
        let ex = cx - (ring * ring - dy * dy).sqrt() * if toward_left { 1.0 } else { -1.0 };
        let sx = if toward_left { rc.right() as f32 + 14.0 * u } else { rc.x as f32 - 14.0 * u };
        if (ex > sx) != toward_left {
            continue;
        }
        cv.hdash(sx.min(ex) as i32, sx.max(ex) as i32, y as i32, 1, (3.0 * u) as i32, pal.line);
        cv.fill(Rect::new(ex as i32 - 1, y as i32 - 1, 3, 3), pal.dim);
    }
}

/// Starfield: the widgets joined up like a constellation, and a couple of
/// meteors.
fn star_lines(cv: &mut Canvas, l: &MonitorLayout, pal: &Palette, rng: &mut art::Rng) {
    let u = l.u;
    let (mx, my) = (l.w as f32 / 2.0, l.h as f32 / 2.0);
    let mut ws: Vec<Rect> = l.widgets.iter().map(|w| w.1).collect();
    ws.sort_by(|a, b| {
        let ang = |r: &Rect| (r.y as f32 + r.h as f32 / 2.0 - my).atan2(r.x as f32 + r.w as f32 / 2.0 - mx);
        ang(a).total_cmp(&ang(b))
    });
    let corner = |r: &Rect, toward: (f32, f32)| {
        let cs = [(r.x, r.y), (r.right(), r.y), (r.x, r.bottom()), (r.right(), r.bottom())];
        let c = cs.iter().min_by(|a, b| {
            let d = |p: &(i32, i32)| (p.0 as f32 - toward.0).hypot(p.1 as f32 - toward.1);
            d(a).total_cmp(&d(b))
        });
        let c = *c.unwrap();
        (c.0 as f32, c.1 as f32)
    };
    let n = ws.len();
    if n >= 2 {
        for i in 0..n {
            let (a, b) = (ws[i], ws[(i + 1) % n]);
            if n == 2 && i == 1 {
                break;
            }
            let ca = (a.x as f32 + a.w as f32 / 2.0, a.y as f32 + a.h as f32 / 2.0);
            let cb = (b.x as f32 + b.w as f32 / 2.0, b.y as f32 + b.h as f32 / 2.0);
            let (p, q) = (corner(&a, cb), corner(&b, ca));
            // step out of the corner a little so the line floats
            let off = |p: (f32, f32), r: &Rect| {
                let dx = if p.0 > r.x as f32 { 10.0 } else { -10.0 };
                let dy = if p.1 > r.y as f32 { 10.0 } else { -10.0 };
                (p.0 + dx * u, p.1 + dy * u)
            };
            let (p, q) = (off(p, &a), off(q, &b));
            cv.line_aa(p.0, p.1, q.0, q.1, 0x262626);
            for c in [p, q] {
                cv.cross(c.0 as i32, c.1 as i32, (3.0 * u) as i32, pal.faint);
            }
        }
    }
    for _ in 0..2 {
        let (x, y) = (rng.range(0.2, 0.8) * l.w as f32, rng.range(0.08, 0.4) * l.h as f32);
        let len = rng.range(0.08, 0.16) * l.w as f32;
        let a: f32 = rng.range(0.35, 0.6);
        let steps = (len / 2.0) as i32;
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let (px, py) = (x - a.cos() * len * t, y - a.sin() * len * t);
            let v = 150.0 * (1.0 - t).powf(1.6);
            cv.blend(px as i32, py as i32, art::gray(v), 255);
        }
    }
}

/// Mono: the block's edges carried right across the screen as cut lines,
/// with crop marks and its size.
fn mono_lines(cv: &mut Canvas, f: &mut Fonts, l: &MonitorLayout, pal: &Palette, rng: &mut art::Rng) {
    let u = l.u;
    let block: Vec<Rect> = l.widgets.iter().filter(|w| w.0 != Widget::Card).map(|w| w.1).collect();
    if block.is_empty() {
        return;
    }
    let x0 = block.iter().map(|r| r.x).min().unwrap();
    let y0 = block.iter().map(|r| r.y).min().unwrap();
    let x1 = block.iter().map(|r| r.right()).max().unwrap();
    let y1 = block.iter().map(|r| r.bottom()).max().unwrap();
    let g = (12.0 * u) as i32;
    let c = 0x1c1c1c;
    cv.hline(0, l.w - 1, y0 - g, c);
    cv.hline(0, l.w - 1, y1 + g, c);
    cv.vline(x0 - g, 0, l.h - 1, c);
    cv.vline(x1 + g, 0, l.h - 1, c);
    for (x, y) in [(x0 - g, y0 - g), (x1 + g, y0 - g), (x0 - g, y1 + g), (x1 + g, y1 + g)] {
        cv.cross(x, y, (7.0 * u) as i32, pal.faint);
    }
    f.draw(cv, Face::Mono, 8.5 * u, (x1 + g) as f32 + 8.0 * u, (y1 + g) as f32 + 14.0 * u, &format!("{} × {} PX", x1 - x0, y1 - y0), pal.faint, 1.2 * u);
    // a couple more cuts on the grid, off the block
    let step = ((28.0 * u).round() as i32).max(10);
    for _ in 0..2 {
        let gx = ((rng.range(0.55, 0.95) * l.w as f32) as i32 / step) * step + step / 2;
        let gy = ((rng.range(0.2, 0.9) * l.h as f32) as i32 / step) * step + step / 2;
        cv.vdash(gx, 0, l.h - 1, 1, (3.0 * u) as i32, 0x161616);
        cv.hdash(0, l.w - 1, gy, 1, (3.0 * u) as i32, 0x161616);
        cv.cross(gx, gy, (5.0 * u) as i32, pal.label);
        f.draw(cv, Face::Mono, 8.0 * u, gx as f32 + 7.0 * u, gy as f32 - 6.0 * u, &format!("{:04}·{:04}", gx, gy), pal.faint, 1.2 * u);
    }
}

// ------------------------------------------------------------------ card

fn draw_card(cv: &mut Canvas, f: &mut Fonts, pal: &Palette, r: Rect, u: f32, src: &CardSource, now: DateTime<Local>, seed: u32) {
    cv.grad_fill(r, mix(pal.tiles[2], 0xffffff, 7), pal.tiles[2], 240);
    cv.frame(r, 1, 0xffffff, 34, 12);
    let pad = (12.0 * u) as i32;
    let side = r.w - 2 * pad;
    let a = Rect::new(r.x + pad, r.y + pad, side, side);
    cv.fill(a, 0x040404);
    let (cx, cy) = (a.x as f32 + side as f32 / 2.0, a.y as f32 + side as f32 / 2.0);
    let age = art::moon_age(now.timestamp());
    let (title, sub, info) = match src {
        CardSource::Art(CardArt::Moon) => {
            cv.set_clip(a);
            art::stars(cv, a, 0.5, seed as u64 + 5, None);
            art::moon(cv, cx, cy, side as f32 * 0.34, age, 4242, 1.0);
            cv.reset_clip();
            let ill = art::moon_illumination(age) * 100.0;
            ("LUNA".to_string(), format!("{} · {:.0}%", art::moon_phase_name(age), ill), format!("AGE {:.1} D · 384 400 KM", age * 29.53))
        }
        CardSource::Art(CardArt::Planet) => {
            cv.set_clip(a);
            art::stars(cv, a, 0.6, seed as u64 + 9, None);
            art::planet(cv, cx, cy, side as f32 * 0.2, 6);
            cv.reset_clip();
            ("RINGED GIANT".to_string(), "SIXTH FROM THE SUN".to_string(), "9.5 AU · 29.4 YR ORBIT".to_string())
        }
        CardSource::Art(CardArt::Sigil) => {
            let day = now.ordinal();
            cv.set_clip(a);
            let s = (day as u64) << 8 | seed as u64;
            let mut m = crate::sigil::crest(s);
            let (x0, y0, x1, y1) = m.bounds();
            let k = side as f32 * 0.86 / (x1 - x0).max(y1 - y0);
            m.place(k, cx - (x0 + x1) / 2.0 * k, cy - (y0 + y1) / 2.0 * k);
            let mut look = crate::metal::Look::new(s);
            look.glints = 3;
            m.render(cv, look);
            cv.reset_clip();
            (format!("SIGIL {day:03}"), "A NEW MARK EVERY DAY".to_string(), now.format("%d.%m.%Y").to_string())
        }
        CardSource::Image(p) => {
            match art::load_card_image(p, side as u32, side as u32, true) {
                Some(img) => art::blit_image(cv, &img, a.x, a.y),
                None => crate::log(&format!("couldn't load card image {}", p.display())),
            }
            art::vignette_bottom(cv, a, 0.5);
            let name = p.file_stem().map(|s| s.to_string_lossy().replace(['_', '-'], " ").to_uppercase()).unwrap_or_default();
            (name, "FROM YOUR CARDS FOLDER".to_string(), now.format("%d.%m.%Y").to_string())
        }
    };
    cv.outline(a, pal.line);
    // corner ticks on the art
    cv.corners(a.inset(-(3.0 * u) as i32), (8.0 * u) as i32, pal.faint);
    let x = (r.x + pad) as f32;
    let mut y = a.bottom() as f32 + 36.0 * u;
    let mut t = title;
    while t.len() > 2 && f.measure(Face::Display, 24.0 * u, &t, 0.0) > side as f32 {
        t.pop();
    }
    f.draw(cv, Face::Display, 24.0 * u, x, y, &t, pal.text, 0.0);
    y += 22.0 * u;
    f.draw(cv, Face::Mono, 9.5 * u, x, y, &sub, pal.dim, 1.4 * u);
    y += 18.0 * u;
    f.draw(cv, Face::Mono, 9.0 * u, x, y, &info, pal.label, 1.3 * u);
}

// ------------------------------------------------------------------ widgets

fn clock(p: &mut P, r: Rect) {
    let now = p.fr.now;
    let cfg = p.fr.cfg;
    let (h, ampm) = if cfg.clock_24h {
        (now.hour(), "")
    } else {
        let h = now.hour() % 12;
        (if h == 0 { 12 } else { h }, if now.hour() < 12 { "AM" } else { "PM" })
    };
    let time = if cfg.clock_24h { format!("{:02}:{:02}", h, now.minute()) } else { format!("{}:{:02}", h, now.minute()) };
    let centred = p.skin == Skin::Chrome;
    let base = r.y as f32 + p.px(118.0);
    let mut size = 150.0;
    let maxw = r.w as f32 * 0.8;
    while size > 60.0 && p.f.measure(Face::Display, p.px(size), &time, 0.0) > maxw {
        size -= 4.0;
    }
    let tw = p.f.measure(Face::Display, p.px(size), &time, 0.0);
    let x = if centred { r.x as f32 + (r.w as f32 - tw) / 2.0 } else { r.x as f32 - p.px(4.0) };
    let w = p.disp(x, base, size, &time, p.c.text);
    let mut sx = x + w + p.px(10.0);
    if cfg.show_seconds {
        sx += p.disp(sx, base, size * 0.28, &format!("{:02}", now.second()), p.c.label) + p.px(8.0);
    }
    if !ampm.is_empty() {
        p.mono(sx, base, 12.0, ampm, p.c.dim);
    }
    // seconds as a fine ruler under the time
    let ry = (base + p.px(14.0)) as i32;
    let rw = (w as i32).max(1);
    let rx = if centred { x as i32 } else { r.x };
    let s = now.second() as i32;
    for i in 0..60 {
        let tx = rx + rw * i / 60;
        let tall = i % 15 == 0;
        let hh = if tall { p.pi(6.0) } else { p.pi(3.0) };
        let col = if i == s { p.c.accent } else if i < s { p.c.dim } else { p.c.line };
        p.cv.vline(tx, ry, ry + hh, col);
    }
    let date = now.format("%A  %d %B %Y").to_string().to_uppercase();
    let line_x = |p: &mut P, size: f32, t: &str| {
        if centred {
            let w = p.f.measure(Face::Mono, p.px(size), t, p.px(size * 0.14));
            r.x as f32 + (r.w as f32 - w) / 2.0
        } else {
            r.x as f32
        }
    };
    let dx = line_x(p, 11.5, &date);
    p.mono(dx, base + p.px(if centred { 50.0 } else { 44.0 }), 11.5, &date, p.c.dim);
    let age = art::moon_age(now.timestamp());
    let info = format!(
        "WK {:02}  ·  DAY {:03}  ·  UP {}  ·  {} {:.0}%",
        now.iso_week().week(),
        now.ordinal(),
        fmt_uptime(p.fr.snap.uptime_secs),
        art::moon_phase_name(age),
        art::moon_illumination(age) * 100.0
    );
    let ix = line_x(p, 9.5, &info);
    p.mono(ix, base + p.px(if centred { 70.0 } else { 66.0 }), 9.5, &info, p.c.label);
}

/// Three small stats beside the dial: label above, value below.
fn minis(p: &mut P, r: Rect, items: &[(&str, String, &str, u32)]) {
    let lab_y = r.y as f32 + p.px(56.0);
    let val_y = r.y as f32 + p.px(84.0);
    for (i, (l, v, unit, col)) in items.iter().enumerate() {
        let x = r.x as f32 + p.px(132.0 + i as f32 * 102.0);
        p.mono(x, lab_y, 8.5, l, p.c.label);
        let w = p.disp(x, val_y, 23.0, v, *col);
        if *v != DASH && !unit.is_empty() {
            p.mono(x + w + p.px(3.0), val_y, 8.5, unit, p.c.label);
        }
    }
}

fn cpu(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let cfg = p.fr.cfg;
    let src = if s.cpu_sensor_source.is_empty() { String::new() } else { format!(" · {}", s.cpu_sensor_source) };
    p.header(r, "CPU", &format!("{}{}", short_cpu(&s.cpu_name), src));
    p.dial(r, s.cpu_usage, "LOAD %", p.c.accent);
    let ghz = s.cpu_freq_mhz.map(|m| m / 1000.0);
    minis(
        p,
        r,
        &[
            ("TEMP", opt(s.cpu_temp.map(|t| temp(cfg, t)), 0), temp_unit(cfg), temp_color(p.c, s.cpu_temp)),
            ("POWER", opt(s.cpu_power, 1), "W", p.c.text),
            ("CLOCK", opt(ghz, 2), "GHZ", p.c.text),
        ],
    );
    // per-thread load
    let n = s.cpu_cores.len() as i32;
    if n > 0 {
        let y0 = r.y + p.pi(100.0);
        let hh = p.pi(42.0);
        let x0 = r.x + p.pi(132.0);
        let ww = r.w - p.pi(148.0);
        let gap = p.pi(2.0);
        let bw = ((ww - gap * (n - 1)) as f32 / n as f32).max(1.0);
        for (i, v) in s.cpu_cores.iter().enumerate() {
            let bx = (x0 as f32 + i as f32 * (bw + gap as f32)).round() as i32;
            p.cv.fill_alpha(Rect::new(bx, y0, bw.round() as i32, hh), p.c.line, 200);
            let fh = (hh as f32 * v / 100.0).round().max(2.0) as i32;
            let col = if *v > 85.0 { p.c.text } else { p.c.accent };
            p.cv.grad_fill(Rect::new(bx, y0 + hh - fh, bw.round() as i32, fh), col, mix(col, p.c.line, 110), 255);
        }
    }
}

fn gpu(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let cfg = p.fr.cfg;
    let Some(g) = &s.gpu else {
        p.header(r, "GPU", "NOT DETECTED");
        p.mono(r.x as f32 + p.px(16.0), r.y as f32 + p.px(70.0), 10.0, "NO NVIDIA GPU / NVML", p.c.label);
        return;
    };
    p.header(r, "GPU", &short_gpu(&g.name));
    p.dial(r, g.usage, if g.awake { "LOAD %" } else { "ASLEEP" }, p.c.accent);
    minis(
        p,
        r,
        &[
            ("TEMP", opt(g.temp.map(|t| temp(cfg, t)), 0), temp_unit(cfg), temp_color(p.c, g.temp)),
            ("POWER", opt(g.power, 1), "W", p.c.text),
            ("CORE", g.clock_core.map(|v| v.to_string()).unwrap_or(DASH.into()), "MHZ", p.c.text),
        ],
    );
    let frac = match (g.vram_used, g.vram_total) {
        (Some(u), Some(t)) if t > 0 => u as f32 / t as f32,
        _ => 0.0,
    };
    let x = r.x as f32 + p.px(132.0);
    let vr = match (g.vram_used, g.vram_total) {
        (Some(u), Some(t)) => format!("VRAM {} / {} GB", fmt_gb(u), fmt_gb(t)),
        _ => "VRAM —".into(),
    };
    p.mono(x, r.y as f32 + p.px(112.0), 8.5, &vr, p.c.label);
    let cells = Rect::new(x as i32, r.y + p.pi(120.0), r.w - p.pi(148.0), p.pi(6.0));
    p.cells(cells, 28, frac, p.c.accent);
    let mut extra = Vec::new();
    if let Some(m) = g.clock_mem {
        extra.push(format!("MEM {m}"));
    }
    if let Some(ps) = g.pstate {
        extra.push(format!("P{ps}"));
    }
    if let Some(l) = g.power_limit {
        extra.push(format!("LIMIT {:.0}W", l));
    }
    p.mono(x, r.y as f32 + p.px(143.0), 8.5, &extra.join("  ·  "), p.c.label);
}

fn system(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    p.header(r, "SYSTEM", &format!("UP {}", fmt_uptime(s.uptime_secs)));
    let x = r.x as f32 + p.px(16.0);
    let vx = x + p.px(54.0);
    let col2 = x + p.px(210.0);
    let rows = [r.y as f32 + p.px(54.0), r.y as f32 + p.px(78.0), r.y as f32 + p.px(102.0)];
    let pct = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
    p.mono(x, rows[0], 9.0, "MEM", p.c.label);
    p.mono(vx, rows[0], 11.5, &format!("{} / {} GB", fmt_gb(s.mem_used), fmt_gb(s.mem_total)), p.c.text);
    let bx = col2 as i32;
    let bw = (r.right() as f32 - p.px(56.0)) as i32 - bx;
    p.bar(bx, (rows[0] - p.px(6.0)) as i32, bw, p.pi(5.0), pct, p.c.accent);
    p.mono_r(r.right() as f32 - p.px(16.0), rows[0], 11.0, &format!("{:.0}%", pct * 100.0), if pct > 0.9 { p.c.warm } else { p.c.text });
    let rate = |v: Option<f64>| v.map(|b| {
        let (a, u) = fmt_rate(b);
        format!("{a} {u}")
    }).unwrap_or(DASH.into());
    p.mono(x, rows[1], 9.0, "NET", p.c.label);
    p.mono(vx, rows[1], 11.5, &format!("↓ {}", rate(s.net_rx)), p.c.text);
    p.mono(col2, rows[1], 11.5, &format!("↑ {}", rate(s.net_tx)), p.c.dim);
    p.mono(x, rows[2], 9.0, "DISK", p.c.label);
    p.mono(vx, rows[2], 11.5, &format!("R {}", rate(s.disk_read)), p.c.text);
    p.mono(col2, rows[2], 11.5, &format!("W {}", rate(s.disk_write)), p.c.dim);
    // IdleFrame's own share of the CPU package power, and its running total
    let y = r.y as f32 + p.px(130.0);
    p.cv.hdash(x as i32, (r.right() as f32 - p.px(16.0)) as i32, (y - p.px(15.0)) as i32, 1, p.pi(3.0), p.c.line);
    p.mono(x, y, 9.0, "SELF", p.c.label);
    let now_w = p.fr.own_w.map(crate::selfpower::fmt_watts).unwrap_or(DASH.into());
    p.mono(vx, y, 11.5, &now_w, p.c.text);
    p.mono(col2, y, 11.5, &crate::selfpower::fmt_energy(p.fr.own_wh), p.c.dim);
    p.mono_r(r.right() as f32 - p.px(16.0), y, 8.5, "TOTAL · EST", p.c.faint);
}

fn activity(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let h = p.fr.hist;
    p.header(r, "LOAD · 3 MIN", "CPU + GPU (GRAY)");
    let g = Rect::new(r.x + p.pi(16.0), r.y + p.pi(34.0), r.w - p.pi(32.0), p.pi(58.0));
    for q in 1..4 {
        let y = g.y + g.h * q / 4;
        p.cv.hdash(g.x, g.right() - 1, y, 1, p.pi(4.0), p.c.line);
    }
    p.cv.hline(g.x, g.right() - 1, g.bottom() - 1, p.c.faint);
    p.spark(g, &h.gpu, 100.0, p.c.label, false);
    p.spark(g, &h.cpu, 100.0, p.c.accent, true);
    // power strip
    let y = r.y as f32 + p.px(116.0);
    p.mono(r.x as f32 + p.px(16.0), y, 9.0, "POWER", p.c.label);
    let total = s.total_power();
    let w = p.disp(r.x as f32 + p.px(70.0), y + p.px(2.0), 17.0, &opt(total, 0), p.c.text);
    p.mono(r.x as f32 + p.px(73.0) + w, y, 8.5, "W", p.c.label);
    let pg = Rect::new(r.x + p.pi(130.0), r.y + p.pi(100.0), r.w - p.pi(146.0), p.pi(36.0));
    let max = (h.power.max() * 1.15).max(30.0);
    p.cv.hline(pg.x, pg.right() - 1, pg.bottom() - 1, p.c.faint);
    p.spark(pg, &h.power, max, p.c.dim, true);
}

fn peaks(p: &mut P, r: Rect) {
    let pk = p.fr.peaks;
    p.header(r, "PEAKS", &format!("SINCE {:02}:{:02}", pk.since.0, pk.since.1));
    let items: [(PeakKind, &str, &str); 8] = [
        (PeakKind::CpuLoad, "CPU", "%"),
        (PeakKind::GpuLoad, "GPU", "%"),
        (PeakKind::CpuTemp, "CPU", "°C"),
        (PeakKind::GpuTemp, "GPU", "°C"),
        (PeakKind::CpuPower, "CPU", "W"),
        (PeakKind::GpuPower, "GPU", "W"),
        (PeakKind::TotalPower, "SYS", "W"),
        (PeakKind::NetDown, "NET↓", ""),
    ];
    let cw = (r.w as f32 - p.px(32.0)) / 2.0;
    for (i, (k, name, unit)) in items.iter().enumerate() {
        let col = (i % 2) as f32;
        let row = (i / 2) as f32;
        let x = r.x as f32 + p.px(16.0) + col * (cw + p.px(0.0));
        let y = r.y as f32 + p.px(50.0) + row * p.px(25.0);
        let pv = pk.get(*k);
        let v = if pv.at.is_none() {
            DASH.to_string()
        } else {
            match k {
                PeakKind::NetDown => {
                    let (a, b) = fmt_rate(pv.value as f64);
                    format!("{a} {b}")
                }
                PeakKind::CpuPower | PeakKind::GpuPower => format!("{:.1}{unit}", pv.value),
                PeakKind::CpuTemp | PeakKind::GpuTemp => format!("{:.0}{}", temp(p.fr.cfg, pv.value), temp_unit(p.fr.cfg)),
                _ => format!("{:.0}{unit}", pv.value),
            }
        };
        p.mono(x, y, 8.5, name, p.c.label);
        let vc = match k {
            PeakKind::CpuTemp | PeakKind::GpuTemp => temp_color(p.c, Some(pv.value)),
            _ => p.c.text,
        };
        p.mono(x + p.px(44.0), y, 11.0, &v, vc);
        if let Some((h, m)) = pv.at {
            p.mono_r(x + cw - p.px(14.0), y, 8.5, &format!("{h:02}:{m:02}"), p.c.faint);
        }
    }
}

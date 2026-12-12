//! Drawing. The scene, hairlines and the art card are drawn once per layout;
//! each tick only the small widget rectangles are restored from a saved copy
//! of the scene, redrawn, and sent to the screen.

use crate::art;
use crate::canvas::{Canvas, Rect};
use crate::config::Config;
use crate::font::{Face, Fonts};
use crate::layout::{MonitorLayout, Widget};
use crate::sensors::{fmt_gb, fmt_rate, History, PeakKind, Peaks, Series, Snapshot};
use crate::theme::{CardArt, Palette, Theme};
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
}

pub struct Screen {
    pub canvas: Canvas,
    pub layout: MonitorLayout,
    saved: Vec<(Rect, Vec<u32>)>,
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
        self.f.draw(self.cv, Face::Display, px, x, y, t, col, 0.0)
    }

    /// Tile background, a brighter left edge and a corner tick.
    fn tile(&mut self, r: Rect, shade: u32, alpha: u32) {
        self.cv.fill_alpha(r, shade, alpha);
        self.cv.vline(r.x, r.y, r.bottom() - 1, self.c.faint);
        let t = self.pi(7.0);
        self.cv.hline(r.x, r.x + t, r.y, self.c.dim);
        self.cv.hline(r.right() - t, r.right() - 1, r.bottom() - 1, self.c.faint);
    }

    fn header(&mut self, r: Rect, code: &str, title: &str, right: &str) -> f32 {
        let y = r.y as f32 + self.px(22.0);
        let x = r.x as f32 + self.px(16.0);
        let w = self.mono(x, y, 9.5, code, self.c.faint);
        self.mono(x + w + self.px(10.0), y, 9.5, title, self.c.label);
        if !right.is_empty() {
            let mut s = right.to_string();
            let max = r.w as f32 * 0.55;
            while s.len() > 3 && self.f.measure(Face::Mono, self.px(9.5), &s, self.px(1.3)) > max {
                s.pop();
            }
            self.mono_r(r.right() as f32 - self.px(16.0), y, 9.5, &s, self.c.faint);
        }
        y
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
                self.cv.fill_alpha(Rect::new(px, y, 1, g.bottom() - 1 - y), col, 22);
            }
        }
        for i in 1..vals.len() {
            self.cv.line_aa(xs(i - 1), ys(vals[i - 1]), xs(i), ys(vals[i]), col);
        }
    }
}

impl Screen {
    pub fn new(layout: MonitorLayout) -> Screen {
        Screen { canvas: Canvas::new(layout.w, layout.h), layout, saved: vec![] }
    }

    pub fn draw_static(&mut self, f: &mut Fonts, t: &Theme, card: &CardSource, now: DateTime<Local>) {
        let l = self.layout.clone();
        let age = art::moon_age(now.timestamp());
        crate::theme::draw_scene(t, &mut self.canvas, &l, age);
        let u = l.u;
        let pal = &t.pal;
        let cv = &mut self.canvas;

        // hairlines tying the widgets to the screen edges
        let mut rng = art::Rng::new((l.w as u64) << 20 ^ l.h as u64 ^ l.index as u64);
        let right_side = l.widgets.iter().map(|w| w.1.x).min().unwrap_or(0) > l.w / 2;
        for (w, r) in &l.widgets {
            if *w == Widget::Card {
                continue;
            }
            let ext = (rng.range(40.0, 220.0) * u) as i32;
            if right_side {
                cv.hline(r.x - ext, l.w - 1, r.y, pal.line);
            } else {
                cv.hline(0, r.right() + ext, r.y, pal.line);
            }
        }
        if let (Some(top), Some(bot)) = (l.widgets.iter().map(|w| w.1.y).min(), l.widgets.iter().map(|w| w.1.bottom()).max()) {
            let lx = if right_side { l.widgets.iter().map(|w| w.1.right()).max().unwrap() + (14.0 * u) as i32 } else { l.widgets.iter().map(|w| w.1.x).min().unwrap() - (14.0 * u) as i32 };
            cv.vline(lx, top - (60.0 * u) as i32, bot + (60.0 * u) as i32, pal.line);
            let mut y = top;
            let mut k = 0;
            while y <= bot {
                let len = if k % 4 == 0 { 6.0 } else { 3.0 };
                cv.hline(lx - (len * u) as i32, lx, y, if k % 4 == 0 { pal.faint } else { pal.line });
                y += (24.0 * u) as i32;
                k += 1;
            }
        }
        // a couple of loose lines across the scene with coordinates
        for i in 0..3 {
            let horizontal = rng.f() > 0.4;
            let pos = rng.range(0.1, 0.9);
            if horizontal {
                let y = (pos * l.h as f32) as i32;
                let x0 = (rng.range(0.0, 0.5) * l.w as f32) as i32;
                let x1 = x0 + (rng.range(0.2, 0.5) * l.w as f32) as i32;
                cv.hdash(x0, x1, y, (1.0 * u).max(1.0) as i32, (5.0 * u) as i32, pal.line);
                f.draw(cv, Face::Mono, 8.5 * u, x1 as f32 + 6.0 * u, y as f32 + 3.0 * u, &format!("{:02}·Y{:04}", i + 1, y), pal.faint, 1.2 * u);
            } else {
                let x = (pos * l.w as f32) as i32;
                let y0 = (rng.range(0.0, 0.4) * l.h as f32) as i32;
                let y1 = y0 + (rng.range(0.15, 0.4) * l.h as f32) as i32;
                cv.vdash(x, y0, y1, (1.0 * u).max(1.0) as i32, (5.0 * u) as i32, pal.line);
                f.draw(cv, Face::Mono, 8.5 * u, x as f32 + 5.0 * u, y1 as f32 + 10.0 * u, &format!("{:02}·X{:04}", i + 1, x), pal.faint, 1.2 * u);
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

    pub fn draw_dynamic(&mut self, f: &mut Fonts, t: &Theme, fr: &Frame) -> Vec<Rect> {
        let mut dirty = Vec::new();
        let u = self.layout.u;
        let widgets = self.layout.widgets.clone();
        let mut shade_i = 0;
        for (w, r) in widgets {
            if w == Widget::Card {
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
            let mut p = P { cv: &mut self.canvas, f, c: &t.pal, u, fr };
            if w != Widget::Clock {
                let shade = t.pal.tiles[shade_i % 4];
                shade_i += 1;
                p.tile(r, shade, t.pal.tile_alpha);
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

// ------------------------------------------------------------------ card

fn draw_card(cv: &mut Canvas, f: &mut Fonts, pal: &Palette, r: Rect, u: f32, src: &CardSource, now: DateTime<Local>, seed: u32) {
    cv.fill(r, pal.tiles[2]);
    cv.vline(r.x, r.y, r.bottom() - 1, pal.faint);
    cv.hline(r.x, r.x + (7.0 * u) as i32, r.y, pal.dim);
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
    let x = r.x as f32 - p.px(4.0);
    let base = r.y as f32 + p.px(118.0);
    let mut size = 150.0;
    let maxw = r.w as f32 * 0.8;
    while size > 60.0 && p.f.measure(Face::Display, p.px(size), &time, 0.0) > maxw {
        size -= 4.0;
    }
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
    let s = now.second() as i32;
    for i in 0..60 {
        let tx = r.x + rw * i / 60;
        let tall = i % 15 == 0;
        let hh = if tall { p.pi(6.0) } else { p.pi(3.0) };
        let col = if i <= s { p.c.dim } else { p.c.line };
        p.cv.vline(tx, ry, ry + hh, col);
    }
    let date = now.format("%A  %d %B %Y").to_string().to_uppercase();
    p.mono(r.x as f32, base + p.px(44.0), 11.5, &date, p.c.dim);
    let age = art::moon_age(now.timestamp());
    let info = format!(
        "WK {:02}  ·  DAY {:03}  ·  UP {}  ·  {} {:.0}%",
        now.iso_week().week(),
        now.ordinal(),
        fmt_uptime(p.fr.snap.uptime_secs),
        art::moon_phase_name(age),
        art::moon_illumination(age) * 100.0
    );
    p.mono(r.x as f32, base + p.px(66.0), 9.5, &info, p.c.label);
}

/// Three small stats: label above, value on the baseline.
fn minis(p: &mut P, r: Rect, items: &[(&str, String, &str, u32)]) {
    let lab_y = r.y as f32 + p.px(50.0);
    let val_y = r.y as f32 + p.px(76.0);
    for (i, (l, v, unit, col)) in items.iter().enumerate() {
        let x = r.x as f32 + p.px(150.0 + i as f32 * 96.0);
        p.mono(x, lab_y, 8.5, l, p.c.label);
        let w = p.disp(x, val_y, 19.0, v, *col);
        if *v != DASH && !unit.is_empty() {
            p.mono(x + w + p.px(3.0), val_y, 8.5, unit, p.c.label);
        }
    }
}

fn cpu(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let src = if s.cpu_sensor_source.is_empty() { String::new() } else { format!(" · {}", s.cpu_sensor_source) };
    p.header(r, "01", "CPU", &format!("{}{}", short_cpu(&s.cpu_name), src));
    let x = r.x as f32 + p.px(16.0);
    let w = p.disp(x, r.y as f32 + p.px(78.0), 46.0, &opt(s.cpu_usage, 0), p.c.text);
    p.mono(x + w + p.px(4.0), r.y as f32 + p.px(78.0), 10.0, "%", p.c.label);
    let ghz = s.cpu_freq_mhz.map(|m| m / 1000.0);
    minis(
        p,
        r,
        &[
            ("TEMP", opt(s.cpu_temp, 0), "°C", temp_color(p.c, s.cpu_temp)),
            ("POWER", opt(s.cpu_power, 1), "W", p.c.text),
            ("CLOCK", opt(ghz, 2), "GHZ", p.c.text),
        ],
    );
    // per-thread load
    let n = s.cpu_cores.len() as i32;
    if n > 0 {
        let y0 = r.y + p.pi(96.0);
        let hh = r.bottom() - p.pi(14.0) - y0;
        let x0 = r.x + p.pi(16.0);
        let ww = r.w - p.pi(32.0);
        let gap = p.pi(2.0);
        let bw = ((ww - gap * (n - 1)) as f32 / n as f32).max(1.0);
        for (i, v) in s.cpu_cores.iter().enumerate() {
            let bx = (x0 as f32 + i as f32 * (bw + gap as f32)).round() as i32;
            p.cv.fill(Rect::new(bx, y0, bw.round() as i32, hh), p.c.line);
            let fh = (hh as f32 * v / 100.0).round() as i32;
            p.cv.fill(Rect::new(bx, y0 + hh - fh, bw.round() as i32, fh), if *v > 85.0 { p.c.text } else { p.c.dim });
        }
    }
}

fn gpu(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let Some(g) = &s.gpu else {
        p.header(r, "02", "GPU", "NOT DETECTED");
        p.mono(r.x as f32 + p.px(16.0), r.y as f32 + p.px(60.0), 10.0, "NO NVIDIA GPU / NVML", p.c.label);
        return;
    };
    p.header(r, "02", "GPU", &short_gpu(&g.name));
    let x = r.x as f32 + p.px(16.0);
    let col = if g.awake { p.c.text } else { p.c.label };
    let w = p.disp(x, r.y as f32 + p.px(78.0), 46.0, &opt(g.usage, 0), col);
    p.mono(x + w + p.px(4.0), r.y as f32 + p.px(78.0), 10.0, if g.awake { "%" } else { "% · ASLEEP" }, p.c.label);
    minis(
        p,
        r,
        &[
            ("TEMP", opt(g.temp, 0), "°C", temp_color(p.c, g.temp)),
            ("POWER", opt(g.power, 1), "W", p.c.text),
            ("CORE", g.clock_core.map(|v| v.to_string()).unwrap_or(DASH.into()), "MHZ", p.c.text),
        ],
    );
    let frac = match (g.vram_used, g.vram_total) {
        (Some(u), Some(t)) if t > 0 => u as f32 / t as f32,
        _ => 0.0,
    };
    let y0 = r.y + p.pi(96.0);
    let cells = Rect::new(r.x + p.pi(16.0), y0, r.w - p.pi(32.0), p.pi(5.0));
    p.cells(cells, 32, frac, p.c.dim);
    let vr = match (g.vram_used, g.vram_total) {
        (Some(u), Some(t)) => format!("VRAM {} / {} GB", fmt_gb(u), fmt_gb(t)),
        _ => "VRAM —".into(),
    };
    let mut extra = vec![vr];
    if let Some(m) = g.clock_mem {
        extra.push(format!("MEM {m}"));
    }
    if let Some(ps) = g.pstate {
        extra.push(format!("P{ps}"));
    }
    if let Some(l) = g.power_limit {
        extra.push(format!("LIM {:.0}W", l));
    }
    p.mono(r.x as f32 + p.px(16.0), r.bottom() as f32 - p.px(12.0), 8.5, &extra.join("  ·  "), p.c.label);
}

fn system(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    p.header(r, "03", "SYSTEM", &format!("UP {}", fmt_uptime(s.uptime_secs)));
    let x = r.x as f32 + p.px(16.0);
    let vx = x + p.px(54.0);
    let col2 = x + p.px(210.0);
    let rows = [r.y as f32 + p.px(50.0), r.y as f32 + p.px(72.0), r.y as f32 + p.px(94.0)];
    let pct = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
    p.mono(x, rows[0], 9.0, "MEM", p.c.label);
    p.mono(vx, rows[0], 11.5, &format!("{} / {} GB", fmt_gb(s.mem_used), fmt_gb(s.mem_total)), p.c.text);
    let bx = col2 as i32;
    let bw = (r.right() as f32 - p.px(56.0)) as i32 - bx;
    p.bar(bx, (rows[0] - p.px(5.0)) as i32, bw, p.pi(3.0), pct, p.c.dim);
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
}

fn activity(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let h = p.fr.hist;
    p.header(r, "04", "LOAD · 3 MIN", "CPU ━  GPU ┄");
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
    p.header(r, "05", "PEAKS", &format!("SINCE {:02}:{:02}", pk.since.0, pk.since.1));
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

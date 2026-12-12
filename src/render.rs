//! Drawing. The background (dot grid, construction lines, registration marks)
//! is drawn once per layout; each tick only the panels are redrawn and only
//! their rectangles are sent to the screen.

use crate::canvas::{Canvas, Rect};
use crate::config::{parse_color, Config, Theme};
use crate::font::{Face, Fonts};
use crate::layout::{MonitorLayout, PanelKind};
use crate::sensors::{fmt_gb, fmt_rate, History, PeakKind, Peaks, Series, Snapshot};
use chrono::{DateTime, Datelike, Local, Timelike};

pub struct Colors {
    pub bg: u32,
    pub grid: u32,
    pub lines: u32,
    pub panel: u32,
    pub border: u32,
    pub tick: u32,
    pub label: u32,
    pub text: u32,
    pub dim: u32,
    pub accent: u32,
    pub warm: u32,
    pub hot: u32,
}

impl Colors {
    pub fn from(t: &Theme) -> Colors {
        let d = Theme::default();
        let p = |a: &str, b: &str| parse_color(a, parse_color(b, 0x808080));
        Colors {
            bg: p(&t.background, &d.background),
            grid: p(&t.grid, &d.grid),
            lines: p(&t.lines, &d.lines),
            panel: p(&t.panel, &d.panel),
            border: p(&t.border, &d.border),
            tick: p(&t.tick, &d.tick),
            label: p(&t.label, &d.label),
            text: p(&t.text, &d.text),
            dim: p(&t.dim, &d.dim),
            accent: p(&t.accent, &d.accent),
            warm: p(&t.warm, &d.warm),
            hot: p(&t.hot, &d.hot),
        }
    }

    fn temp(&self, t: Option<f32>) -> u32 {
        match t {
            Some(v) if v >= 90.0 => self.hot,
            Some(v) if v >= 78.0 => self.warm,
            _ => self.text,
        }
    }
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
    for junk in [
        "(R)",
        "(TM)",
        "(tm)",
        "Processor",
        "CPU",
        "AMD ",
        "Intel ",
        "Core ",
    ] {
        s = s.replace(junk, "");
    }
    if let Some(i) = s.find(" w/") {
        s.truncate(i);
    }
    if let Some(i) = s.find('@') {
        s.truncate(i);
    }
    if let Some(i) = s.find("-Core") {
        // "8-Core" suffixes
        if let Some(sp) = s[..i].rfind(' ') {
            s.truncate(sp);
        }
    }
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
}

fn short_gpu(n: &str) -> String {
    n.replace("NVIDIA ", "")
        .replace("GeForce ", "")
        .replace(" GPU", "")
        .to_uppercase()
}

fn fmt_uptime(s: u64) -> String {
    let d = s / 86400;
    let h = (s % 86400) / 3600;
    let m = (s % 3600) / 60;
    if d > 0 {
        format!("{d}D {h:02}H {m:02}M")
    } else {
        format!("{h:02}H {m:02}M")
    }
}

/// Font sizes, all multiplied by the layout scale.
struct Sz {
    s: f32,
}

impl Sz {
    fn label(&self) -> f32 {
        10.5 * self.s
    }
    fn small(&self) -> f32 {
        12.0 * self.s
    }
    fn value(&self) -> f32 {
        25.0 * self.s
    }
    fn big(&self) -> f32 {
        62.0 * self.s
    }
    fn unit(&self) -> f32 {
        12.0 * self.s
    }
    fn track(&self) -> f32 {
        1.6 * self.s
    }
    fn px(&self, v: f32) -> f32 {
        v * self.s
    }
    fn pi(&self, v: f32) -> i32 {
        (v * self.s).round().max(1.0) as i32
    }
}

struct P<'a, 'b> {
    cv: &'a mut Canvas,
    f: &'a mut Fonts,
    c: &'a Colors,
    z: Sz,
    fr: &'a Frame<'b>,
}

impl<'a, 'b> P<'a, 'b> {
    fn label(&mut self, x: f32, base: f32, t: &str, color: u32) -> f32 {
        let (px, tr) = (self.z.label(), self.z.track());
        self.f.draw(self.cv, Face::Mono, px, x, base, t, color, tr)
    }

    fn label_right(&mut self, right: f32, base: f32, t: &str, color: u32) -> f32 {
        let (px, tr) = (self.z.label(), self.z.track());
        self.f
            .draw_right(self.cv, Face::Mono, px, right, base, t, color, tr)
    }

    fn label_cap(&self) -> f32 {
        self.f.cap_height(Face::Mono, self.z.label())
    }

    /// Big number with a small unit after it. Returns total width.
    fn big(&mut self, x: f32, base: f32, value: &str, unit: &str, color: u32) -> f32 {
        let w = self.f.draw(
            self.cv,
            Face::Display,
            self.z.big(),
            x,
            base,
            value,
            color,
            0.0,
        );
        let uw = if unit.is_empty() {
            0.0
        } else {
            self.f.draw(
                self.cv,
                Face::Mono,
                self.z.unit(),
                x + w + self.z.px(5.0),
                base,
                unit,
                self.c.dim,
                self.z.track(),
            )
        };
        w + uw + self.z.px(5.0)
    }

    /// A small stat: label on top, value + unit on the baseline.
    fn stat(
        &mut self,
        x: f32,
        label_base: f32,
        base: f32,
        label: &str,
        value: &str,
        unit: &str,
        color: u32,
    ) {
        self.label(x, label_base, label, self.c.label);
        let w = self.f.draw(
            self.cv,
            Face::Display,
            self.z.value(),
            x,
            base,
            value,
            color,
            0.0,
        );
        if !unit.is_empty() && value != DASH {
            self.f.draw(
                self.cv,
                Face::Mono,
                self.z.label(),
                x + w + self.z.px(3.0),
                base,
                unit,
                self.c.dim,
                self.z.track(),
            );
        }
    }

    /// Panel frame and header. Returns the content rect.
    fn frame(&mut self, r: Rect, idx: usize, title: &str, sub: &str) -> Rect {
        let c = self.c;
        self.cv.fill(r, c.panel);
        self.cv.outline(r, c.border);
        self.cv.corners(r, self.z.pi(9.0), c.tick);
        let pad = self.z.px(18.0);
        let hh = self.z.px(38.0);
        let base = r.y as f32 + hh / 2.0 + self.label_cap() / 2.0;
        let x = r.x as f32 + pad;
        let w = self.label(x, base, &format!("{idx:02}"), c.tick);
        let lx = x + w + self.z.px(9.0);
        let ly = (base - self.label_cap() / 2.0).round() as i32;
        self.cv
            .hline(lx as i32, (lx + self.z.px(14.0)) as i32, ly, c.label);
        self.label(lx + self.z.px(23.0), base, title, c.dim);
        if !sub.is_empty() {
            let max_w = r.w as f32 * 0.5;
            let mut s = sub.to_string();
            while s.len() > 3
                && self
                    .f
                    .measure(Face::Mono, self.z.label(), &s, self.z.track())
                    > max_w
            {
                s.pop();
            }
            self.label_right(r.right() as f32 - pad, base, &s, c.label);
        }
        let sy = r.y + hh as i32;
        self.cv.hline(r.x + 1, r.right() - 2, sy, c.border);
        // tiny ticks on the separator
        let step = self.z.pi(6.0);
        let mut tx = r.right() - pad as i32;
        for _ in 0..4 {
            self.cv.vline(tx, sy - self.z.pi(3.0), sy, c.tick);
            tx -= step;
        }
        Rect::new(
            r.x + pad as i32,
            sy + pad as i32,
            r.w - 2 * pad as i32,
            r.h - hh as i32 - 2 * pad as i32,
        )
    }

    /// Thin horizontal meter.
    fn meter(&mut self, x: i32, y: i32, w: i32, h: i32, frac: f32, color: u32) {
        self.cv.fill(Rect::new(x, y, w, h), self.c.grid);
        let fw = (w as f32 * frac.clamp(0.0, 1.0)).round() as i32;
        self.cv.fill(Rect::new(x, y, fw, h), color);
    }

    /// Segmented meter, like a row of cells.
    fn segments(&mut self, r: Rect, n: i32, frac: f32, color: u32) {
        let gap = self.z.pi(2.0).max(1);
        let sw = ((r.w - gap * (n - 1)) as f32 / n as f32).max(1.0);
        let lit = (frac.clamp(0.0, 1.0) * n as f32).round() as i32;
        for i in 0..n {
            let x = r.x as f32 + i as f32 * (sw + gap as f32);
            let cell = Rect::new(x.round() as i32, r.y, sw.round() as i32, r.h);
            self.cv
                .fill(cell, if i < lit { color } else { self.c.grid });
        }
    }

    /// Area graph of a series, newest on the right.
    fn graph(&mut self, r: Rect, s: &Series, max: f32, color: u32, title: &str, right_note: &str) {
        if r.h < 8 || r.w < 8 {
            return;
        }
        let c = self.c;
        let lab_h = self.label_cap() + self.z.px(10.0);
        let base = r.y as f32 + self.label_cap();
        self.label(r.x as f32, base, title, c.label);
        if !right_note.is_empty() {
            self.label_right(r.right() as f32, base, right_note, c.label);
        }
        let g = Rect::new(r.x, r.y + lab_h as i32, r.w, r.h - lab_h as i32);
        if g.h < 4 {
            return;
        }
        for q in 1..4 {
            let y = g.y + g.h * q / 4;
            self.cv.hdash(
                g.x,
                g.right() - 1,
                y,
                self.z.pi(2.0),
                self.z.pi(4.0),
                c.grid,
            );
        }
        for q in 1..6 {
            let x = g.x + g.w * q / 6;
            self.cv.vdash(
                x,
                g.y,
                g.bottom() - 1,
                self.z.pi(2.0),
                self.z.pi(4.0),
                c.grid,
            );
        }
        self.cv.hline(g.x, g.right() - 1, g.bottom() - 1, c.border);
        let cap = s.cap();
        let vals: Vec<f32> = s.iter().collect();
        if vals.is_empty() {
            return;
        }
        let max = max.max(1e-3);
        let off = cap - vals.len();
        let xs = |i: usize| g.x as f32 + (i + off) as f32 / (cap - 1) as f32 * (g.w - 1) as f32;
        let ys = |v: f32| g.bottom() as f32 - 1.0 - (v / max).clamp(0.0, 1.0) * (g.h - 2) as f32;
        // area
        let x0 = xs(0).ceil() as i32;
        for px in x0..g.right() {
            let t = (px - g.x) as f32 / (g.w - 1) as f32 * (cap - 1) as f32 - off as f32;
            let i = (t.floor() as isize).clamp(0, vals.len() as isize - 1) as usize;
            let j = (i + 1).min(vals.len() - 1);
            let fr = (t - i as f32).clamp(0.0, 1.0);
            let v = vals[i] + (vals[j] - vals[i]) * fr;
            let y = ys(v).round() as i32;
            self.cv
                .fill_alpha(Rect::new(px, y, 1, g.bottom() - 1 - y), color, 30);
        }
        // stroke
        for i in 1..vals.len() {
            self.cv
                .line_aa(xs(i - 1), ys(vals[i - 1]), xs(i), ys(vals[i]), color);
        }
        let lx = xs(vals.len() - 1).round() as i32;
        let ly = ys(*vals.last().unwrap()).round() as i32;
        let d = self.z.pi(2.0);
        self.cv
            .fill(Rect::new(lx - d, ly - d, 2 * d + 1, 2 * d + 1), c.text);
    }
}

impl Screen {
    pub fn new(layout: MonitorLayout) -> Screen {
        Screen {
            canvas: Canvas::new(layout.w, layout.h),
            layout,
        }
    }

    pub fn draw_static(&mut self, f: &mut Fonts, c: &Colors) {
        let l = &self.layout;
        let cv = &mut self.canvas;
        let ss = l.screen_scale;
        cv.fill(cv.bounds(), c.bg);

        // dot grid
        let step = ((32.0 * ss).round() as i32).max(12);
        let mut y = step / 2;
        while y < l.h {
            let mut x = step / 2;
            while x < l.w {
                cv.fill(Rect::new(x, y, 1, 1), c.grid);
                x += step;
            }
            y += step;
        }

        // construction lines extended from panel edges
        let mut hs: Vec<i32> = Vec::new();
        let mut vs: Vec<i32> = Vec::new();
        for (_, r) in &l.panels {
            hs.extend([r.y, r.bottom() - 1]);
            vs.extend([r.x, r.right() - 1]);
        }
        hs.sort();
        hs.dedup();
        vs.sort();
        vs.dedup();
        for y in &hs {
            cv.hline(0, l.w - 1, *y, c.lines);
        }
        for x in &vs {
            cv.vline(*x, 0, l.h - 1, c.lines);
        }

        // seeded decoration: a few crosshairs with coordinates in empty space
        let mut seed =
            (l.w as u64) << 32 ^ (l.h as u64) << 8 ^ l.index as u64 ^ 0x9E37_79B9_7F4A_7C15;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let z = Sz { s: ss };
        let pad = (24.0 * ss) as i32;
        let mut placed: Vec<(i32, i32)> = Vec::new();
        let foot_zone = l.work.bottom() - (l.w.min(l.h) as f32 * 0.06) as i32;
        let min_d = (l.w.max(l.h) / 6).max(pad * 8);
        for _ in 0..400 {
            if placed.len() >= 5 {
                break;
            }
            let x = (rnd() % (l.w as u64 / step as u64).max(1)) as i32 * step + step / 2;
            let y = (rnd() % (l.h as u64 / step as u64).max(1)) as i32 * step + step / 2;
            let probe = Rect::new(x - pad * 4, y - pad, pad * 9, pad * 2);
            if l.panels
                .iter()
                .any(|(_, r)| !r.intersect(&probe).is_empty())
                || !l.work.intersect(&probe).eq(&probe)
                || y > foot_zone
                || placed
                    .iter()
                    .any(|(px, py)| (px - x).abs() + (py - y).abs() < min_d)
            {
                continue;
            }
            cv.cross(x, y, z.pi(6.0), c.tick);
            let t = format!("X{:04} Y{:04}", x, y);
            f.draw(
                cv,
                Face::Mono,
                z.px(9.0),
                x as f32 + z.px(10.0),
                y as f32 - z.px(6.0),
                &t,
                c.label,
                z.px(1.2),
            );
            placed.push((x, y));
        }

        // registration brackets around the work area, plus a footer
        let m = (l.w.min(l.h) as f32 * 0.018) as i32;
        let frame = l.work.inset(m);
        cv.corners(frame, z.pi(18.0), c.border);
        let orient = if l.portrait { "PORTRAIT" } else { "LANDSCAPE" };
        let foot = format!(
            "IDLEFRAME  //  DISPLAY {}/{}  //  {}×{}  //  {}",
            l.index + 1,
            l.count,
            l.w,
            l.h,
            orient
        );
        let fy = frame.bottom() as f32 - z.px(8.0);
        f.draw(
            cv,
            Face::Mono,
            z.px(9.5),
            frame.x as f32 + z.px(26.0),
            fy,
            &foot,
            c.label,
            z.px(1.6),
        );
    }

    /// Redraw every panel; returns the rectangles that changed.
    pub fn draw_dynamic(&mut self, f: &mut Fonts, c: &Colors, fr: &Frame) -> Vec<Rect> {
        let mut dirty = Vec::with_capacity(self.layout.panels.len());
        let scale = self.layout.scale;
        for (kind, r) in self.layout.panels.clone() {
            self.canvas.set_clip(r);
            let mut p = P {
                cv: &mut self.canvas,
                f,
                c,
                z: Sz { s: scale },
                fr,
            };
            match kind {
                PanelKind::Clock => clock(&mut p, r),
                PanelKind::Cpu => cpu(&mut p, r),
                PanelKind::Gpu => gpu(&mut p, r),
                PanelKind::Memory => memory(&mut p, r),
                PanelKind::Power => power(&mut p, r),
                PanelKind::Peaks => peaks(&mut p, r),
                PanelKind::Network => network(&mut p, r),
            }
            self.canvas.reset_clip();
            dirty.push(r);
        }
        dirty
    }
}

// ------------------------------------------------------------------ panels

/// Common top row: label line and the baseline for big numbers.
fn top_row(p: &P, cr: Rect) -> (f32, f32, f32) {
    let lab = cr.y as f32 + p.label_cap();
    let big = lab + p.z.px(10.0) + p.f.cap_height(Face::Display, p.z.big());
    let bottom = big + p.z.px(16.0);
    (lab, big, bottom)
}

/// Three stat columns on the right part of a panel.
fn stat_cols(p: &mut P, cr: Rect, lab: f32, base: f32, items: [(&str, String, &str, u32); 3]) {
    let x0 = cr.x as f32 + cr.w as f32 * 0.46;
    let cw = (cr.right() as f32 - x0) / 3.0;
    for (i, (l, v, u, col)) in items.into_iter().enumerate() {
        let x = x0 + cw * i as f32;
        if i > 0 {
            p.cv.vline(
                (x - p.z.px(10.0)) as i32,
                (lab - p.label_cap()) as i32,
                base as i32,
                p.c.border,
            );
        }
        p.stat(x, lab, base, l, &v, u, col);
    }
}

fn clock(p: &mut P, r: Rect) {
    let now = p.fr.now;
    let cfg = p.fr.cfg;
    let wd = now.format("%A").to_string().to_uppercase();
    let cr = p.frame(r, 0, "TIME", &wd);
    let c = p.c;

    let (hh, ampm) = if cfg.clock_24h {
        (now.hour(), "")
    } else {
        let h = now.hour() % 12;
        (
            if h == 0 { 12 } else { h },
            if now.hour() < 12 { "AM" } else { "PM" },
        )
    };
    let time = if cfg.clock_24h {
        format!("{:02}:{:02}", hh, now.minute())
    } else {
        format!("{}:{:02}", hh, now.minute())
    };
    let secs = format!(":{:02}", now.second());

    // bottom: seconds ruler, then two info lines above it
    let ruler_h = p.z.pi(10.0);
    let ruler_y = cr.bottom() - ruler_h;
    let line2 = ruler_y as f32 - p.z.px(16.0);
    let line1 = line2 - p.z.px(22.0);

    // size the time to fill the space above the info lines
    let top_space = line1 - p.f.cap_height(Face::Mono, p.z.small()) - p.z.px(20.0) - cr.y as f32;
    let cap100 = p.f.cap_height(Face::Display, 100.0);
    let mut px = top_space * 0.92 / cap100 * 100.0;
    let sec_px = |px: f32| px * 0.30;
    let total_w = |p: &P, px: f32| {
        p.f.measure(Face::Display, px, &time, 0.0)
            + if cfg.show_seconds {
                p.f.measure(Face::Display, sec_px(px), &secs, 0.0) + px * 0.04
            } else {
                0.0
            }
            + if ampm.is_empty() {
                0.0
            } else {
                p.f.measure(Face::Mono, sec_px(px) * 0.6, ampm, 0.0) + px * 0.05
            }
    };
    let tw = total_w(p, px);
    if tw > cr.w as f32 * 0.98 {
        px *= cr.w as f32 * 0.98 / tw;
    }
    let cap = p.f.cap_height(Face::Display, px);
    let base = cr.y as f32 + (top_space - cap) / 2.0 + cap;
    let x = cr.x as f32 - px * 0.03;
    let w =
        p.f.draw(p.cv, Face::Display, px, x, base, &time, c.text, 0.0);
    let mut sx = x + w + px * 0.04;
    if cfg.show_seconds {
        sx += p.f.draw(
            p.cv,
            Face::Display,
            sec_px(px),
            sx,
            base,
            &secs,
            c.label,
            0.0,
        ) + px * 0.05;
    }
    if !ampm.is_empty() {
        p.f.draw(
            p.cv,
            Face::Mono,
            sec_px(px) * 0.6,
            sx,
            base,
            ampm,
            c.dim,
            p.z.track(),
        );
    }

    let date = now.format("%d %B %Y").to_string().to_uppercase();
    p.f.draw(
        p.cv,
        Face::Mono,
        p.z.small(),
        cr.x as f32,
        line1,
        &date,
        c.text,
        p.z.px(2.4),
    );
    let iso = now.iso_week();
    let info = format!(
        "WEEK {:02}  ·  DAY {:03}  ·  UP {}{}",
        iso.week(),
        now.ordinal(),
        fmt_uptime(p.fr.snap.uptime_secs),
        if p.fr.snap.host.is_empty() {
            String::new()
        } else {
            format!("  ·  {}", p.fr.snap.host.to_uppercase())
        }
    );
    p.label(cr.x as f32, line2, &info, c.label);

    // seconds ruler: 60 ticks, elapsed ones lit
    let n = 60;
    let step = cr.w as f32 / n as f32;
    let s = now.second() as i32;
    for i in 0..n {
        let x = (cr.x as f32 + i as f32 * step + step / 2.0) as i32;
        let tall = i % 5 == 0;
        let h = if tall { ruler_h } else { ruler_h / 2 };
        let col = if i <= s {
            c.text
        } else if tall {
            c.tick
        } else {
            c.border
        };
        p.cv.vline(x, cr.bottom() - h, cr.bottom() - 1, col);
    }
}

fn cpu(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let cr = p.frame(r, 1, "PROCESSOR", &short_cpu(&s.cpu_name));
    let c = p.c;
    let (lab, big, row_end) = top_row(p, cr);
    p.label(cr.x as f32, lab, "LOAD", c.label);
    p.big(cr.x as f32, big, &opt(s.cpu_usage, 0), "%", c.text);
    let ghz = s.cpu_freq_mhz.map(|m| m / 1000.0);
    stat_cols(
        p,
        cr,
        lab,
        big,
        [
            ("TEMP", opt(s.cpu_temp, 0), "°C", c.temp(s.cpu_temp)),
            ("POWER", opt(s.cpu_power, 1), "W", c.text),
            ("CLOCK", opt(ghz, 2), "GHZ", c.text),
        ],
    );

    // per-thread load strip
    let n = s.cpu_cores.len();
    let mut y = row_end;
    if n > 0 {
        let lab2 = y + p.label_cap();
        p.label(cr.x as f32, lab2, "THREADS", c.label);
        p.label_right(cr.right() as f32, lab2, &format!("{n}"), c.label);
        let sy = (lab2 + p.z.px(8.0)) as i32;
        let sh = p.z.pi(26.0);
        let gap = p.z.pi(3.0).max(1);
        let bw = ((cr.w - gap * (n as i32 - 1)) as f32 / n as f32).max(1.0);
        for (i, v) in s.cpu_cores.iter().enumerate() {
            let x = (cr.x as f32 + i as f32 * (bw + gap as f32)).round() as i32;
            let cell = Rect::new(x, sy, bw.round() as i32, sh);
            p.cv.fill(cell, c.grid);
            let fh = (sh as f32 * v / 100.0).round() as i32;
            p.cv.fill(
                Rect::new(x, sy + sh - fh, cell.w, fh),
                if *v > 90.0 { c.text } else { c.accent },
            );
        }
        y = (sy + sh) as f32 + p.z.px(18.0);
    }
    let note = if s.cpu_temp.is_none() && s.cpu_power.is_none() {
        "TEMP/POWER: START HWINFO OR LHM"
    } else {
        ""
    };
    let note = if cfg!(windows) { note } else { "" };
    p.graph(
        Rect::new(cr.x, y as i32, cr.w, cr.bottom() - y as i32),
        &p.fr.hist.cpu,
        100.0,
        c.accent,
        "LOAD · 3 MIN",
        note,
    );
}

fn gpu(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let c = p.c;
    let Some(g) = &s.gpu else {
        let cr = p.frame(r, 2, "GRAPHICS", "");
        let lab = cr.y as f32 + p.label_cap();
        p.label(cr.x as f32, lab, "NO NVIDIA GPU / NVML NOT FOUND", c.label);
        return;
    };
    let cr = p.frame(r, 2, "GRAPHICS", &short_gpu(&g.name));
    let (lab, big, row_end) = top_row(p, cr);
    p.label(
        cr.x as f32,
        lab,
        if g.awake { "LOAD" } else { "ASLEEP" },
        c.label,
    );
    p.big(
        cr.x as f32,
        big,
        &opt(g.usage, 0),
        "%",
        if g.awake { c.text } else { c.dim },
    );
    let power = match (g.power, g.power_limit) {
        (Some(w), _) => format!("{:.1}", w),
        _ => DASH.into(),
    };
    stat_cols(
        p,
        cr,
        lab,
        big,
        [
            ("TEMP", opt(g.temp, 0), "°C", c.temp(g.temp)),
            ("POWER", power, "W", c.text),
            (
                "CORE",
                g.clock_core.map(|v| v.to_string()).unwrap_or(DASH.into()),
                "MHZ",
                c.text,
            ),
        ],
    );

    // VRAM
    let mut y = row_end;
    let lab2 = y + p.label_cap();
    p.label(cr.x as f32, lab2, "VRAM", c.label);
    let vr = match (g.vram_used, g.vram_total) {
        (Some(u), Some(t)) => format!("{} / {} GB", fmt_gb(u), fmt_gb(t)),
        _ => DASH.into(),
    };
    p.label_right(cr.right() as f32, lab2, &vr, c.dim);
    let frac = match (g.vram_used, g.vram_total) {
        (Some(u), Some(t)) if t > 0 => u as f32 / t as f32,
        _ => 0.0,
    };
    let by = (lab2 + p.z.px(8.0)) as i32;
    p.segments(Rect::new(cr.x, by, cr.w, p.z.pi(8.0)), 40, frac, c.accent);
    y = (by + p.z.pi(8.0)) as f32 + p.z.px(14.0);
    let mut extra = Vec::new();
    if let Some(m) = g.clock_mem {
        extra.push(format!("MEM {m} MHZ"));
    }
    if let Some(f) = g.fan {
        extra.push(format!("FAN {f}%"));
    }
    if let Some(l) = g.power_limit {
        extra.push(format!("LIMIT {:.0} W", l));
    }
    if let Some(ps) = g.pstate {
        extra.push(format!("P{ps}"));
    }
    if !g.awake {
        extra = vec!["DGPU SLEEPING · NOT POLLED".into()];
    }
    let lab3 = y + p.label_cap();
    p.label(cr.x as f32, lab3, &extra.join("  ·  "), c.label);
    y = lab3 + p.z.px(18.0);
    p.graph(
        Rect::new(cr.x, y as i32, cr.w, cr.bottom() - y as i32),
        &p.fr.hist.gpu,
        100.0,
        c.accent,
        "LOAD · 3 MIN",
        "",
    );
}

fn memory(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let cr = p.frame(r, 3, "MEMORY", "");
    let c = p.c;
    let (lab, big, row_end) = top_row(p, cr);
    p.label(cr.x as f32, lab, "IN USE", c.label);
    p.big(cr.x as f32, big, &fmt_gb(s.mem_used), "GB", c.text);
    let pct = if s.mem_total > 0 {
        s.mem_used as f32 / s.mem_total as f32 * 100.0
    } else {
        0.0
    };
    let sw = if s.swap_total > 0 {
        format!("{}/{}", fmt_gb(s.swap_used), fmt_gb(s.swap_total))
    } else {
        DASH.into()
    };
    stat_cols(
        p,
        cr,
        lab,
        big,
        [
            ("TOTAL", fmt_gb(s.mem_total), "GB", c.text),
            (
                "LOAD",
                format!("{:.0}", pct),
                "%",
                if pct > 90.0 { c.warm } else { c.text },
            ),
            (s.swap_label, sw, "GB", c.text),
        ],
    );
    let h = p.z.pi(12.0);
    let y = (row_end as i32).max(cr.bottom() - h);
    p.segments(
        Rect::new(cr.x, y, cr.w, h.min(cr.bottom() - y).max(2)),
        48,
        pct / 100.0,
        c.accent,
    );
    // when the panel is tall enough, show usage over time between the two
    let gy = row_end as i32 + p.z.pi(4.0);
    let gh = y - p.z.pi(18.0) - gy;
    if gh as f32 > p.z.px(60.0) {
        p.graph(
            Rect::new(cr.x, gy, cr.w, gh),
            &p.fr.hist.mem,
            100.0,
            c.accent,
            "USAGE · 3 MIN",
            "",
        );
    }
}

fn power(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let cr = p.frame(r, 4, "POWER", "CPU + GPU PACKAGE");
    let c = p.c;
    let (lab, big, row_end) = top_row(p, cr);
    p.label(cr.x as f32, lab, "DRAW", c.label);
    let total = s.total_power();
    p.big(cr.x as f32, big, &opt(total, 0), "W", c.text);
    let g = s.gpu.as_ref();
    stat_cols(
        p,
        cr,
        lab,
        big,
        [
            ("CPU", opt(s.cpu_power, 1), "W", c.text),
            ("GPU", opt(g.and_then(|g| g.power), 1), "W", c.text),
            (
                "PEAK",
                opt(
                    Some(p.fr.peaks.get(PeakKind::TotalPower).value).filter(|v| *v > 0.0),
                    0,
                ),
                "W",
                c.dim,
            ),
        ],
    );
    // split bar CPU | GPU
    let cpu_w = s.cpu_power.unwrap_or(0.0);
    let gpu_w = g.and_then(|g| g.power).unwrap_or(0.0);
    let sum = (cpu_w + gpu_w).max(0.001);
    let by = row_end as i32;
    let bh = p.z.pi(4.0);
    p.cv.fill(Rect::new(cr.x, by, cr.w, bh), c.grid);
    let cw = (cr.w as f32 * cpu_w / sum).round() as i32;
    if cpu_w + gpu_w > 0.0 {
        p.cv.fill(Rect::new(cr.x, by, cw, bh), c.accent);
        p.cv.fill(
            Rect::new(cr.x + cw + p.z.pi(2.0), by, cr.w - cw - p.z.pi(2.0), bh),
            c.dim,
        );
    }
    let y = by + bh + p.z.pi(16.0);
    let max = (p.fr.hist.power.max() * 1.15).max(30.0);
    p.graph(
        Rect::new(cr.x, y, cr.w, cr.bottom() - y),
        &p.fr.hist.power,
        max,
        c.accent,
        "TOTAL · 3 MIN",
        &format!("{:.0} W", max),
    );
}

fn peaks(p: &mut P, r: Rect) {
    let pk = p.fr.peaks;
    let since = format!("SINCE {:02}:{:02}", pk.since.0, pk.since.1);
    let cr = p.frame(r, 5, "PEAK PERFORMANCE", &since);
    let c = p.c;
    let s = p.fr.snap;
    let rows: [(PeakKind, &str, &str); 9] = [
        (PeakKind::CpuLoad, "CPU LOAD", "%"),
        (PeakKind::CpuTemp, "CPU TEMP", "°C"),
        (PeakKind::CpuPower, "CPU POWER", "W"),
        (PeakKind::GpuLoad, "GPU LOAD", "%"),
        (PeakKind::GpuTemp, "GPU TEMP", "°C"),
        (PeakKind::GpuPower, "GPU POWER", "W"),
        (PeakKind::TotalPower, "TOTAL POWER", "W"),
        (PeakKind::MemUsed, "MEMORY", "%"),
        (PeakKind::NetDown, "NET DOWN", ""),
    ];
    let rh = cr.h as f32 / rows.len() as f32;
    let lc = p.label_cap();
    let col_now = cr.x as f32 + cr.w as f32 * 0.36;
    let bar_x = cr.x as f32 + cr.w as f32 * 0.50;
    let bar_w = cr.w as f32 * 0.22;
    let col_peak = cr.right() as f32;
    for (i, (k, name, unit)) in rows.iter().enumerate() {
        let y = cr.y as f32 + rh * i as f32 + rh / 2.0 + lc / 2.0;
        let cur = Peaks::current(s, *k);
        let peak = pk.get(*k);
        let fmt = |v: f32| -> String {
            match k {
                PeakKind::NetDown => {
                    let (a, b) = fmt_rate(v as f64);
                    format!("{a} {b}")
                }
                PeakKind::CpuPower | PeakKind::GpuPower => format!("{:.1} {unit}", v),
                _ => format!("{:.0} {unit}", v),
            }
        };
        p.label(cr.x as f32, y, name, c.label);
        p.label(col_now, y, &cur.map(fmt).unwrap_or(DASH.into()), c.dim);
        let have = peak.at.is_some();
        let ptxt = if have { fmt(peak.value) } else { DASH.into() };
        let at = peak
            .at
            .map(|(h, m)| format!(" {:02}:{:02}", h, m))
            .unwrap_or_default();
        let aw = p.label_right(col_peak, y, &at, c.label);
        let col = match k {
            PeakKind::CpuTemp | PeakKind::GpuTemp => c.temp(Some(peak.value)),
            _ => c.text,
        };
        let (px, tr) = (p.z.label() * 1.08, p.z.track());
        p.f.draw_right(
            p.cv,
            Face::Mono,
            px,
            col_peak - aw - p.z.px(4.0),
            y,
            &ptxt,
            col,
            tr,
        );
        // bar: current relative to peak, with the peak marked
        let scale = match k {
            PeakKind::CpuLoad | PeakKind::GpuLoad | PeakKind::MemUsed => 100.0,
            PeakKind::CpuTemp | PeakKind::GpuTemp => 105.0,
            _ => peak.value.max(1.0),
        };
        let by = (y - lc / 2.0) as i32;
        let frac = cur.unwrap_or(0.0) / scale;
        p.meter(bar_x as i32, by, bar_w as i32, p.z.pi(2.0), frac, c.accent);
        let pxk = bar_x + bar_w * (peak.value / scale).clamp(0.0, 1.0);
        if have {
            p.cv.vline(pxk as i32, by - p.z.pi(3.0), by + p.z.pi(4.0), c.text);
        }
        if i + 1 < rows.len() {
            let ly = (cr.y as f32 + rh * (i + 1) as f32) as i32;
            p.cv.hdash(cr.x, cr.right() - 1, ly, 1, p.z.pi(3.0), c.grid);
        }
    }
}

fn network(p: &mut P, r: Rect) {
    let s = p.fr.snap;
    let cr = p.frame(r, 6, "NETWORK · DISK", "");
    let c = p.c;
    let (lab, big, row_end) = top_row(p, cr);
    p.label(cr.x as f32, lab, "DOWN", c.label);
    let (dv, du) = s.net_rx.map(fmt_rate).unwrap_or((DASH.into(), ""));
    p.big(cr.x as f32, big, &dv, du, c.text);
    let rate = |v: Option<f64>| v.map(fmt_rate).unwrap_or((DASH.into(), ""));
    let (uv, uu) = rate(s.net_tx);
    let (rv, ru) = rate(s.disk_read);
    let (wv, wu) = rate(s.disk_write);
    stat_cols(
        p,
        cr,
        lab,
        big,
        [
            ("UP", uv, uu, c.text),
            ("DISK R", rv, ru, c.text),
            ("DISK W", wv, wu, c.text),
        ],
    );

    // mirrored graph: download up, upload down
    let y = row_end as i32;
    let g = Rect::new(cr.x, y, cr.w, cr.bottom() - y);
    if g.h < 20 {
        return;
    }
    let base = g.y as f32 + p.label_cap();
    let hist = p.fr.hist;
    let max = hist.rx.max().max(hist.tx.max()).max(64.0 * 1024.0);
    let (mv, mu) = fmt_rate(max as f64);
    p.label(g.x as f32, base, "DOWN ▲ / UP ▼ · 3 MIN", c.label);
    p.label_right(g.right() as f32, base, &format!("{mv} {mu}"), c.label);
    let top = (base + p.z.px(10.0)) as i32;
    let mid = (top + g.bottom()) / 2;
    let half = ((g.bottom() - top) / 2 - 1).max(1) as f32;
    p.cv.hline(g.x, g.right() - 1, mid, c.border);
    for q in [top, g.bottom() - 1] {
        p.cv.hdash(g.x, g.right() - 1, q, p.z.pi(2.0), p.z.pi(4.0), c.grid);
    }
    let cap = hist.rx.cap();
    let draw = |p: &mut P, s: &Series, up: bool, col: u32| {
        let vals: Vec<f32> = s.iter().collect();
        let off = cap - vals.len();
        for (i, v) in vals.iter().enumerate() {
            let x0 = g.x as f32 + (i + off) as f32 / cap as f32 * g.w as f32;
            let x1 = g.x as f32 + (i + off + 1) as f32 / cap as f32 * g.w as f32;
            let h = (v / max * half).round() as i32;
            if h <= 0 {
                continue;
            }
            let w = ((x1 - x0).round() as i32 - 1).max(1);
            let rr = if up {
                Rect::new(x0 as i32, mid - h, w, h)
            } else {
                Rect::new(x0 as i32, mid + 1, w, h)
            };
            p.cv.fill(rr, col);
        }
    };
    draw(p, &hist.rx, true, c.accent);
    draw(p, &hist.tx, false, c.dim);
}

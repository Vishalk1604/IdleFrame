//! The settings window, drawn with the same software canvas as the wallpaper.
//! This module only draws and says what each region does; the platform code
//! owns the window and applies the actions.

use crate::canvas::{mix, Canvas, Rect};
use crate::config::Config;
use crate::font::{Face, Fonts};
use crate::layout::Widget as W;
use crate::theme::{self, ACCENTS, THEMES};
use toml::Value;

/// Window size in logical (96 dpi) pixels.
pub const WIDTH: i32 = 760;
pub const HEIGHT: i32 = 724;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Set(&'static str, Value),
    Autostart(bool),
    OpenCards,
    OpenRenders,
    OpenConfig,
    Updates,
    Quit,
    /// Switch between the Wallpaper (0) and Display (1) tabs.
    Tab(u8),
    /// Something the window handles itself (display modes being edited).
    Ui(crate::ui_display::Ui),
    /// Switch the screens to this layout, then ask whether to keep it.
    ApplyDisplay(crate::display::Profile),
    KeepDisplay,
    RevertDisplay,
}

pub(crate) const BG: u32 = 0x0c0c0c;
pub(crate) const CARD: u32 = 0x151515;
pub(crate) const TEXT: u32 = 0xe2e2e2;
pub(crate) const DIM: u32 = 0x8f8f8f;
pub(crate) const FAINT: u32 = 0x5c5c5c;
pub(crate) const TRACK: u32 = 0x262626;
const TOGGLES: usize = 6;

pub struct State {
    thumbs: Vec<Canvas>,
    icon: Option<image::RgbaImage>,
    knobs: [f32; TOGGLES],
    targets: [f32; TOGGLES],
    first: bool,
    /// 0 wallpaper, 1 display.
    pub tab: u8,
    pub(crate) disp: crate::ui_display::DisplayTab,
}

/// A small render of a theme's scene, brightened so it reads at this size.
fn thumbnail(name: &str, w: i32, h: i32) -> Canvas {
    let t = theme::get(name);
    let (bw, bh) = (w * 3, h * 3);
    let mut big = Canvas::new(bw, bh);
    // lay out the usual widgets so the art makes room for them as it would
    let mon = crate::layout::Monitor { id: String::new(), x: 0, y: 0, w: bw, h: bh, work: big.bounds(), primary: true };
    let ws = [W::Clock, W::Cpu, W::Gpu, W::System, W::Activity, W::Peaks];
    let l = crate::layout::layout(&mon, &ws, &crate::config::LayoutCfg::default(), t.anchor, t.places, false, 0, 1);
    crate::rt::set_draft(true);
    theme::draw_scene(&t, &mut big, &l, 0.18);
    crate::rt::set_draft(false);
    let mut out = Canvas::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (mut r, mut g, mut b) = (0, 0, 0);
            for j in 0..3 {
                for i in 0..3 {
                    let p = big.px[((y * 3 + j) * bw + x * 3 + i) as usize];
                    r += p >> 16 & 255;
                    g += p >> 8 & 255;
                    b += p & 255;
                }
            }
            // lift the shadows so it reads small, without burning out chrome
            let up = |c: u32| ((c as f32 / 9.0 / 255.0).powf(0.72) * 255.0) as u32;
            out.px[(y * w + x) as usize] = up(r) << 16 | up(g) << 8 | up(b);
        }
    }
    // a hint of where the widgets sit
    for (wd, r) in &l.widgets {
        let r = Rect::new(r.x / 3, r.y / 3, (r.w / 3).max(2), (r.h / 3).max(2));
        if *wd == W::Clock {
            let cw = r.w * 2 / 3;
            let x = if t.skin == theme::Skin::Chrome { r.x + (r.w - cw) / 2 } else { r.x };
            out.fill_alpha(Rect::new(x, r.y + r.h / 5, cw, r.h * 2 / 5), 0xd8d8d8, 235);
        } else if t.skin == theme::Skin::Tile {
            out.grad_fill(r, 0x3a3a3a, 0x2a2a2a, 240);
        } else {
            out.fill_alpha(Rect::new(r.x, r.y, r.w * 3 / 4, 1), 0x9a9a9a, 255);
            out.fill_alpha(Rect::new(r.x, r.y + 3, r.w / 2, (r.h / 5).max(2)), 0x5a5a5a, 230);
            out.fill_alpha(Rect::new(r.x, r.y + 3 + r.h / 3, r.w * 2 / 3, (r.h / 6).max(1)), 0x3c3c3c, 230);
        }
    }
    out
}

impl State {
    pub fn new() -> State {
        let icon = image::load_from_memory(include_bytes!("../assets/icon.png")).ok().map(|i| i.to_rgba8());
        State { thumbs: vec![], icon, knobs: [0.0; TOGGLES], targets: [0.0; TOGGLES], first: true, tab: 0, disp: Default::default() }
    }

    /// Ease the toggle knobs; true while any is still moving.
    pub fn step(&mut self) -> bool {
        let mut moving = false;
        for i in 0..TOGGLES {
            let d = self.targets[i] - self.knobs[i];
            if d.abs() > 0.02 {
                self.knobs[i] += d * 0.38;
                moving = true;
            } else {
                self.knobs[i] = self.targets[i];
            }
        }
        moving
    }

    pub fn moving(&self) -> bool {
        (0..TOGGLES).any(|i| self.knobs[i] != self.targets[i])
    }

    /// Draw the whole window at `s` device pixels per logical pixel.
    pub fn draw(&mut self, cv: &mut Canvas, f: &mut Fonts, cfg: &Config, autostart: bool, mouse: Option<(i32, i32)>, pressed: bool, s: f32) -> Vec<(Rect, Action)> {
        let mut hits = Vec::new();
        let px = |v: f32| v * s;
        let rect = |x: f32, y: f32, w: f32, h: f32| Rect::new((x * s).round() as i32, (y * s).round() as i32, (w * s).round() as i32, (h * s).round() as i32);
        let hot = |r: Rect| mouse.is_some_and(|(x, y)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom());
        let accent = theme::accent_color(&cfg.accent);
        cv.fill(cv.bounds(), BG);

        // header
        if let Some(icon) = &self.icon {
            let n = px(44.0).round() as u32;
            let small = image::imageops::resize(icon, n, n, image::imageops::FilterType::Triangle);
            for (x, y, p) in small.enumerate_pixels() {
                let c = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
                cv.blend(px(24.0) as i32 + x as i32, px(18.0) as i32 + y as i32, c, p[3] as u32);
            }
        }
        f.draw(cv, Face::Display, px(26.0), px(80.0), px(42.0), "IdleFrame", TEXT, 0.0);
        let sub = format!("VERSION {}  ·  CHANGES APPLY RIGHT AWAY", env!("CARGO_PKG_VERSION"));
        f.draw(cv, Face::Mono, px(9.0), px(80.0), px(60.0), &sub, FAINT, px(1.2));
        cv.fill(rect(24.0, 78.0, WIDTH as f32 - 48.0, 1.0), TRACK);

        // tabs
        let all = rect(WIDTH as f32 - 24.0 - 250.0, 30.0, 250.0, 30.0);
        cv.fill(all, TRACK);
        for (i, t) in ["WALLPAPER", "DISPLAY"].iter().enumerate() {
            let r = rect(WIDTH as f32 - 24.0 - 250.0 + i as f32 * 125.0, 30.0, 125.0, 30.0);
            let pill = r.inset(px(3.0) as i32);
            let on = self.tab == i as u8;
            if on {
                cv.fill(pill, accent);
            } else if hot(r) {
                cv.fill_alpha(pill, 0xffffff, 18);
            }
            f.draw_center(cv, Face::Mono, px(9.5), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(19.0), t, if on { 0x0a0a0a } else { DIM }, px(1.4));
            hits.push((r, Action::Tab(i as u8)));
        }
        if self.tab == 1 {
            self.draw_display(cv, f, accent, mouse, pressed, s, &mut hits);
            return hits;
        }

        // themes
        let label = |f: &mut Fonts, cv: &mut Canvas, x: f32, y: f32, t: &str| {
            f.draw(cv, Face::Mono, px(9.5), px(x), px(y), t, DIM, px(1.8));
        };
        label(f, cv, 24.0, 104.0, "THEME");
        let cols = THEMES.len().div_ceil(2);
        let tw = (WIDTH as f32 - 48.0 - 12.0 * (cols - 1) as f32) / cols as f32;
        let th = tw * 9.0 / 16.0;
        let size = rect(0.0, 0.0, tw, th);
        if self.thumbs.first().map_or(true, |c| c.w != size.w) {
            self.thumbs = THEMES.iter().map(|t| thumbnail(t.0, size.w, size.h)).collect();
        }
        let current = theme::get(&cfg.theme).name;
        for (i, (name, title)) in THEMES.iter().enumerate() {
            let r = rect(24.0 + (i % cols) as f32 * (tw + 12.0), 114.0 + (i / cols) as f32 * 112.0, tw, th);
            let thumb = &self.thumbs[i];
            for y in 0..thumb.h.min(r.h) {
                for x in 0..thumb.w.min(r.w) {
                    cv.blend(r.x + x, r.y + y, thumb.px[(y * thumb.w + x) as usize], 255);
                }
            }
            let selected = *name == current;
            if selected {
                cv.frame(r, px(2.0).round() as i32, accent, 255, 255);
            } else {
                let a = if hot(r) { 120 } else { 30 };
                cv.frame(r, 1, 0xffffff, a, a);
            }
            let title = title.split(" —").next().unwrap_or(title);
            f.draw(cv, Face::Mono, px(10.0), r.x as f32 + px(2.0), r.bottom() as f32 + px(17.0), &title.to_uppercase(), if selected { TEXT } else { DIM }, px(1.4));
            hits.push((r, Action::Set("theme", Value::String(name.to_string()))));
        }

        // panels
        for x in [24.0, 388.0] {
            let r = rect(x, 368.0, 348.0, 276.0);
            cv.grad_fill(r, mix(CARD, 0xffffff, 5), CARD, 255);
            cv.frame(r, 1, 0xffffff, 26, 10);
        }
        label(f, cv, 42.0, 394.0, "LOOK");
        label(f, cv, 406.0, 394.0, "BEHAVIOUR");

        // left panel: accent + segmented choices
        let row_y = |i: usize| 410.0 + i as f32 * 45.0;
        let name = |f: &mut Fonts, cv: &mut Canvas, x: f32, y: f32, t: &str| {
            f.draw(cv, Face::Mono, px(11.0), px(x), px(y + 19.0), t, TEXT, px(0.4));
        };
        name(f, cv, 42.0, row_y(0), "Accent");
        for (i, (key, _, col)) in ACCENTS.iter().enumerate() {
            let r = rect(212.0 + i as f32 * 28.0, row_y(0) + 4.0, 22.0, 22.0);
            let selected = theme::accent_color(&cfg.accent) == *col;
            if selected || hot(r) {
                cv.frame(r, px(1.5).round() as i32, *col, 255, 255);
            }
            let d = r.inset(px(if selected { 4.0 } else { 5.0 }) as i32);
            cv.fill(d, *col);
            hits.push((r, Action::Set("accent", Value::String(key.to_string()))));
        }
        let scale = cfg.layout.scale;
        let segments: [(&str, &str, Vec<(&str, Value, bool)>); 4] = [
            (
                "Widget size",
                "layout.scale",
                vec![("Small", Value::Float(0.85), scale < 0.95), ("Medium", Value::Float(1.0), (0.95..=1.1).contains(&scale)), ("Large", Value::Float(1.2), scale > 1.1)],
            ),
            (
                "Position",
                "position",
                ["auto", "left", "right"]
                    .iter()
                    .zip(["Auto", "Left", "Right"])
                    .map(|(v, l)| (l, Value::String(v.to_string()), cfg.position == *v || (*v == "auto" && !matches!(cfg.position.as_str(), "left" | "right"))))
                    .collect(),
            ),
            ("Clock", "clock_24h", vec![("24 h", Value::Boolean(true), cfg.clock_24h), ("12 h", Value::Boolean(false), !cfg.clock_24h)]),
            ("Temperature", "fahrenheit", vec![("°C", Value::Boolean(false), !cfg.fahrenheit), ("°F", Value::Boolean(true), cfg.fahrenheit)]),
        ];
        for (i, (title, key, opts)) in segments.into_iter().enumerate() {
            let y = row_y(i + 1);
            name(f, cv, 42.0, y, title);
            let all = rect(184.0, y + 1.0, 170.0, 28.0);
            cv.fill(all, TRACK);
            let w = 170.0 / opts.len() as f32;
            for (j, (text, value, on)) in opts.into_iter().enumerate() {
                let r = rect(184.0 + j as f32 * w, y + 1.0, w, 28.0);
                let pill = r.inset(px(3.0) as i32);
                if on {
                    cv.fill(pill, accent);
                } else if hot(r) {
                    cv.fill_alpha(pill, 0xffffff, 18);
                }
                let col = if on { 0x0a0a0a } else { DIM };
                f.draw_center(cv, Face::Mono, px(9.5), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(18.0), text, col, px(0.3));
                hits.push((r, Action::Set(key, value)));
            }
        }

        // right panel: toggles
        let autostart_label = if cfg!(windows) { "Start with Windows" } else { "Start at login" };
        let toggles: [(&str, bool, Action); TOGGLES] = [
            (autostart_label, autostart, Action::Autostart(!autostart)),
            ("Show seconds", cfg.show_seconds, Action::Set("show_seconds", Value::Boolean(!cfg.show_seconds))),
            ("Smooth animation", cfg.motion, Action::Set("motion", Value::Boolean(!cfg.motion))),
            ("Calm on battery", cfg.battery_saver, Action::Set("battery_saver", Value::Boolean(!cfg.battery_saver))),
            ("Art card", cfg.card, Action::Set("card", Value::Boolean(!cfg.card))),
            ("Pause when covered", cfg.pause_when_covered, Action::Set("pause_when_covered", Value::Boolean(!cfg.pause_when_covered))),
        ];
        for (i, (title, on, action)) in toggles.into_iter().enumerate() {
            let y = 406.0 + i as f32 * 38.0;
            self.targets[i] = if on { 1.0 } else { 0.0 };
            if self.first {
                self.knobs[i] = self.targets[i];
            }
            let row = rect(398.0, y, 328.0, 34.0);
            if hot(row) {
                cv.fill_alpha(row, 0xffffff, 10);
            }
            name(f, cv, 406.0, y + 3.0, title);
            let k = self.knobs[i];
            let track = rect(672.0, y + 7.0, 40.0, 21.0);
            let col = mix(TRACK, accent, (k * 255.0) as u32);
            cv.fill(track, col);
            let knob = rect(675.0 + 19.0 * k, y + 10.0, 15.0, 15.0);
            let col = mix(0x9a9a9a, 0x0c0c0c, (k * 255.0) as u32);
            cv.fill(knob, col);
            hits.push((row, action));
        }
        self.first = false;

        // footer buttons
        let buttons = [("Card pictures", Action::OpenCards), ("Theme art", Action::OpenRenders), ("Config folder", Action::OpenConfig), ("Updates", Action::Updates), ("Quit", Action::Quit)];
        let bw = (WIDTH as f32 - 48.0 - 12.0 * (buttons.len() - 1) as f32) / buttons.len() as f32;
        for (i, (text, action)) in buttons.into_iter().enumerate() {
            let r = rect(24.0 + i as f32 * (bw + 12.0), 664.0, bw, 36.0);
            let fill = if hot(r) { 0x262626 } else { CARD };
            cv.fill(r, fill);
            cv.frame(r, 1, 0xffffff, 30, 14);
            let col = if action == Action::Quit { 0xd08a7a } else { TEXT };
            f.draw_center(cv, Face::Mono, px(10.0), r.x as f32 + r.w as f32 / 2.0, r.y as f32 + px(22.0), text, col, px(0.4));
            hits.push((r, action));
        }
        hits
    }
}

//! Themes: a background scene, a palette of dark grays, and where the
//! widgets cluster so they don't cover the art.

use crate::art::{self, gray, Rng};
use crate::canvas::{Canvas, Rect};
use crate::layout::{Anchor, MonitorLayout};

pub const THEMES: [(&str, &str); 8] = [
    ("ridge", "Ridge — mountains at night"),
    ("lunar", "Lunar — tonight's moon"),
    ("starfield", "Starfield — constellations"),
    ("mono", "Mono — gray tiles and lines"),
    ("sigil", "Sigil — chrome crest"),
    ("thorn", "Thorn — barbed vines"),
    ("seraph", "Seraph — blade wings"),
    ("nova", "Nova — needle star"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    Ridge,
    Lunar,
    Starfield,
    Mono,
    Sigil,
    Thorn,
    Seraph,
    Nova,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardArt {
    Moon,
    Planet,
    Sigil,
}

pub struct Palette {
    pub text: u32,
    pub dim: u32,
    pub label: u32,
    pub faint: u32,
    pub line: u32,
    pub accent: u32,
    pub warm: u32,
    pub hot: u32,
    /// Tile shades, used in turn so neighbouring widgets differ.
    pub tiles: [u32; 4],
    pub tile_alpha: u32,
}

pub struct Theme {
    pub name: &'static str,
    pub scene: Scene,
    pub pal: Palette,
    pub anchor: Anchor,
    pub anchor_portrait: Anchor,
    pub card: CardArt,
}

impl Theme {
    /// Cybersigilism themes add needle tips to the tiles.
    pub fn sigil(&self) -> bool {
        matches!(self.scene, Scene::Sigil | Scene::Thorn | Scene::Seraph | Scene::Nova)
    }
}

/// The four cybersigilism themes share everything but the artwork.
fn inked(name: &'static str, scene: Scene) -> Theme {
    let pal = Palette { tiles: [0x0d0d0d, 0x121212, 0x0a0a0a, 0x161616], tile_alpha: 222, ..base_palette() };
    Theme { name, scene, pal, anchor: Anchor::TopLeft, anchor_portrait: Anchor::BottomLeft, card: CardArt::Sigil }
}

fn base_palette() -> Palette {
    Palette {
        text: 0xd6d6d6,
        dim: 0x8c8c8c,
        label: 0x7a7a7a,
        faint: 0x4c4c4c,
        line: 0x222222,
        accent: 0xbdbdbd,
        warm: 0xc8a05a,
        hot: 0xcf6a55,
        tiles: [0x121212, 0x181818, 0x0f0f0f, 0x1c1c1c],
        tile_alpha: 214,
    }
}

pub fn get(name: &str) -> Theme {
    match name.trim().to_ascii_lowercase().as_str() {
        "lunar" | "moon" => Theme { name: "lunar", scene: Scene::Lunar, pal: base_palette(), anchor: Anchor::Left, anchor_portrait: Anchor::BottomLeft, card: CardArt::Planet },
        "starfield" | "stars" => Theme {
            name: "starfield",
            scene: Scene::Starfield,
            pal: Palette { tile_alpha: 200, ..base_palette() },
            anchor: Anchor::BottomLeft,
            anchor_portrait: Anchor::BottomLeft,
            card: CardArt::Moon,
        },
        "mono" | "minimal" | "tiles" => Theme {
            name: "mono",
            scene: Scene::Mono,
            pal: Palette { tiles: [0x131313, 0x1a1a1a, 0x101010, 0x1f1f1f], tile_alpha: 255, ..base_palette() },
            anchor: Anchor::TopLeft,
            anchor_portrait: Anchor::TopLeft,
            card: CardArt::Moon,
        },
        "sigil" => inked("sigil", Scene::Sigil),
        "thorn" | "thorns" => inked("thorn", Scene::Thorn),
        "seraph" | "wings" => inked("seraph", Scene::Seraph),
        "nova" => inked("nova", Scene::Nova),
        _ => Theme { name: "ridge", scene: Scene::Ridge, pal: base_palette(), anchor: Anchor::TopLeft, anchor_portrait: Anchor::TopLeft, card: CardArt::Planet },
    }
}

pub const ACCENTS: [(&str, &str, u32); 5] = [
    ("mono", "Mono", 0xc8c8c8),
    ("ice", "Ice", 0x8fc3e8),
    ("mint", "Mint", 0x8fd6b4),
    ("amber", "Amber", 0xe0b566),
    ("rose", "Rose", 0xe08c98),
];

pub fn accent_color(name: &str) -> u32 {
    ACCENTS.iter().find(|a| a.0 == name).unwrap_or(&ACCENTS[0]).2
}

/// Paint the scene. `moon_age` is the real lunar phase (0..1).
pub fn draw_scene(t: &Theme, cv: &mut Canvas, l: &MonitorLayout, moon_age: f32) {
    let full = cv.bounds();
    let seed = (l.w as u32).wrapping_mul(31) ^ (l.h as u32).wrapping_mul(17) ^ (l.index as u32 * 1013);
    let s = l.w.min(l.h) as f32;
    // keep the moon away from the widgets when they sit on the right
    let mirror = !l.widgets.is_empty() && l.widgets.iter().all(|w| w.1.x > l.w / 2);
    let flip = |x: f32| if mirror { 1.0 - x } else { x };
    match t.scene {
        Scene::Ridge => {
            art::sky(cv, full, 7.0, 22.0, seed);
            let horizon = if l.portrait { 0.62 } else { 0.56 };
            // stars first (mountains cover the lower ones)
            art::stars(cv, full, 0.55, seed as u64, None);
            let (mx, my) = if l.portrait { (flip(0.72), 0.16) } else { (flip(0.80), 0.20) };
            art::moon(cv, l.w as f32 * mx, l.h as f32 * my, s * 0.045, moon_age, seed, 1.0);
            art::mountains(cv, full, 6, seed, horizon, 42.0, 7.0);
        }
        Scene::Lunar => {
            art::sky(cv, full, 4.0, 6.0, seed);
            art::stars(cv, full, 0.35, seed as u64, None);
            let (cx, cy, r) = if l.portrait { (l.w as f32 * flip(0.55), l.h as f32 * 0.27, l.w as f32 * 0.36) } else { (l.w as f32 * flip(0.70), l.h as f32 * 0.48, l.h as f32 * 0.31) };
            // orbit hairlines and ticks around the moon
            orbit(cv, cx, cy, r * 1.32, 0x1c1c1c, seed);
            orbit(cv, cx, cy, r * 1.62, 0x141414, seed ^ 99);
            art::moon(cv, cx, cy, r, moon_age, seed, 1.0);
        }
        Scene::Starfield => {
            art::sky(cv, full, 3.0, 9.0, seed);
            art::haze(cv, full, seed, 0.22);
            art::stars(cv, full, 1.3, seed as u64, None);
            art::constellations(cv, full, seed as u64 ^ 0x55, 4, 0x2a2a2a);
        }
        Scene::Sigil | Scene::Seraph | Scene::Nova => {
            art::sky(cv, full, 4.0, 8.0, seed);
            art::stars(cv, full, 0.18, seed as u64, None);
            // the piece sits opposite the widgets (above them on tall screens)
            let (cx, cy) = if l.portrait { (l.w as f32 * 0.5, l.h as f32 * 0.31) } else { (l.w as f32 * flip(0.66), l.h as f32 * 0.5) };
            let room = if l.portrait { l.w as f32 * 0.5 } else { (l.w as f32 * 0.34).min(l.h as f32 * 0.62) };
            match t.scene {
                Scene::Sigil => crate::sigil::crest(cv, cx, cy, (l.h as f32 * 0.34).min(room * 0.72), seed as u64, 150.0),
                Scene::Seraph => crate::sigil::wings(cv, cx, cy, room * 0.6, seed as u64),
                _ => crate::sigil::nova(cv, cx, cy, (l.h as f32 * 0.33).min(room * 0.72), seed as u64),
            }
        }
        Scene::Thorn => {
            art::sky(cv, full, 4.0, 7.0, seed);
            art::stars(cv, full, 0.12, seed as u64, None);
            crate::sigil::thorns(cv, seed as u64, mirror);
        }
        Scene::Mono => {
            cv.fill(full, 0x070707);
            let step = ((28.0 * l.u).round() as i32).max(10);
            let mut y = step / 2;
            while y < l.h {
                let mut x = step / 2;
                while x < l.w {
                    cv.fill(Rect::new(x, y, 1, 1), 0x151515);
                    x += step;
                }
                y += step;
            }
            // a few empty frames in different shades, like a contact sheet
            let mut rng = Rng::new(seed as u64 ^ 0x1234);
            for i in 0..7 {
                let w = rng.range(0.08, 0.26) * l.w as f32;
                let h = rng.range(0.08, 0.30) * l.h as f32;
                let x = rng.range(0.0, 1.0) * (l.w as f32 - w);
                let y = rng.range(0.0, 1.0) * (l.h as f32 - h);
                let r = Rect::new(x as i32, y as i32, w as i32, h as i32);
                let shade = [0x0a0a0a, 0x0c0c0c, 0x0e0e0e, 0x090909][i % 4];
                cv.fill(r, shade);
                if i % 2 == 0 {
                    cv.outline(r, 0x171717);
                }
            }
        }
    }
}

fn orbit(cv: &mut Canvas, cx: f32, cy: f32, r: f32, c: u32, seed: u32) {
    let mut rng = Rng::new(seed as u64);
    let start = rng.range(0.0, 6.28);
    let span = rng.range(2.2, 4.2);
    let n = (r * span) as i32;
    for i in 0..n {
        let a = start + span * i as f32 / n as f32;
        cv.blend((cx + a.cos() * r) as i32, (cy + a.sin() * r) as i32, c, 255);
    }
    for k in 0..24 {
        let a = start + span * k as f32 / 23.0;
        let (c0, s0) = (a.cos(), a.sin());
        let len = if k % 6 == 0 { 9.0 } else { 4.0 };
        cv.line_aa(cx + c0 * r, cy + s0 * r, cx + c0 * (r + len), cy + s0 * (r + len), gray(48.0));
    }
}

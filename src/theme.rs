//! Themes: a background scene, a palette of dark grays, and where the
//! widgets cluster so they don't cover the art.

use crate::art::{self, gray, Rng};
use crate::canvas::{Canvas, Rect};
use crate::layout::{at, nudge, Anchor, MonitorLayout, Place, Widget as W, X, Y};

pub const THEMES: [(&str, &str); 10] = [
    ("ridge", "Ridge — mountains at night"),
    ("lunar", "Lunar — tonight's moon"),
    ("starfield", "Starfield — constellations"),
    ("mono", "Mono — gray tiles and lines"),
    ("sigil", "Sigil — chrome crest"),
    ("thorn", "Thorn — barbed vines"),
    ("seraph", "Seraph — blade wings"),
    ("nova", "Nova — needle star"),
    ("liquid", "Liquid — molten silver"),
    ("mercury", "Mercury — silver ribbons"),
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
    Liquid,
    Mercury,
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

/// How the stats are dressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Skin {
    /// Shaded square tiles.
    Tile,
    /// No box: text on a soft shadow, with a hairline rule.
    Loose,
    /// No box: a hairline rail down the left side.
    Rail,
    /// No box: chrome blades and thorn brackets.
    Chrome,
}

pub struct Theme {
    pub name: &'static str,
    pub skin: Skin,
    /// Where the widgets go on wide screens (tall screens use the stack).
    pub places: &'static [Place],
    pub scene: Scene,
    pub pal: Palette,
    pub anchor: Anchor,
    pub anchor_portrait: Anchor,
    pub card: CardArt,
}

impl Theme {
    /// Cybersigilism themes add needle tips to the tiles.
    pub fn sigil(&self) -> bool {
        matches!(self.scene, Scene::Sigil | Scene::Thorn | Scene::Seraph | Scene::Nova | Scene::Liquid | Scene::Mercury)
    }
}

use crate::layout::X::{Right, Under};
use crate::layout::Y::{Below, With};

/// Clock top left, the rest scattered: two on the right under the moon,
/// the graph down on the ridges.
const RIDGE: &[Place] = &[
    at(W::Clock, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    nudge(W::System, Under(W::Clock, 0.0), Below(W::Clock), 0.0, 40.0),
    at(W::Cpu, X::At(1.0, 1.0), Y::At(0.30, 0.0)),
    nudge(W::Gpu, Under(W::Cpu, 1.0), Below(W::Cpu), -70.0, 0.0),
    at(W::Peaks, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
    at(W::Activity, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
    at(W::Card, X::At(0.5, 0.5), Y::At(1.0, 1.0)),
];

/// An editorial column down the left, the clock as a caption at the bottom,
/// the moon to the right.
const LUNAR: &[Place] = &[
    at(W::Cpu, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    nudge(W::Gpu, Under(W::Cpu, 0.0), Below(W::Cpu), 56.0, 0.0),
    at(W::Gpu, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::System, Under(W::Cpu, 0.0), Below(W::Gpu)),
    at(W::System, X::At(0.0, 0.0), Y::At(0.42, 0.5)),
    at(W::Peaks, Right(W::Gpu), With(W::Gpu, 0.0)),
    nudge(W::Peaks, Right(W::Cpu), With(W::Cpu, 0.0), 30.0, 0.0),
    at(W::Peaks, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Activity, Under(W::Peaks, 0.0), Below(W::Peaks)),
    at(W::Activity, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Clock, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
    nudge(W::Card, Right(W::Clock), With(W::Clock, 1.0), 20.0, 0.0),
    at(W::Card, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
];

/// Scattered like stars, the clock in the middle; lines join them.
const STARFIELD: &[Place] = &[
    at(W::Clock, X::At(0.5, 0.5), Y::At(0.46, 0.5)),
    at(W::Cpu, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    nudge(W::Gpu, X::At(1.0, 1.0), Y::At(0.0, 0.0), -40.0, 30.0),
    nudge(W::System, X::At(0.0, 0.0), Y::At(1.0, 1.0), 60.0, 0.0),
    at(W::Activity, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
    at(W::Peaks, X::At(1.0, 1.0), Y::At(0.6, 0.5)),
    at(W::Card, X::At(0.0, 0.0), Y::At(0.55, 0.5)),
];

/// A bento block of tiles, snug against each other.
const MONO: &[Place] = &[
    at(W::Clock, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Peaks, Right(W::Clock), With(W::Clock, 1.0)),
    at(W::Cpu, Under(W::Clock, 0.0), Below(W::Clock)),
    at(W::Cpu, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Gpu, Right(W::Cpu), With(W::Cpu, 0.0)),
    at(W::Gpu, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::System, Under(W::Cpu, 0.0), Below(W::Cpu)),
    at(W::System, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
    at(W::Activity, Right(W::System), With(W::System, 0.0)),
    at(W::Activity, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Peaks, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
    at(W::Card, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
];

/// Mirrored columns either side of the crest, the clock centred above it.
const SIGIL: &[Place] = &[
    at(W::Clock, X::At(0.5, 0.5), Y::At(0.0, 0.0)),
    at(W::Cpu, X::At(0.0, 0.0), Y::At(0.3, 0.0)),
    at(W::Activity, Under(W::Cpu, 0.0), Below(W::Cpu)),
    at(W::Activity, X::At(0.0, 0.0), Y::At(0.3, 0.0)),
    at(W::System, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
    at(W::Card, X::At(1.0, 1.0), Y::At(0.0, 0.0)),
    at(W::Gpu, Under(W::Card, 1.0), Below(W::Card)),
    at(W::Gpu, X::At(1.0, 1.0), Y::At(0.3, 0.0)),
    at(W::Peaks, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
];

/// Columns on both sides up top, the wings between, the clock under them.
const SERAPH: &[Place] = &[
    at(W::Clock, X::At(0.5, 0.5), Y::At(1.0, 1.0)),
    at(W::Cpu, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Gpu, Under(W::Cpu, 0.0), Below(W::Cpu)),
    at(W::Gpu, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Activity, Under(W::Gpu, 0.0), Below(W::Gpu)),
    at(W::Activity, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::System, X::At(1.0, 1.0), Y::At(0.0, 0.0)),
    at(W::Peaks, Under(W::System, 1.0), Below(W::System)),
    at(W::Peaks, X::At(1.0, 1.0), Y::At(0.0, 0.0)),
    at(W::Card, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
];

/// The four corners, the star in the middle.
const NOVA: &[Place] = &[
    at(W::Clock, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Peaks, Under(W::Clock, 0.0), Below(W::Clock)),
    at(W::Peaks, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Cpu, X::At(1.0, 1.0), Y::At(0.0, 0.0)),
    at(W::Activity, Under(W::Cpu, 1.0), Below(W::Cpu)),
    at(W::Activity, X::At(1.0, 1.0), Y::At(0.0, 0.0)),
    at(W::Gpu, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
    at(W::System, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
    at(W::Card, Under(W::Peaks, 0.0), Below(W::Peaks)),
    at(W::Card, X::At(0.0, 0.0), Y::At(0.5, 0.5)),
];

/// The clock centred over the flow, the stats standing in a row on the
/// pool's black water.
const LIQUID: &[Place] = &[
    at(W::Clock, X::At(0.5, 0.5), Y::At(0.0, 0.0)),
    at(W::Activity, X::At(0.0, 0.0), Y::At(0.0, 0.0)),
    at(W::Card, X::At(1.0, 1.0), Y::At(0.0, 0.0)),
    at(W::Cpu, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
    nudge(W::Gpu, Right(W::Cpu), With(W::Cpu, 1.0), 24.0, 0.0),
    nudge(W::System, Right(W::Gpu), With(W::Gpu, 1.0), 24.0, 0.0),
    at(W::Peaks, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
];

/// One column down the middle, vines climbing in from both sides.
const THORN: &[Place] = &[
    at(W::Clock, X::At(0.5, 0.5), Y::At(0.02, 0.0)),
    nudge(W::Cpu, X::At(0.5, 1.0), Below(W::Clock), -12.0, 0.0),
    nudge(W::Gpu, X::At(0.5, 0.0), Below(W::Clock), 12.0, 0.0),
    at(W::System, Under(W::Cpu, 1.0), Below(W::Cpu)),
    at(W::System, X::At(0.5, 1.0), Y::At(0.5, 0.5)),
    at(W::Activity, Under(W::Gpu, 0.0), Below(W::Gpu)),
    at(W::Activity, X::At(0.5, 0.5), Y::At(0.5, 0.5)),
    at(W::Peaks, X::At(0.5, 0.5), Below(W::System)),
    at(W::Peaks, X::At(0.5, 0.5), Below(W::Activity)),
    at(W::Peaks, X::At(0.5, 0.5), Y::At(1.0, 1.0)),
    at(W::Card, X::At(1.0, 1.0), Y::At(1.0, 1.0)),
];

/// The four cybersigilism themes share the palette and the chrome skin.
fn inked(name: &'static str, scene: Scene, places: &'static [Place]) -> Theme {
    let pal = Palette { tiles: [0x0d0d0d, 0x121212, 0x0a0a0a, 0x161616], tile_alpha: 222, ..base_palette() };
    Theme { name, skin: Skin::Chrome, places, scene, pal, anchor: Anchor::TopLeft, anchor_portrait: Anchor::BottomLeft, card: CardArt::Sigil }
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
        "lunar" | "moon" => Theme { name: "lunar", skin: Skin::Rail, places: LUNAR, scene: Scene::Lunar, pal: base_palette(), anchor: Anchor::Left, anchor_portrait: Anchor::BottomLeft, card: CardArt::Planet },
        "starfield" | "stars" => Theme {
            name: "starfield",
            skin: Skin::Loose,
            places: STARFIELD,
            scene: Scene::Starfield,
            pal: Palette { tile_alpha: 200, ..base_palette() },
            anchor: Anchor::BottomLeft,
            anchor_portrait: Anchor::BottomLeft,
            card: CardArt::Moon,
        },
        "mono" | "minimal" | "tiles" => Theme {
            name: "mono",
            skin: Skin::Tile,
            places: MONO,
            scene: Scene::Mono,
            pal: Palette { tiles: [0x131313, 0x1a1a1a, 0x101010, 0x1f1f1f], tile_alpha: 255, ..base_palette() },
            anchor: Anchor::TopLeft,
            anchor_portrait: Anchor::TopLeft,
            card: CardArt::Moon,
        },
        "sigil" => inked("sigil", Scene::Sigil, SIGIL),
        "thorn" | "thorns" => inked("thorn", Scene::Thorn, THORN),
        "seraph" | "wings" => inked("seraph", Scene::Seraph, SERAPH),
        "nova" => inked("nova", Scene::Nova, NOVA),
        "liquid" | "silver" | "molten" => inked("liquid", Scene::Liquid, LIQUID),
        "mercury" | "ribbons" => inked("mercury", Scene::Mercury, LIQUID),
        _ => Theme { name: "ridge", skin: Skin::Loose, places: RIDGE, scene: Scene::Ridge, pal: base_palette(), anchor: Anchor::TopLeft, anchor_portrait: Anchor::TopLeft, card: CardArt::Planet },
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

/// Bump when the ray-traced art changes, so old cached renders are dropped.
const ART_VERSION: u32 = 4;

/// Paint the scene. `moon_age` is the real lunar phase (0..1).
/// The ray-traced scenes take seconds, so they come from the disk cache when
/// this screen, theme and layout were rendered before.
fn traced(t: &Theme) -> bool {
    matches!(t.scene, Scene::Sigil | Scene::Thorn | Scene::Seraph | Scene::Nova | Scene::Liquid | Scene::Mercury)
}

/// Where this screen's ray-traced art is cached, for themes that have any.
fn cache_path(t: &Theme, l: &MonitorLayout) -> Option<std::path::PathBuf> {
    if !traced(t) || l.w * l.h < 640 * 360 {
        return None;
    }
    let mut key = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |v: i64| {
        key ^= v as u64;
        key = key.wrapping_mul(0x100_0000_01b3);
    };
    mix(ART_VERSION as i64);
    mix(l.w as i64);
    mix(l.h as i64);
    mix(l.index as i64);
    for (w, r) in &l.widgets {
        mix(*w as i64);
        mix(((r.x as i64) << 32) ^ ((r.y as i64) << 16) ^ ((r.w as i64) << 8) ^ r.h as i64);
    }
    Some(crate::config::config_dir().join("cache").join(format!("{}-{}x{}-{:016x}.png", t.name, l.w, l.h, key)))
}

/// True when drawing this scene is quick: no ray tracing, or already cached.
pub fn ready(t: &Theme, l: &MonitorLayout) -> bool {
    cache_path(t, l).is_none_or(|p| p.exists())
}

/// Render and cache the art for these screens, at idle priority. Run on a
/// background thread; `stop` abandons it when the user has moved on.
pub fn prewarm(t: &Theme, layouts: &[MonitorLayout], stop: &dyn Fn() -> bool) {
    crate::rt::set_quiet();
    for l in layouts {
        if stop() {
            return;
        }
        if !ready(t, l) {
            let mut cv = Canvas::new(l.w, l.h);
            draw_scene(t, &mut cv, l, 0.0);
        }
    }
}

/// Paint the scene. `moon_age` is the real lunar phase (0..1).
/// The ray-traced scenes take seconds, so they come from the disk cache when
/// this screen, theme and layout were rendered before.
pub fn draw_scene(t: &Theme, cv: &mut Canvas, l: &MonitorLayout, moon_age: f32) {
    let Some(path) = cache_path(t, l) else {
        return paint_scene(t, cv, l, moon_age);
    };
    let dir = path.parent().unwrap().to_path_buf();
    if let Ok(img) = image::open(&path) {
        let img = img.to_rgb8();
        if img.width() as i32 == cv.w && img.height() as i32 == cv.h {
            for (i, p) in img.pixels().enumerate() {
                cv.px[i] = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
            }
            return;
        }
    }
    let t0 = std::time::Instant::now();
    paint_scene(t, cv, l, moon_age);
    crate::log(&format!("rendered {} at {}x{} in {} ms", t.name, l.w, l.h, t0.elapsed().as_millis()));
    let _ = std::fs::create_dir_all(&dir);
    let mut img = image::RgbImage::new(cv.w as u32, cv.h as u32);
    for (i, p) in img.pixels_mut().enumerate() {
        let c = cv.px[i];
        *p = image::Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    // write then rename, so a half-written file is never read back
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    if img.save_with_format(&tmp, image::ImageFormat::Png).is_ok() && std::fs::rename(&tmp, &path).is_ok() {
        prune(&dir, 24);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Keep only the newest `keep` renders in the cache.
fn prune(dir: &std::path::Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "png"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(p);
    }
}

fn paint_scene(t: &Theme, cv: &mut Canvas, l: &MonitorLayout, moon_age: f32) {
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
            let (cx, cy, r) = lunar_moon(l);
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
            art::sky(cv, full, 3.0, 9.0, seed);
            art::stars(cv, full, 0.16, seed as u64, None);
            // the piece's shape decides where it fits; the picture is the
            // path-traced render of that same piece
            let ps = 1920u32.wrapping_mul(31) ^ 1080u32.wrapping_mul(17);
            let (mut m, name, pref, cap, glints) = match t.scene {
                Scene::Sigil => (crate::sigil::crest(ps as u64), "sigil.png", (0.5, 0.56), 0.80, 4),
                Scene::Seraph => (crate::sigil::wings(ps as u64), "seraph.png", (0.5, 0.46), 0.70, 5),
                _ => (crate::sigil::nova(ps as u64), "nova.png", (0.5, 0.52), 0.80, 5),
            };
            fit_art(&mut m, l, pref, cap);
            let (x0, y0, x1, y1) = m.bounds();
            crate::plates::piece(cv, name, (x0, y0, x1 - x0, y1 - y0), glints, seed as u64);
        }
        Scene::Liquid | Scene::Mercury => {
            crate::plates::plate(cv, if t.scene == Scene::Liquid { "liquid.jpg" } else { "mercury.jpg" });
            crate::plates::calm(cv, l, 0.82);
        }
        Scene::Thorn => {
            art::sky(cv, full, 3.0, 8.0, seed);
            art::stars(cv, full, 0.12, seed as u64, None);
            // the vines were rendered for a 3840 x 2160 screen; scale them to
            // this one, each kept against its own edge
            let ps = 1920u32.wrapping_mul(31) ^ 1080u32.wrapping_mul(17);
            let (w, h) = (l.w as f32, l.h as f32);
            let s = (h / 2160.0).min(w / 3840.0 * 1.7);
            let dy = (h - 2160.0 * s) / 2.0;
            for (i, (m, name)) in crate::sigil::thorns(3840.0, 2160.0, ps as u64).iter().zip(["thorn-left.png", "thorn-right.png"]).enumerate() {
                let (x0, y0, x1, y1) = m.bounds();
                let x = if i == 0 { x0 * s } else { w - (3840.0 - x0) * s };
                crate::plates::piece(cv, name, (x, y0 * s + dy, (x1 - x0) * s, (y1 - y0) * s), 3, seed as u64 + i as u64);
            }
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

/// Scale and move a piece built around (0, 0) into the biggest clear space
/// the widgets leave, preferring the spot `pref` (fractions of the screen).
/// `cap` limits its height to that fraction of the screen.
fn fit_art(m: &mut crate::metal::Metal, l: &MonitorLayout, pref: (f32, f32), cap: f32) {
    let (bx0, by0, bx1, by1) = m.bounds();
    let (w, h) = (l.w as f32, l.h as f32);
    let edge = w.min(h) * 0.03;
    let pad = 28.0 * l.u;
    let kcap = (h * cap / (by1 - by0)).min(w * 0.62 / (bx1 - bx0));
    let room = |cx: f32, cy: f32| -> f32 {
        // largest scale that keeps the box on screen and clear of every widget
        let mut k = kcap
            .min((cx - edge) / -bx0)
            .min((w - edge - cx) / bx1)
            .min((cy - edge) / -by0)
            .min((h - edge - cy) / by1);
        for (_, r) in &l.widgets {
            let (rx0, ry0, rx1, ry1) = (r.x as f32 - pad, r.y as f32 - pad, r.right() as f32 + pad, r.bottom() as f32 + pad);
            let kx = if rx1 < cx { (cx - rx1) / -bx0 } else if rx0 > cx { (rx0 - cx) / bx1 } else { 0.0 };
            let ky = if ry1 < cy { (cy - ry1) / -by0 } else if ry0 > cy { (ry0 - cy) / by1 } else { 0.0 };
            k = k.min(kx.max(ky));
        }
        k.max(0.0)
    };
    let mut best = (f32::MIN, pref.0 * w, pref.1 * h, 0.0);
    for i in 0..=24 {
        for j in 0..=16 {
            let (fx, fy) = (0.1 + 0.8 * i as f32 / 24.0, 0.15 + 0.7 * j as f32 / 16.0);
            let (cx, cy) = (fx * w, fy * h);
            let k = room(cx, cy);
            let d = (fx - pref.0).hypot(fy - pref.1);
            let score = k * (1.0 - 0.35 * d);
            if score > best.0 {
                best = (score, cx, cy, k);
            }
        }
    }
    let k = best.3.max(kcap * 0.3);
    m.place(k, best.1, best.2);
}

/// Where the lunar theme's moon sits: opposite the widgets.
pub fn lunar_moon(l: &MonitorLayout) -> (f32, f32, f32) {
    let mirror = !l.widgets.is_empty() && l.widgets.iter().all(|w| w.1.x > l.w / 2);
    let flip = |x: f32| if mirror { 1.0 - x } else { x };
    if l.portrait {
        (l.w as f32 * flip(0.55), l.h as f32 * 0.27, l.w as f32 * 0.36)
    } else {
        (l.w as f32 * flip(0.70), l.h as f32 * 0.48, l.h as f32 * 0.31)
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

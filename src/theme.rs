//! Themes: a background scene, a palette of dark grays, and where the
//! widgets cluster so they don't cover the art.

use crate::art;
use crate::canvas::{Canvas, Rect};
use crate::layout::{at, nudge, Anchor, MonitorLayout, Place, Widget as W, X, Y};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    All,
    Silver,
    Sky,
    Minimal,
    Cyber,
}

pub struct Entry {
    pub name: &'static str,
    pub title: &'static str,
    pub category: Category,
    pub thumb: &'static [u8],
}

macro_rules! entry {
    ($name:literal, $title:literal, $category:ident) => {
        Entry {
            name: $name,
            title: $title,
            category: Category::$category,
            thumb: include_bytes!(concat!("../assets/thumbs/", $name, ".jpg")),
        }
    };
}

pub const THEMES: [Entry; 15] = [
    entry!("liquid", "Liquid — molten silver", Silver),
    entry!("liquid2", "Liquid2 — polished silver", Silver),
    entry!("reliquary", "Reliquary — rose window", Cyber),
    entry!("nocturne", "Nocturne — crescent wings", Cyber),
    entry!("axis", "Axis — graphite eclipse", Minimal),
    entry!("aurora", "Aurora — northern lights", Sky),
    entry!("fold", "Fold — shadow pleats", Minimal),
    entry!("tide", "Tide — silver ripples", Silver),
    entry!("veil", "Veil — folded waves", Silver),
    entry!("lunar", "Lunar — moon atlas", Sky),
    entry!("mono", "Mono — contour study", Minimal),
    entry!("vesper", "Vesper — chrome cybersigil", Cyber),
    entry!("mercury", "Mercury — silver ribbons", Silver),
    entry!("ridge", "Ridge — mountains at night", Sky),
    entry!("starfield", "Starfield — constellations", Sky),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scene {
    Liquid2,
    Reliquary,
    Nocturne,
    Axis,
    Fold,
    Aurora,
    Ridge,
    Lunar,
    Starfield,
    Mono,
    Vesper,
    Tide,
    Veil,
    Liquid,
    Mercury,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CardArt {
    Compass,
    Rosette,
    Year,
    Moon,
    Planet,
    Sigil,
    Phases,
    Calendar,
    Ripple,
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
    Flow,
    Gothic,
    Minimal,
    Horizon,
    /// Shaded square tiles.
    Tile,
    /// No box: text on a soft shadow, with a hairline rule.
    Loose,
    Orbit,
    Wave,
    Glass,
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

/// Instruments along the near edge, leaving the disk clear on the far side.
const LUNAR: &[Place] = &[
    at(W::Clock, X::At(0., 0.), Y::At(0., 0.)),
    at(W::Cpu, X::At(0., 0.), Y::At(0.25, 0.)),
    at(W::Gpu, X::At(0., 0.), Y::At(0.445, 0.)),
    at(W::System, X::At(0., 0.), Y::At(0.64, 0.)),
    at(W::Activity, X::At(0., 0.), Y::At(1., 1.)),
    at(W::Peaks, X::At(0.26, 0.), Y::At(1., 1.)),
    at(W::Card, X::At(0.35, 0.5), Y::At(0.47, 0.5)),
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
    Place {
        width: Some(440.),
        ..at(W::Clock, X::At(0.0, 0.0), Y::At(0.0, 0.0))
    },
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
    at(W::Card, X::At(0.0, 0.0), Y::At(1.0, 1.0)),
];

/// Keep the whole vertical spine of Vesper and the drop in Tide clear.
const VESPER: &[Place] = &[
    at(W::Clock, X::At(0., 0.), Y::At(0., 0.)),
    at(W::Cpu, X::At(0., 0.), Y::At(0.4, 0.5)),
    at(W::Gpu, X::At(0., 0.), Y::At(0.61, 0.5)),
    at(W::Activity, X::At(0., 0.), Y::At(1., 1.)),
    at(W::Card, X::At(1., 1.), Y::At(0., 0.)),
    at(W::System, X::At(1., 1.), Y::At(0.61, 0.5)),
    at(W::Peaks, X::At(1., 1.), Y::At(1., 1.)),
];

const TIDE: &[Place] = &[
    at(W::Clock, X::At(0., 0.), Y::At(0., 0.)),
    at(W::Activity, X::At(0., 0.), Y::At(0.24, 0.)),
    at(W::Card, X::At(1., 1.), Y::At(0., 0.)),
    at(W::Cpu, X::At(0., 0.), Y::At(1., 1.)),
    at(W::Gpu, X::At(1., 1.), Y::At(1., 1.)),
    at(W::System, X::At(0., 0.), Y::At(0.79, 1.)),
    at(W::Peaks, X::At(1., 1.), Y::At(0.79, 1.)),
];

/// The crests rise to the right. Place instruments in the opposite corners.
const VEIL: &[Place] = &[
    at(W::Clock, X::At(0., 0.), Y::At(0., 0.)),
    at(W::Cpu, X::At(0., 0.), Y::At(0.24, 0.)),
    at(W::Gpu, X::At(0.265, 0.), Y::At(0.24, 0.)),
    at(W::System, X::At(1., 1.), Y::At(1., 1.)),
    at(W::Activity, X::At(0.735, 1.), Y::At(1., 1.)),
    at(W::Peaks, X::At(1., 1.), Y::At(0.8, 1.)),
    at(W::Card, X::At(0., 0.), Y::At(1., 1.)),
];

/// Rest the clock inside the shadow of the eclipse.
const AXIS: &[Place] = &[
    at(W::Clock, X::At(0.5, 0.5), Y::At(0.45, 0.5)),
    at(W::Activity, X::At(0., 0.), Y::At(0., 0.)),
    at(W::Card, X::At(1., 1.), Y::At(0., 0.)),
    at(W::Cpu, X::At(0., 0.), Y::At(1., 1.)),
    at(W::Gpu, X::At(1., 1.), Y::At(1., 1.)),
    at(W::System, X::At(0., 0.), Y::At(0.79, 1.)),
    at(W::Peaks, X::At(1., 1.), Y::At(0.79, 1.)),
];

/// Symmetrical placement keeps the full rose window visible.
const ROSE: &[Place] = &[
    at(W::Clock, X::At(0., 0.), Y::At(0., 0.)),
    at(W::Card, X::At(1., 1.), Y::At(0., 0.)),
    at(W::Cpu, X::At(0., 0.), Y::At(0.53, 0.5)),
    at(W::Gpu, X::At(1., 1.), Y::At(0.53, 0.5)),
    at(W::System, X::At(0., 0.), Y::At(0.8, 1.)),
    at(W::Activity, X::At(0., 0.), Y::At(1., 1.)),
    at(W::Peaks, X::At(1., 1.), Y::At(1., 1.)),
];

/// Shelve the instruments under the brightest reflections.
const SHORE: &[Place] = &[
    at(W::Clock, X::At(0.5, 0.5), Y::At(0., 0.)),
    at(W::Card, X::At(1., 1.), Y::At(0., 0.)),
    at(W::Activity, X::At(0., 0.), Y::At(0., 0.)),
    at(W::Cpu, X::At(0., 0.), Y::At(1., 1.)),
    at(W::Gpu, X::At(1., 1.), Y::At(1., 1.)),
    at(W::System, X::At(0.37, 0.5), Y::At(1., 1.)),
    at(W::Peaks, X::At(0.63, 0.5), Y::At(1., 1.)),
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

fn collection(
    name: &'static str,
    scene: Scene,
    places: &'static [Place],
    skin: Skin,
    card: CardArt,
) -> Theme {
    let pal = Palette {
        dim: 0xb7b9bc,
        label: 0x999da1,
        faint: 0x67696c,
        line: 0x303235,
        ..base_palette()
    };
    Theme {
        name,
        skin,
        places,
        scene,
        pal,
        anchor: Anchor::TopLeft,
        anchor_portrait: Anchor::BottomLeft,
        card,
    }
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
        "liquid2" => collection(
            "liquid2",
            Scene::Liquid2,
            SHORE,
            Skin::Flow,
            CardArt::Ripple,
        ),
        "reliquary" => collection(
            "reliquary",
            Scene::Reliquary,
            ROSE,
            Skin::Gothic,
            CardArt::Rosette,
        ),
        "nocturne" => collection(
            "nocturne",
            Scene::Nocturne,
            VESPER,
            Skin::Gothic,
            CardArt::Rosette,
        ),
        "axis" => collection("axis", Scene::Axis, AXIS, Skin::Minimal, CardArt::Year),
        "fold" => collection("fold", Scene::Fold, LUNAR, Skin::Minimal, CardArt::Calendar),
        "aurora" => collection(
            "aurora",
            Scene::Aurora,
            SHORE,
            Skin::Horizon,
            CardArt::Compass,
        ),
        "lunar" | "moon" => Theme {
            name: "lunar",
            skin: Skin::Orbit,
            places: LUNAR,
            scene: Scene::Lunar,
            pal: Palette {
                text: 0xe4e6e9,
                dim: 0xb4bac1,
                label: 0x989fa7,
                faint: 0x666c75,
                line: 0x292e34,
                ..base_palette()
            },
            anchor: Anchor::Left,
            anchor_portrait: Anchor::BottomLeft,
            card: CardArt::Phases,
        },
        "starfield" | "stars" => Theme {
            name: "starfield",
            skin: Skin::Loose,
            places: STARFIELD,
            scene: Scene::Starfield,
            pal: Palette {
                tile_alpha: 200,
                ..base_palette()
            },
            anchor: Anchor::BottomLeft,
            anchor_portrait: Anchor::BottomLeft,
            card: CardArt::Moon,
        },
        "mono" | "minimal" | "tiles" => Theme {
            name: "mono",
            skin: Skin::Tile,
            places: MONO,
            scene: Scene::Mono,
            pal: Palette {
                tiles: [0x141414, 0x191919, 0x101010, 0x161616],
                tile_alpha: 255,
                line: 0x303030,
                label: 0xa0a0a0,
                dim: 0xb0b0b0,
                ..base_palette()
            },
            anchor: Anchor::TopLeft,
            anchor_portrait: Anchor::TopLeft,
            card: CardArt::Calendar,
        },
        "vesper" | "sigil" | "thorn" | "thorns" | "seraph" | "wings" | "nova" => collection(
            "vesper",
            Scene::Vesper,
            VESPER,
            Skin::Chrome,
            CardArt::Sigil,
        ),
        "liquid" | "silver" | "molten" => collection(
            "liquid",
            Scene::Liquid,
            LIQUID,
            Skin::Chrome,
            CardArt::Ripple,
        ),
        "mercury" | "ribbons" => collection(
            "mercury",
            Scene::Mercury,
            LIQUID,
            Skin::Wave,
            CardArt::Ripple,
        ),
        "veil" => collection("veil", Scene::Veil, VEIL, Skin::Wave, CardArt::Ripple),
        "tide" => collection("tide", Scene::Tide, TIDE, Skin::Glass, CardArt::Ripple),
        _ => Theme {
            name: "ridge",
            skin: Skin::Loose,
            places: RIDGE,
            scene: Scene::Ridge,
            pal: base_palette(),
            anchor: Anchor::TopLeft,
            anchor_portrait: Anchor::TopLeft,
            card: CardArt::Planet,
        },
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
    ACCENTS
        .iter()
        .find(|a| a.0 == name)
        .unwrap_or(&ACCENTS[0])
        .2
}

/// Bump when the plates or their shading change.
const ART_VERSION: u32 = 10;

/// Offline plates are cached after cropping and shading.
fn has_plate(t: &Theme) -> bool {
    matches!(
        t.scene,
        Scene::Vesper
            | Scene::Tide
            | Scene::Veil
            | Scene::Liquid
            | Scene::Mercury
            | Scene::Liquid2
            | Scene::Reliquary
            | Scene::Nocturne
    )
}

/// Where this screen's ray-traced art is cached, for themes that have any.
fn cache_path(t: &Theme, l: &MonitorLayout) -> Option<std::path::PathBuf> {
    if cfg!(test) || !has_plate(t) || l.w * l.h < 640 * 360 {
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
    // the widgets' rules and brackets are baked in too
    mix(l.u.to_bits() as i64);
    mix(t.pal.line as i64);
    mix(t.pal.faint as i64);
    for (w, r) in &l.widgets {
        mix(*w as i64);
        for component in [r.x, r.y, r.w, r.h] {
            mix(component as i64);
        }
    }
    Some(
        crate::config::config_dir()
            .join("cache")
            .join(format!("{}-{}x{}-{:016x}.png", t.name, l.w, l.h, key)),
    )
}

/// True if the cached picture already has the widgets' shadows and rules.
pub fn baked(t: &Theme, l: &MonitorLayout) -> bool {
    cache_path(t, l).is_some()
}

/// Where today's sigil card is cached, for the theme that has one. (It is
/// ray traced over the plate, so it goes with this very picture.)
fn sigil_path(t: &Theme, l: &MonitorLayout, day: u32) -> Option<std::path::PathBuf> {
    let has = t.card == CardArt::Sigil && l.widgets.iter().any(|w| w.0 == W::Card);
    let p = cache_path(t, l).filter(|_| has)?;
    let stem = p.file_stem()?.to_string_lossy().into_owned();
    Some(p.with_file_name(format!("{stem}-day{day}.png")))
}

fn today() -> u32 {
    use chrono::Datelike;
    chrono::Local::now().ordinal()
}

/// True when drawing this scene is quick: no ray tracing, or already cached.
pub fn ready(t: &Theme, l: &MonitorLayout) -> bool {
    cache_path(t, l).is_none_or(|p| p.exists()) && sigil_path(t, l, today()).is_none_or(|p| p.exists())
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
            let card = l.widgets.iter().find(|w| w.0 == W::Card).filter(|_| t.card == CardArt::Sigil);
            if let Some((_, r)) = card {
                draw_sigil(t, &mut cv, l, crate::render::card_square(*r, l.u), today());
            }
        }
    }
}

/// Paint the scene. `moon_age` is the real lunar phase (0..1).
/// Reuse the processed plate for this screen and layout.
pub fn draw_scene(t: &Theme, cv: &mut Canvas, l: &MonitorLayout, moon_age: f32) {
    let Some(path) = cache_path(t, l) else {
        return paint_scene(t, cv, l, moon_age);
    };
    let all = cv.bounds();
    if load(&path, cv, all) {
        return;
    }
    let t0 = std::time::Instant::now();
    paint_scene(t, cv, l, moon_age);
    crate::render::decorate(cv, t, l);
    crate::log(&format!("rendered {} at {}x{} in {} ms", t.name, l.w, l.h, t0.elapsed().as_millis()));
    save(&path, cv, all);
}

/// The day's sigil in `a`, from the cache if it is there.
pub fn draw_sigil(t: &Theme, cv: &mut Canvas, l: &MonitorLayout, a: Rect, day: u32) {
    let path = sigil_path(t, l, day);
    if path.as_ref().is_some_and(|p| load(p, cv, a)) {
        return;
    }
    crate::render::paint_sigil(cv, a, day, l.index as u32);
    if let Some(p) = path {
        save(&p, cv, a);
    }
}

/// Fill `r` of the canvas from a cached picture of exactly that size.
fn load(path: &std::path::Path, cv: &mut Canvas, r: Rect) -> bool {
    let Ok(img) = image::open(path) else { return false };
    let img = img.into_rgb8();
    if r.is_empty() || r.intersect(&cv.bounds()) != r || (img.width() as i32, img.height() as i32) != (r.w, r.h) {
        return false;
    }
    let w = cv.w as usize;
    for (y, row) in img.as_raw().chunks_exact(r.w as usize * 3).enumerate() {
        let at = (r.y as usize + y) * w + r.x as usize;
        for (d, p) in cv.px[at..at + r.w as usize].iter_mut().zip(row.chunks_exact(3)) {
            *d = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
        }
    }
    true
}

/// Cache `r` of the canvas as a picture.
fn save(path: &std::path::Path, cv: &Canvas, r: Rect) {
    let r = r.intersect(&cv.bounds());
    let Some(dir) = path.parent().filter(|_| !r.is_empty()) else { return };
    let _ = std::fs::create_dir_all(dir);
    let img = image::RgbImage::from_fn(r.w as u32, r.h as u32, |x, y| {
        let c = cv.px[(r.y as usize + y as usize) * cv.w as usize + r.x as usize + x as usize];
        image::Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8])
    });
    // write then rename, so a half-written file is never read back
    let tmp = path.with_extension(format!("{}.part", std::process::id()));
    if img.save_with_format(&tmp, image::ImageFormat::Png).is_ok() && std::fs::rename(&tmp, path).is_ok() {
        prune(dir, 24);
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// Keep only the newest `keep` renders in the cache.
fn prune(dir: &std::path::Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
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
    let seed =
        (l.w as u32).wrapping_mul(31) ^ (l.h as u32).wrapping_mul(17) ^ (l.index as u32 * 1013);
    let s = l.w.min(l.h) as f32;
    // keep the moon away from the widgets when they sit on the right
    let mirror = !l.widgets.is_empty() && l.widgets.iter().all(|w| w.1.x + w.1.w / 2 > l.w / 2);
    let flip = |x: f32| if mirror { 1.0 - x } else { x };
    match t.scene {
        Scene::Ridge => {
            art::sky(cv, full, 7.0, 22.0, seed);
            let horizon = if l.portrait { 0.62 } else { 0.56 };
            // stars first (mountains cover the lower ones)
            art::stars(cv, full, 0.55, seed as u64, None);
            let (mx, my) = if l.portrait {
                (flip(0.72), 0.16)
            } else {
                (flip(0.80), 0.20)
            };
            art::moon(
                cv,
                l.w as f32 * mx,
                l.h as f32 * my,
                s * 0.045,
                moon_age,
                seed,
                1.0,
            );
            art::mountains(cv, full, 6, seed, horizon, 42.0, 7.0);
        }
        Scene::Lunar => {
            art::sky(cv, full, 4.0, 6.0, seed);
            art::stars(cv, full, 0.35, seed as u64, None);
            let (cx, cy, r) = lunar_moon(l);
            art::lunar_atlas(cv, cx, cy, r, moon_age);
        }
        Scene::Starfield => {
            art::sky(cv, full, 3.0, 9.0, seed);
            art::haze(cv, full, seed, 0.22);
            art::stars(cv, full, 1.3, seed as u64, None);
            art::constellations(cv, full, seed as u64 ^ 0x55, 4, 0x2a2a2a);
        }
        Scene::Axis => art::scenes::axis(cv, l),
        Scene::Fold => art::scenes::fold(cv, l),
        Scene::Aurora => art::scenes::aurora(cv, l),
        Scene::Vesper
        | Scene::Liquid
        | Scene::Mercury
        | Scene::Tide
        | Scene::Veil
        | Scene::Liquid2
        | Scene::Reliquary
        | Scene::Nocturne => {
            let focus = (l.portrait
                && matches!(
                    t.scene,
                    Scene::Tide | Scene::Vesper | Scene::Veil | Scene::Reliquary | Scene::Nocturne
                ))
            .then(|| l.space_above());
            crate::plates::plate(cv, &format!("{}.jpg", t.name), focus);
            crate::plates::calm(cv, l, 0.92);
        }
        Scene::Mono => art::contours(cv, l),
    }
}

/// Where the lunar theme's moon sits: opposite the widgets.
pub fn lunar_moon(l: &MonitorLayout) -> (f32, f32, f32) {
    let mirror = !l.widgets.is_empty() && l.widgets.iter().all(|w| w.1.x + w.1.w / 2 > l.w / 2);
    let flip = |x: f32| if mirror { 1.0 - x } else { x };
    if l.portrait {
        let free = l.space_above();
        (
            l.w as f32 * 0.5,
            free * 0.49,
            (l.w as f32 * 0.31).min(free * 0.30),
        )
    } else {
        (
            l.w as f32 * flip(0.735),
            l.h as f32 * 0.49,
            l.h as f32 * 0.295,
        )
    }
}

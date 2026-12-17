//! Saved display modes: which screens are on, where they sit, their
//! orientation, resolution, refresh rate and HDR. Kept in `displays.toml`
//! next to the settings. Reading and switching the real layout is the
//! platform's job (`platform::display` on Windows).

use serde::{Deserialize, Serialize};

/// One screen in a mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Output {
    /// The monitor's device path: stays the same across reboots and ports.
    pub key: String,
    /// What Windows calls it ("ARZOPA", "Generic PnP Monitor", ...).
    pub name: String,
    pub enabled: bool,
    pub primary: bool,
    /// Top-left of the screen on the desktop, in pixels.
    pub x: i32,
    pub y: i32,
    /// The resolution as the screen is driven (landscape for most panels),
    /// before rotation.
    pub width: u32,
    pub height: u32,
    /// Clockwise degrees: 0, 90, 180 or 270.
    pub rotation: u32,
    /// Refresh rate in hertz, e.g. 59.95 or 165.
    pub hz: f32,
    pub hdr: bool,
}

impl Output {
    /// Width and height on the desktop, after rotation.
    pub fn size(&self) -> (i32, i32) {
        if self.rotation % 180 == 90 {
            (self.height as i32, self.width as i32)
        } else {
            (self.width as i32, self.height as i32)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    /// A colour tint over every screen while this mode is on (none: no tint).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<Tint>,
    #[serde(default, rename = "output")]
    pub outputs: Vec<Output>,
}

/// A colour wash over the screens, like Windows' Screen tint: each channel
/// is turned down towards the colour, by `strength` (0 none, 1 full).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tint {
    /// 0xRRGGBB.
    pub color: u32,
    pub strength: f32,
}

/// The tint colours offered, warmest first.
pub const TINTS: [(&str, u32); 6] = [("Amber", 0xffa040), ("Soft yellow", 0xffd27a), ("Red", 0xff5a4a), ("Rose", 0xff8fb0), ("Green", 0x8fe09a), ("Blue", 0x8fb8ff)];

impl Tint {
    /// Per-channel scale factors (r, g, b).
    pub fn gains(&self) -> [f32; 3] {
        let s = self.strength.clamp(0.0, 1.0);
        let c = [(self.color >> 16 & 255) as f32 / 255.0, (self.color >> 8 & 255) as f32 / 255.0, (self.color & 255) as f32 / 255.0];
        c.map(|v| 1.0 - s * (1.0 - v))
    }
}

/// What a monitor can do, remembered from when it was last on so a mode can
/// be edited while the screen is off.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub key: String,
    pub name: String,
    /// (width, height, refresh in millihertz), as the screen is driven.
    #[serde(default)]
    pub modes: Vec<(u32, u32, u32)>,
    #[serde(default)]
    pub hdr: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Displays {
    /// The tint IdleFrame has on now, put back when it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tint: Option<Tint>,
    #[serde(default, rename = "profile")]
    pub profiles: Vec<Profile>,
    #[serde(default, rename = "monitor")]
    pub known: Vec<Known>,
}

fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("displays.toml")
}

impl Displays {
    pub fn load() -> Displays {
        std::fs::read_to_string(path()).ok().and_then(|s| toml::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = std::fs::create_dir_all(crate::config::config_dir());
        if let Ok(s) = toml::to_string_pretty(self) {
            let tmp = path().with_extension("tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, path());
            }
        }
    }

    /// Remember what the screens that are on now can do.
    pub fn learn(&mut self, now: &[Known]) -> bool {
        let mut changed = false;
        for k in now {
            match self.known.iter_mut().find(|o| o.key == k.key) {
                Some(o) if o == k => {}
                Some(o) => {
                    *o = k.clone();
                    changed = true;
                }
                None => {
                    self.known.push(k.clone());
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn known(&self, key: &str) -> Option<&Known> {
        self.known.iter().find(|k| k.key == key)
    }

    /// The saved mode the screens are in right now, if any.
    pub fn matching(&self, now: &Profile) -> Option<usize> {
        self.profiles.iter().position(|p| same_layout(p, now))
    }
}

/// Same screens on, in the same places, the same way round, at the same
/// resolution and refresh (to the nearest hertz) and HDR.
pub fn same_layout(a: &Profile, b: &Profile) -> bool {
    let on = |p: &Profile| {
        let mut v: Vec<Output> = p.outputs.iter().filter(|o| o.enabled).cloned().collect();
        v.sort_by(|x, y| x.key.cmp(&y.key));
        v
    };
    if a.tint != b.tint {
        return false;
    }
    let (a, b) = (on(a), on(b));
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    // compare relative to the primary screen, which Windows keeps at (0, 0)
    let origin = |v: &[Output]| v.iter().find(|o| o.primary).map(|o| (o.x, o.y)).unwrap_or((0, 0));
    let (oa, ob) = (origin(&a), origin(&b));
    a.iter().zip(&b).all(|(x, y)| {
        x.key == y.key
            && x.primary == y.primary
            && x.x - oa.0 == y.x - ob.0
            && x.y - oa.1 == y.y - ob.1
            && x.width == y.width
            && x.height == y.height
            && x.rotation == y.rotation
            && (x.hz - y.hz).abs() < 0.6
            && x.hdr == y.hdr
    })
}

/// Put the primary screen at (0, 0) and close gaps and overlaps, the way
/// Windows would: every other screen is moved to touch the arrangement
/// along the side it is nearest to. Keeps each screen's offset along that
/// side (the vertical displacement of a screen beside the main one).
pub fn normalize(p: &mut Profile) {
    let Some(pi) = p.outputs.iter().position(|o| o.enabled && o.primary).or_else(|| p.outputs.iter().position(|o| o.enabled)) else {
        return;
    };
    for (i, o) in p.outputs.iter_mut().enumerate() {
        o.primary = i == pi;
    }
    let (px, py) = (p.outputs[pi].x, p.outputs[pi].y);
    for o in p.outputs.iter_mut() {
        o.x -= px;
        o.y -= py;
    }
    // snap each other screen to the ones placed so far, nearest first
    let mut placed = vec![pi];
    let mut order: Vec<usize> = (0..p.outputs.len()).filter(|&i| i != pi && p.outputs[i].enabled).collect();
    order.sort_by_key(|&i| {
        let o = &p.outputs[i];
        let (w, h) = o.size();
        (o.x + w / 2).abs() + (o.y + h / 2).abs()
    });
    for i in order {
        let (w, h) = p.outputs[i].size();
        let (x, y) = (p.outputs[i].x, p.outputs[i].y);
        let mut best: Option<(i64, i32, i32)> = None;
        for &j in &placed {
            let q = &p.outputs[j];
            let (qw, qh) = q.size();
            // candidate spots touching q on each side, keeping the offset
            // along that side but always sharing some edge
            let cy = y.clamp(q.y - h + 1, q.y + qh - 1);
            let cx = x.clamp(q.x - w + 1, q.x + qw - 1);
            for (nx, ny) in [(q.x - w, cy), (q.x + qw, cy), (cx, q.y - h), (cx, q.y + qh)] {
                let overlaps = placed.iter().any(|&k| {
                    let r = &p.outputs[k];
                    let (rw, rh) = r.size();
                    nx < r.x + rw && nx + w > r.x && ny < r.y + rh && ny + h > r.y
                });
                if overlaps {
                    continue;
                }
                let d = ((nx - x) as i64).pow(2) + ((ny - y) as i64).pow(2);
                if best.map_or(true, |b| d < b.0) {
                    best = Some((d, nx, ny));
                }
            }
        }
        if let Some((_, nx, ny)) = best {
            p.outputs[i].x = nx;
            p.outputs[i].y = ny;
        }
        placed.push(i);
    }
}

/// A short description, used to name a newly saved mode.
pub fn describe(p: &Profile) -> String {
    let on: Vec<&Output> = p.outputs.iter().filter(|o| o.enabled).collect();
    if on.len() == 1 {
        return format!("Only {}", short(&on[0].name));
    }
    let portrait = on.iter().filter(|o| o.rotation % 180 == 90).count();
    let hdr = if on.iter().any(|o| o.hdr) { ", HDR" } else { "" };
    match portrait {
        0 => format!("{} screens{hdr}", on.len()),
        _ => format!("{} screens, {portrait} portrait{hdr}", on.len()),
    }
}

pub fn short(name: &str) -> String {
    let n = name.trim();
    if n.is_empty() {
        "screen".into()
    } else {
        n.chars().take(18).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(key: &str, x: i32, y: i32, w: u32, h: u32, rot: u32, primary: bool) -> Output {
        Output { key: key.into(), name: key.into(), enabled: true, primary, x, y, width: w, height: h, rotation: rot, hz: 60.0, hdr: false }
    }

    #[test]
    fn normalize_keeps_offset_and_closes_gap() {
        // a portrait screen left of the main one, 300 px higher, with a gap
        let mut p = Profile { name: "t".into(), tint: None, outputs: vec![out("a", 100, 50, 1920, 1080, 0, true), out("b", -1200, -250, 1920, 1080, 90, false)] };
        normalize(&mut p);
        assert_eq!((p.outputs[0].x, p.outputs[0].y), (0, 0));
        assert_eq!((p.outputs[1].x, p.outputs[1].y), (-1080, -300));
    }

    #[test]
    fn same_layout_ignores_origin() {
        let a = Profile { name: "a".into(), tint: None, outputs: vec![out("a", 0, 0, 1920, 1080, 0, true), out("b", -1080, -300, 1920, 1080, 90, false)] };
        let mut b = a.clone();
        b.name = "b".into();
        assert!(same_layout(&a, &b));
        b.outputs[1].rotation = 0;
        assert!(!same_layout(&a, &b));
    }
}

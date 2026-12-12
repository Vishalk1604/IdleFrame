//! Text rendering: system fonts loaded lazily through ab_glyph (outlines are
//! parsed on demand, so a font costs roughly its file size in RAM), plus a small
//! coverage cache so a glyph is rasterised once per size.

use crate::canvas::Canvas;
use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont, VariableFont};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    /// Big numerals and the clock.
    Display,
    /// Small uppercase labels and figures.
    Mono,
}

struct Glyph {
    left: i32,
    top: i32,
    w: i32,
    h: i32,
    cov: Vec<u8>,
}

pub struct Fonts {
    display: FontVec,
    mono: FontVec,
    cache: HashMap<(Face, u16, u32), Option<Glyph>>,
}

fn load(paths: &[String], weight: Option<f32>) -> Option<FontVec> {
    for p in paths {
        if p.is_empty() {
            continue;
        }
        if let Ok(bytes) = std::fs::read(p) {
            if let Ok(mut f) = FontVec::try_from_vec(bytes) {
                if let Some(w) = weight {
                    f.set_variation(b"wght", w);
                }
                return Some(f);
            }
        }
    }
    None
}

#[cfg(windows)]
fn candidates(face: Face) -> Vec<String> {
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into()) + "\\Fonts\\";
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default() + "\\Microsoft\\Windows\\Fonts\\";
    let names: &[&str] = match face {
        Face::Display => &[
            "bahnschrift.ttf",
            "segoeuil.ttf",
            "segoeui.ttf",
            "arial.ttf",
        ],
        Face::Mono => &["CascadiaMono.ttf", "consola.ttf", "cour.ttf"],
    };
    let mut v = Vec::new();
    for n in names {
        v.push(format!("{local}{n}"));
        v.push(format!("{dir}{n}"));
    }
    v
}

#[cfg(not(windows))]
fn candidates(face: Face) -> Vec<String> {
    let mut v = Vec::new();
    // Ask fontconfig first: it knows what the user actually has installed.
    let queries: &[&str] = match face {
        Face::Display => &[
            "Inter:light",
            "Noto Sans:light",
            "DejaVu Sans:light",
            "sans-serif:light",
        ],
        Face::Mono => &[
            "JetBrains Mono",
            "Cascadia Mono",
            "DejaVu Sans Mono",
            "monospace",
        ],
    };
    for q in queries {
        if let Ok(out) = std::process::Command::new("fc-match")
            .args(["-f", "%{file}", q])
            .output()
        {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if s.ends_with(".ttf") || s.ends_with(".otf") {
                v.push(s);
            }
        }
    }
    let fixed: &[&str] = match face {
        Face::Display => &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/noto/NotoSans-Light.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Light.ttf",
        ],
        Face::Mono => &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
            "/usr/share/fonts/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/liberation/LiberationMono-Regular.ttf",
        ],
    };
    v.extend(fixed.iter().map(|s| s.to_string()));
    v
}

impl Fonts {
    pub fn load(display_override: &str, mono_override: &str) -> Result<Fonts, String> {
        let mut dp = vec![display_override.to_string()];
        dp.extend(candidates(Face::Display));
        let mut mp = vec![mono_override.to_string()];
        mp.extend(candidates(Face::Mono));
        let display = load(&dp, Some(300.0))
            .ok_or("no usable display font found (set fonts.display in config)")?;
        let mono =
            load(&mp, Some(350.0)).ok_or("no usable mono font found (set fonts.mono in config)")?;
        Ok(Fonts {
            display,
            mono,
            cache: HashMap::new(),
        })
    }

    fn font(&self, f: Face) -> &FontVec {
        match f {
            Face::Display => &self.display,
            Face::Mono => &self.mono,
        }
    }

    /// Drop cached glyphs (called when the layout, and so the sizes, change).
    pub fn clear_cache(&mut self) {
        self.cache.clear();
    }

    pub fn ascent(&self, f: Face, px: f32) -> f32 {
        self.font(f).as_scaled(PxScale::from(px)).ascent()
    }

    /// Height of a capital letter / digit, which is what we align numbers by.
    pub fn cap_height(&self, f: Face, px: f32) -> f32 {
        let font = self.font(f);
        let id = font.glyph_id('8');
        let g = id.with_scale(PxScale::from(px));
        match font.outline_glyph(g) {
            Some(o) => -o.px_bounds().min.y,
            None => px * 0.7,
        }
    }

    pub fn measure(&self, f: Face, px: f32, text: &str, tracking: f32) -> f32 {
        let font = self.font(f);
        let sf = font.as_scaled(PxScale::from(px));
        let mut w = 0.0;
        let mut prev: Option<GlyphId> = None;
        let mut n = 0;
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            if let Some(p) = prev {
                w += sf.kern(p, id);
            }
            w += sf.h_advance(id);
            prev = Some(id);
            n += 1;
        }
        if n > 1 {
            w += tracking * (n - 1) as f32;
        }
        w
    }

    /// Draw `text` with its baseline at `y`, starting at `x`. Returns the width.
    pub fn draw(
        &mut self,
        c: &mut Canvas,
        f: Face,
        px: f32,
        x: f32,
        y: f32,
        text: &str,
        color: u32,
        tracking: f32,
    ) -> f32 {
        self.draw_fill(c, f, px, x, y, text, tracking, &|_, _| color)
    }

    /// Like `draw`, with the colour of each pixel from `fill(x, y)`.
    pub fn draw_fill(
        &mut self,
        c: &mut Canvas,
        f: Face,
        px: f32,
        x: f32,
        y: f32,
        text: &str,
        tracking: f32,
        fill: &dyn Fn(i32, i32) -> u32,
    ) -> f32 {
        let key_px = (px * 4.0).round() as u32;
        let mut pen = x;
        let mut prev: Option<GlyphId> = None;
        let scale = PxScale::from(px);
        for ch in text.chars() {
            let (id, adv, kern) = {
                let font = self.font(f);
                let sf = font.as_scaled(scale);
                let id = font.glyph_id(ch);
                let kern = prev.map(|p| sf.kern(p, id)).unwrap_or(0.0);
                (id, sf.h_advance(id), kern)
            };
            pen += kern;
            let key = (f, id.0, key_px);
            if !self.cache.contains_key(&key) {
                let font = self.font(f);
                let g = font.outline_glyph(id.with_scale(scale)).map(|o| {
                    let b = o.px_bounds();
                    let w = b.width().ceil() as i32;
                    let h = b.height().ceil() as i32;
                    let mut cov = vec![0u8; (w * h).max(0) as usize];
                    o.draw(|gx, gy, v| {
                        let i = (gy as i32 * w + gx as i32) as usize;
                        if i < cov.len() {
                            cov[i] = (v.clamp(0.0, 1.0) * 255.0) as u8;
                        }
                    });
                    Glyph {
                        left: b.min.x.floor() as i32,
                        top: b.min.y.floor() as i32,
                        w,
                        h,
                        cov,
                    }
                });
                self.cache.insert(key, g);
            }
            if let Some(Some(g)) = self.cache.get(&key) {
                let ox = pen.round() as i32 + g.left;
                let oy = y.round() as i32 + g.top;
                for gy in 0..g.h {
                    for gx in 0..g.w {
                        let a = g.cov[(gy * g.w + gx) as usize] as u32;
                        if a > 0 {
                            c.blend(ox + gx, oy + gy, fill(ox + gx, oy + gy), a);
                        }
                    }
                }
            }
            pen += adv + tracking;
            prev = Some(id);
        }
        pen - x - if text.is_empty() { 0.0 } else { tracking }
    }

    pub fn draw_right(
        &mut self,
        c: &mut Canvas,
        f: Face,
        px: f32,
        right: f32,
        y: f32,
        text: &str,
        color: u32,
        tracking: f32,
    ) -> f32 {
        let w = self.measure(f, px, text, tracking);
        self.draw(c, f, px, right - w, y, text, color, tracking);
        w
    }

    pub fn draw_center(
        &mut self,
        c: &mut Canvas,
        f: Face,
        px: f32,
        cx: f32,
        y: f32,
        text: &str,
        color: u32,
        tracking: f32,
    ) -> f32 {
        let w = self.measure(f, px, text, tracking);
        self.draw(c, f, px, cx - w / 2.0, y, text, color, tracking);
        w
    }
}

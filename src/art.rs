//! Procedural artwork, all grayscale and generated on the fly: starfields,
//! layered mountain ridges, a moon lit for tonight's real phase, a ringed
//! planet, and user images for cards. Everything here is drawn once per
//! layout, never per tick.

pub mod scenes;
use crate::canvas::{mix, Canvas, Rect};
use std::f32::consts::PI;

pub fn gray(v: f32) -> u32 {
    let g = v.clamp(0.0, 255.0) as u32;
    g << 16 | g << 8 | g
}

// ------------------------------------------------------------------ noise

#[inline]
fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263) ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xFF_FFFF) as f32 / 16_777_215.0
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

pub fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (tx, ty) = (smooth(x - xi as f32), smooth(y - yi as f32));
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    let top = a + (b - a) * tx;
    let bot = c + (d - c) * tx;
    top + (bot - top) * ty
}

pub fn fbm(x: f32, y: f32, seed: u32, oct: u32) -> f32 {
    let (mut sum, mut amp, mut f, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..oct {
        sum += amp * vnoise(x * f, y * f, seed.wrapping_add(o * 101));
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / norm
}

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

// ------------------------------------------------------------------ sky

/// Vertical gradient between two gray levels, with a little dithering so
/// the bands don't show.
pub fn sky(cv: &mut Canvas, r: Rect, top: f32, bottom: f32, seed: u32) {
    for y in r.y..r.bottom() {
        let t = (y - r.y) as f32 / r.h.max(1) as f32;
        let base = top + (bottom - top) * t;
        for x in r.x..r.right() {
            let d = hash(x, y, seed) - 0.5;
            cv.blend(x, y, gray(base + d * 1.6), 255);
        }
    }
}

pub fn stars(cv: &mut Canvas, r: Rect, density: f32, seed: u64, max_y: Option<&dyn Fn(i32) -> i32>) {
    let mut rng = Rng::new(seed);
    let n = (r.w as f32 * r.h as f32 / 1000.0 * density) as usize;
    for _ in 0..n {
        let x = r.x + (rng.f() * r.w as f32) as i32;
        let y = r.y + (rng.f() * r.h as f32) as i32;
        if let Some(f) = max_y {
            if y >= f(x) {
                continue;
            }
        }
        let p = rng.f();
        let b = if p > 0.985 {
            rng.range(170.0, 235.0)
        } else if p > 0.9 {
            rng.range(90.0, 150.0)
        } else {
            rng.range(35.0, 85.0)
        };
        let c = gray(b);
        cv.blend(x, y, c, 255);
        if b > 160.0 {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                cv.blend(x + dx, y + dy, c, 90);
            }
        }
    }
}

/// A faint diagonal band of haze, like a far-away galaxy arm.
pub fn haze(cv: &mut Canvas, r: Rect, seed: u32, strength: f32) {
    let (w, h) = (r.w as f32, r.h as f32);
    for y in (r.y..r.bottom()).step_by(1) {
        for x in r.x..r.right() {
            let u = (x - r.x) as f32 / w;
            let v = (y - r.y) as f32 / h;
            let d = (v - (0.85 - u * 0.7)).abs();
            let band = (1.0 - d / 0.22).max(0.0);
            if band <= 0.0 {
                continue;
            }
            let n = fbm(u * 6.0, v * 6.0, seed, 4);
            let a = (band * band * n * strength * 255.0) as u32;
            if a > 0 {
                cv.blend(x, y, 0x303030, a.min(255));
            }
        }
    }
}

/// Connect a few nearby bright points with hairlines.
pub fn constellations(cv: &mut Canvas, r: Rect, seed: u64, count: usize, color: u32) -> Vec<(f32, f32)> {
    let mut rng = Rng::new(seed);
    let mut all = Vec::new();
    for _ in 0..count {
        let cx = r.x as f32 + rng.range(0.08, 0.92) * r.w as f32;
        let cy = r.y as f32 + rng.range(0.08, 0.92) * r.h as f32;
        let n = 4 + (rng.next() % 4) as usize;
        let spread = r.w.min(r.h) as f32 * rng.range(0.06, 0.12);
        let mut pts = vec![(cx, cy)];
        for _ in 1..n {
            let (px, py) = pts[pts.len() - 1];
            let a = rng.range(0.0, 2.0 * PI);
            let d = spread * rng.range(0.4, 1.0);
            pts.push((px + a.cos() * d, py + a.sin() * d * 0.7));
        }
        for i in 1..pts.len() {
            cv.line_aa(pts[i - 1].0, pts[i - 1].1, pts[i].0, pts[i].1, color);
        }
        for p in &pts {
            let (x, y) = (p.0 as i32, p.1 as i32);
            cv.fill(Rect::new(x - 1, y - 1, 3, 3), 0xb4b4b4);
            for (dx, dy) in [(2, 0), (-2, 0), (0, 2), (0, -2)] {
                cv.blend(x + dx, y + dy, 0x808080, 120);
            }
        }
        all.extend(pts);
    }
    all
}

// ------------------------------------------------------------------ mountains

/// Layered ridges, far (lighter, hazier) to near (almost black).
/// Returns the y of the farthest ridge for each x, so stars can stop there.
pub fn mountains(cv: &mut Canvas, r: Rect, layers: usize, seed: u32, horizon: f32, far: f32, near: f32) -> Vec<i32> {
    let mut skyline = vec![r.bottom(); r.w as usize];
    let h = r.h as f32;
    for li in 0..layers {
        let t = li as f32 / (layers - 1).max(1) as f32;
        let color = far + (near - far) * t;
        let base = r.y as f32 + h * (horizon + t * (0.92 - horizon) * 0.62);
        let amp = h * (0.23 - t * 0.07);
        let scale = r.w as f32 / (2.2 + li as f32 * 0.9);
        let s = seed.wrapping_add(li as u32 * 7919);
        for xi in 0..r.w {
            let x = xi as f32 / scale;
            // sharp ridges: folded noise, plus a slow swell
            let n = fbm(x, li as f32 * 3.1, s, 6);
            let ridge = 1.0 - (2.0 * n - 1.0).abs();
            let swell = vnoise(x * 0.35, 9.0, s ^ 0xABCD);
            let top = base - amp * (0.55 * ridge * ridge + 0.6 * swell);
            let ty = top.floor() as i32;
            if li == 0 {
                skyline[xi as usize] = ty;
            }
            let px = r.x + xi;
            // fill with a short mist gradient below the ridge line
            for y in (ty + 1).max(r.y)..r.bottom() {
                let d = (y - ty) as f32 / (h * 0.18);
                let mist = (1.0 - d).max(0.0) * 11.0;
                cv.blend(px, y, gray(color + mist), 255);
            }
            // faint rim light on the ridge
            cv.blend(px, ty, gray(color + 14.0), ((1. - top.fract()) * 255.) as u32);
            cv.blend(px, ty + 1, gray(color + 16.), (top.fract() * 150.) as u32);
        }
    }
    skyline
}

// ------------------------------------------------------------------ moon

/// Fraction of the synodic month elapsed (0 = new, 0.5 = full).
pub fn moon_age(unix_secs: i64) -> f32 {
    let jd = unix_secs as f64 / 86400.0 + 2_440_587.5;
    let syn = 29.530_588_853;
    let a = ((jd - 2_451_550.1) / syn).rem_euclid(1.0);
    a as f32
}

pub fn moon_phase_name(age: f32) -> &'static str {
    let i = ((age * 8.0 + 0.5).floor() as i32).rem_euclid(8);
    ["NEW MOON", "WAXING CRESCENT", "FIRST QUARTER", "WAXING GIBBOUS", "FULL MOON", "WANING GIBBOUS", "LAST QUARTER", "WANING CRESCENT"]
        [i as usize]
}

pub fn moon_illumination(age: f32) -> f32 {
    (1.0 - (2.0 * PI * age).cos()) / 2.0
}

/// A sphere lit for the given phase, with maria, craters, limb darkening,
/// earthshine and a soft halo.
pub fn moon(cv: &mut Canvas, cx: f32, cy: f32, r: f32, age: f32, seed: u32, brightness: f32) {
    let th = 2.0 * PI * age;
    let (sx, sz) = (th.sin(), -th.cos());
    let mut rng = Rng::new(seed as u64 * 31 + 7);
    let craters: Vec<(f32, f32, f32)> = (0..70)
        .map(|_| {
            let a = rng.range(0.0, 2.0 * PI);
            let d = rng.f().sqrt() * 0.95;
            let rad = rng.range(0.015, 0.09) * if rng.f() > 0.9 { 2.0 } else { 1.0 };
            (a.cos() * d, a.sin() * d, rad)
        })
        .collect();
    // halo
    let hr = r * 1.9;
    let lit = moon_illumination(age);
    for y in (cy - hr) as i32..=(cy + hr) as i32 {
        for x in (cx - hr) as i32..=(cx + hr) as i32 {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / r;
            if d > 1.0 && d < 1.9 {
                let a = ((1.9 - d) / 0.9).powi(3) * 28.0 * lit * brightness;
                cv.blend(x, y, 0x9a9a9a, a as u32);
            }
        }
    }
    for y in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
        for x in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
            let dx = (x as f32 + 0.5 - cx) / r;
            let dy = (y as f32 + 0.5 - cy) / r;
            let d2 = dx * dx + dy * dy;
            if d2 > 1.0 + 2.0 / r {
                continue;
            }
            let edge = ((1.0 - d2.sqrt()) * r + 0.5).clamp(0.0, 1.0);
            let z = (1.0 - d2.min(1.0)).sqrt();
            let mut albedo = 0.62;
            let m = fbm(dx * 1.6 + 3.0, dy * 1.6 + 5.0, seed, 5);
            if m > 0.52 {
                albedo -= ((m - 0.52) * 2.6).min(0.26);
            }
            albedo += (fbm(dx * 9.0, dy * 9.0, seed ^ 77, 3) - 0.5) * 0.12;
            let mut shade_n = 0.0;
            for &(ccx, ccy, cr) in &craters {
                let ex = dx - ccx;
                let ey = dy - ccy;
                let dd = (ex * ex + ey * ey).sqrt() / cr;
                if dd < 1.25 {
                    if dd < 0.85 {
                        albedo -= 0.05;
                        // inner wall: lit on the side facing away from the sun
                        shade_n += -ex / cr * 0.35 * sx.signum();
                    } else {
                        albedo += 0.06 * (1.25 - dd) / 0.4;
                    }
                }
            }
            let l = (dx * sx + z * sz + shade_n * 0.15).max(0.0);
            let lambert = smooth((l * 3.0).min(1.0)) * 0.75 + l * 0.25;
            let limb = 0.55 + 0.45 * z;
            let v = (albedo * lambert * limb + 0.055 * albedo) * 255.0 * brightness;
            cv.blend(x, y, gray(v), (edge * 255.0) as u32);
        }
    }
}

// ------------------------------------------------------------------ planet

pub fn planet(cv: &mut Canvas, cx: f32, cy: f32, r: f32, seed: u32) {
    let tilt: f32 = -0.32;
    let (ct, st) = (tilt.cos(), tilt.sin());
    let ring = |cv: &mut Canvas, front: bool| {
        // Inverse-project each pixel into the tilted ring plane. A fixed
        // count of points leaves gaps on large displays.
        let reach = (2.25 * r).ceil() as i32;
        for j in cy as i32 - reach..=cy as i32 + reach {
            for i in cx as i32 - reach..=cx as i32 + reach {
                let (x, y) = (i as f32 + 0.5 - cx, j as f32 + 0.5 - cy);
                let (u, v) = (x * ct + y * st, (y * ct - x * st) / 0.26);
                if (v > 0.) != front {
                    continue;
                }
                let d = (u * u + v * v).sqrt();
                let band = ((d / r - 1.45) / 0.055).round();
                if !(0.0..=13.0).contains(&band) {
                    continue;
                }
                let delta = (d - r * (1.45 + band * 0.055)).abs();
                let grad = (u * u + (v / 0.26).powi(2)).sqrt() / d;
                let coverage = ((r * 0.024 - delta) / grad + 0.5).clamp(0., 1.);
                let g = 70. + 50. * vnoise(band * 1.7, 0., seed);
                let alpha = if band == 6. || band == 7. { 28. } else { 150. };
                cv.blend(i, j, gray(g), (coverage * alpha) as u32);
            }
        }
    };
    ring(cv, false);
    for y in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
        for x in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
            let dx = (x as f32 + 0.5 - cx) / r;
            let dy = (y as f32 + 0.5 - cy) / r;
            let d2 = dx * dx + dy * dy;
            if d2 > 1.0 + 2.0 / r {
                continue;
            }
            let edge = ((1.0 - d2.sqrt()) * r + 0.5).clamp(0.0, 1.0);
            let z = (1.0 - d2.min(1.)).sqrt();
            // bands follow the tilted latitude
            let lat = -dx * st + dy * ct;
            let band = fbm(lat * 7.0, dx * 0.6, seed, 4);
            let albedo = 0.35 + band * 0.35;
            let l = (dx * -0.75 + dy * -0.2 + z * 0.62).max(0.0);
            let v = albedo * (0.06 + l) * 205.0;
            cv.blend(x, y, gray(v), (edge * 255.0) as u32);
        }
    }
    ring(cv, true);
}

// ------------------------------------------------------------------ images

pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
}

/// Load a PNG/JPEG, fit it into (w, h) by centre-cropping, optionally in
/// grayscale and darkened so it sits in a black theme.
pub fn load_card_image(path: &std::path::Path, w: u32, h: u32, grayscale: bool) -> Option<Image> {
    let img = image::open(path).ok()?.to_rgb8();
    let (iw, ih) = img.dimensions();
    if iw == 0 || ih == 0 || w == 0 || h == 0 {
        return None;
    }
    let s = (w as f32 / iw as f32).max(h as f32 / ih as f32);
    let ox = (iw as f32 * s - w as f32) / 2.0;
    let oy = (ih as f32 * s - h as f32) / 2.0;
    let mut px = vec![0u32; (w * h) as usize];
    // box-filter downscale
    let k = (1.0 / s).max(1.0);
    for y in 0..h {
        for x in 0..w {
            let sx0 = (x as f32 + ox) / s;
            let sy0 = (y as f32 + oy) / s;
            let (mut r, mut g, mut b, mut n) = (0f32, 0f32, 0f32, 0f32);
            let steps = (k.ceil() as u32).min(6);
            for j in 0..steps {
                for i in 0..steps {
                    let ix = ((sx0 + i as f32 * k / steps as f32) as u32).min(iw - 1);
                    let iy = ((sy0 + j as f32 * k / steps as f32) as u32).min(ih - 1);
                    let p = img.get_pixel(ix, iy);
                    r += p[0] as f32;
                    g += p[1] as f32;
                    b += p[2] as f32;
                    n += 1.0;
                }
            }
            let (r, g, b) = (r / n, g / n, b / n);
            let c = if grayscale {
                let l = (0.299 * r + 0.587 * g + 0.114 * b) * 0.8;
                gray(l)
            } else {
                ((r * 0.85) as u32) << 16 | ((g * 0.85) as u32) << 8 | (b * 0.85) as u32
            };
            px[(y * w + x) as usize] = c;
        }
    }
    Some(Image { w, h, px })
}

pub fn blit_image(cv: &mut Canvas, img: &Image, x: i32, y: i32) {
    for j in 0..img.h as i32 {
        for i in 0..img.w as i32 {
            cv.blend(x + i, y + j, img.px[(j as u32 * img.w + i as u32) as usize], 255);
        }
    }
}

/// Darken towards the bottom of a rect (for captions over art).
pub fn vignette_bottom(cv: &mut Canvas, r: Rect, strength: f32) {
    for y in r.y..r.bottom() {
        let t = ((y - r.y) as f32 / r.h as f32 - 0.55).max(0.0) / 0.45;
        let a = (t * t * strength * 255.0) as u32;
        if a > 0 {
            for x in r.x..r.right() {
                cv.blend(x, y, 0x050505, a.min(255));
            }
        }
    }
}

#[allow(dead_code)]
pub fn darken(c: u32, a: u32) -> u32 {
    mix(c, 0, a)
}

/// A fixed relief map so the same basins catch the light as the month progresses.
/// Index small craters into cells, keeping work per pixel independent of their count.
pub fn lunar_atlas(cv: &mut Canvas, cx: f32, cy: f32, r: f32, age: f32) {
    let mut rng = Rng::new(646);
    let cell = |x: f32| ((x + 1.) * 24.).clamp(0., 47.) as usize;
    let mut cells = vec![Vec::new(); 48 * 48];
    for i in 0..2600 {
        let a = rng.f() * 2. * PI;
        let d = rng.f().sqrt();
        let (x, y) = (a.cos() * d, a.sin() * d);
        let radius = 0.0015 + 0.049 * (1. + i as f32 / 12.).powf(-0.64);
        let span = radius * 1.5;
        for row in cell(y - span)..=cell(y + span) {
            for col in cell(x - span)..=cell(x + span) {
                cells[row * 48 + col].push((x, y, radius));
            }
        }
    }
    let (sin_phase, cos_phase) = (age * 2. * PI).sin_cos();
    // Tilt the terminator while preserving the illuminated fraction.
    let (sx, sy, sz) = (sin_phase * 0.96, -sin_phase * 0.28, -cos_phase);
    let width = cv.w as usize;
    crate::rt::par_rows(&mut cv.px, width, |first, rows| {
        for (j, row) in rows.chunks_mut(width).enumerate() {
            let y = ((first + j) as f32 + 0.5 - cy) / r;
            if y.abs() > 1.6 {
                continue;
            }
            for (i, pix) in row.iter_mut().enumerate() {
                let x = (i as f32 + 0.5 - cx) / r;
                let d = (x * x + y * y).sqrt();
                if d > 1.6 {
                    continue;
                }
                let glow = (-9. * (d - 1.).max(0.)).exp() * (14. + 13. * sx * x - 6. * sz);
                *pix = mix(*pix, 0xd6dbe1, glow.max(0.) as u32);
                let edge = ((1. - d) * r + 0.5).clamp(0., 1.);
                if edge <= 0. {
                    continue;
                }
                let z = (1. - d * d).max(0.).sqrt();
                // Stereographic coordinates foreshorten the craters at the limb.
                // Build an orthonormal tangent frame at each point on the sphere.
                let inv = 1. / (1. + z);
                let (u, v) = (x * inv, y * inv);
                let solar = x * sx + y * sy + z * sz;
                let q = sz + (x * sx + y * sy) * inv;
                let (tx, ty) = (sx - x * q, sy - y * q);
                let rock = fbm(u * 8. + 9., v * 8., 718, 7);
                let maria = smooth(((fbm(u * 4.1 + rock * 0.82, v * 4.1, 892, 6) - 0.45) * 9.).clamp(0., 1.));
                let mut albedo = 0.89 - 0.31 * maria + 0.58 * (rock - 0.5);
                let relief = |a: f32, b: f32| fbm(a * 45., b * 45., 38, 5);
                let rough = 1.45 - 0.83 * maria;
                let mut du = (relief(u - 0.001, v) - relief(u + 0.001, v)) * rough;
                let mut dv = (relief(u, v - 0.001) - relief(u, v + 0.001)) * rough;
                let mut shadow = 1f32;
                for &(px, py, size) in &cells[cell(v) * 48 + cell(u)] {
                    let dx = (u - px) / size;
                    let dy = (v - py) / size;
                    let dist = (dx * dx + dy * dy).sqrt() + (rock - 0.5) * 0.21;
                    if dist > 1.5 {
                        continue;
                    }
                    let rim = (-((dist - 1.) * 6.).powi(2)).exp();
                    let bowl = smooth(((1. - dist) * 3.).clamp(0., 1.));
                    albedo += 0.13 * rim - 0.075 * bowl;
                    let slope = 0.4 * rim - 0.69 * bowl;
                    du += dx * slope;
                    dv += dy * slope;
                    // Occlusion by the sunward crater wall is strongest at sunrise.
                    let blocker = (1. + dx * tx + dy * ty) * 0.21;
                    shadow *= 1. - 0.82 * bowl * (1. - crate::rt::smooth(blocker - 0.08, blocker + 0.08, solar));
                }
                let lambert = (solar + du * tx + dv * ty) / (1. + du * du + dv * dv).sqrt();
                let sun = lambert.max(0.).powf(0.65) * crate::rt::smooth(-0.075, 0.085, solar) * shadow;
                let earth = 8. + 19. * z * (1. - sun);
                let value = albedo * (earth + 237. * sun) * (0.48 + 0.52 * z.sqrt())
                    + 17. * d.powi(64) * (solar + 0.4).max(0.)
                    + (hash(i as i32, (first + j) as i32, 91) - 0.5) * (3. + 17. * sun);
                *pix = mix(*pix, gray(value), (edge * 255.) as u32);
            }
        }
    });
    for (scale, lum) in [(1.055, 52.), (1.23, 70.), (1.27, 31.), (1.44, 29.)] {
        cv.ring(cx, cy, r * scale, (r / 430.).max(1.), 1., gray(lum));
    }
    for i in 0..360 {
        let a = i as f32 * PI / 180.;
        let (s, c) = a.sin_cos();
        let len = if i % 30 == 0 {
            0.063
        } else if i % 5 == 0 {
            0.032
        } else {
            0.012
        };
        let at = |k| (cx + r * s * k, cy - r * c * k);
        let (x, y) = at(1.23);
        let (xx, yy) = at(1.23 - len);
        cv.line_aa(x, y, xx, yy, if i % 5 == 0 { 0x858585 } else { 0x484848 });
    }
    // The phase marker moves one turn per synodic month.
    let (s, c) = (age * 2. * PI).sin_cos();
    let (x, y) = (cx + r * s * 1.23, cy - r * c * 1.23);
    cv.ring(x, y, r * 0.018, r * 0.036, 1., 0x101010);
    cv.ring(x, y, r * 0.014, r * 0.012, 1., 0xf6f6f6);
}

/// A stack of distorted ellipses. Draw the far side first, hiding lines
/// behind each nearer section to give the paper-thin ribs depth.
pub fn contours(cv: &mut Canvas, l: &crate::layout::MonitorLayout) {
    let (w, h) = (cv.w as f32, cv.h as f32);
    let right = l.widgets.iter().filter(|(_, r)| r.x + r.w / 2 > l.w / 2).count() > l.widgets.len() / 2;
    let cx = w * if l.portrait {
        0.5
    } else if right {
        0.255
    } else {
        0.745
    };
    let free = l.space_above();
    let cy = if l.portrait { free * 0.5 } else { h * 0.49 };
    let size = if l.portrait { free.min(w) * 0.38 } else { w.min(h) * 0.36 };
    cv.fill(cv.bounds(), 0x080808);
    let step = (size / 16.).max(6.).round() as usize;
    for y in (step / 2..l.h as usize).step_by(step) {
        for x in (step / 2..l.w as usize).step_by(step) {
            cv.cross(x as i32, y as i32, (size / 380.).round() as i32, 0x202020);
        }
    }
    let mut ribs: Vec<_> = (0..176)
        .map(|i| {
            let a = i as f32 * 2. * PI / 176.;
            (a, 0.68 * a.sin() + 0.21 * (3. * a).cos())
        })
        .collect();
    ribs.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut pts = Vec::new();
    for (a, z) in ribs {
        let (s, c) = a.sin_cos();
        let twist = 2.5 * a;
        let (st, ct) = twist.sin_cos();
        pts.clear();
        for j in 0..192 {
            let (q, p) = (j as f32 * 2. * PI / 192.).sin_cos();
            let dr = 0.37 * p * ct - 0.17 * q * st;
            let dz = 0.37 * p * st + 0.17 * q * ct;
            let rr = 0.71 + dr + 0.06 * (3. * a).cos();
            let x = rr * c;
            let y = rr * s * 0.65 + 0.76 * (dz + 0.16 * (3. * a).sin());
            pts.push((cx + size * (0.88 * x + 0.47 * y), cy + size * (0.88 * y - 0.47 * x)));
        }
        cv.fill_poly(&pts, 0x0a0a0a, 255);
        let light = 0.5 + 0.5 * (3. * a + 1.).cos();
        let col = gray(75. + 42. * z + 88. * light);
        cv.loop_aa(&pts, (size / 410.).max(1.), col);
    }
}

//! Liquid silver: ribbons of mercury flowing over the whole screen, in deep
//! black, standing in a black pool that mirrors them.
//!
//! The flow is a domain-warped noise field; the silver runs along its
//! contour lines as round tubes whose radius swells and thins, so where the
//! lines crowd together the tubes merge into sheets and where they spread
//! out there is only black. Each pixel takes four samples; each sample gets
//! an exact surface normal, a Fresnel silver reflection of the studio and a
//! filmic tone curve. Droplets sit around the flow. The bottom of the screen
//! is a pool: a rippled, darkened mirror of everything above it.
//!
//! Like the chrome, it is drawn once per layout and cached on disk.

use crate::canvas::{Canvas, Rect};
use crate::rt::{self, smooth, v3, Env, V3};

/// Smooth (C2) gradient noise, so reflections don't kink on the lattice.
#[inline]
fn hash(x: i32, y: i32, s: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ s.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}

#[inline]
fn grad(x: i32, y: i32, s: u32, fx: f32, fy: f32) -> f32 {
    let a = (hash(x, y, s) & 0xffff) as f32 * (std::f32::consts::TAU / 65536.0);
    a.cos() * fx + a.sin() * fy
}

#[inline]
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn noise(x: f32, y: f32, s: u32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (xi, yi) = (xi as i32, yi as i32);
    let (u, v) = (fade(fx), fade(fy));
    let a = grad(xi, yi, s, fx, fy);
    let b = grad(xi + 1, yi, s, fx - 1.0, fy);
    let c = grad(xi, yi + 1, s, fx, fy - 1.0);
    let d = grad(xi + 1, yi + 1, s, fx - 1.0, fy - 1.0);
    let top = a + (b - a) * u;
    let bot = c + (d - c) * u;
    (top + (bot - top) * v) * 1.4
}

fn fbm(x: f32, y: f32, s: u32, oct: u32) -> f32 {
    let (mut sum, mut amp, mut f) = (0.0, 0.5, 1.0);
    // each octave turned a little, so the lattice never lines up
    let (c, sn) = (0.8f32, 0.6f32);
    let (mut px, mut py) = (x, y);
    for o in 0..oct {
        sum += amp * noise(px * f, py * f, s.wrapping_add(o * 7919));
        let (nx, ny) = (c * px - sn * py, sn * px + c * py);
        px = nx;
        py = ny;
        amp *= 0.5;
        f *= 2.0;
    }
    sum
}

/// The flow field at a point (screen heights as units).
struct Flow {
    seed: u32,
    /// Contour lines per unit of field.
    k: f32,
    /// Which way the streams run across.
    dir: (f32, f32),
}

impl Flow {
    #[inline]
    fn at(&self, x: f32, y: f32) -> f32 {
        let s = self.seed;
        // warp the plane twice (after Inigo Quilez), then read the field
        let qx = fbm(x, y, s, 2);
        let qy = fbm(x + 5.2, y + 1.3, s ^ 0x51, 2);
        let rx = fbm(x + 1.3 * qx + 1.7, y + 1.3 * qy + 9.2, s ^ 0xa3, 2);
        let ry = fbm(x + 1.3 * qx + 8.3, y + 1.3 * qy + 2.8, s ^ 0xf7, 2);
        // a slow drift across the screen, so the silver runs in streams
        // instead of pooling in flat puddles
        let drift = (x * self.dir.0 + y * self.dir.1) * 0.9;
        (fbm(x + 1.2 * rx, y + 1.2 * ry, s ^ 0x3c, 3) + drift) * self.k
    }
}

struct Drop {
    x: f32,
    y: f32,
    r: f32,
}

/// Where the pool's surface is, given the widgets: just above the row of
/// widgets standing on it, or a fixed line when there is none.
pub fn horizon(l: &crate::layout::MonitorLayout) -> f32 {
    let h = l.h as f32;
    let low: Vec<_> = l.widgets.iter().filter(|(_, r)| r.y as f32 > h * 0.55).collect();
    let y = low.iter().map(|(_, r)| r.y as f32).fold(f32::MAX, f32::min);
    if y == f32::MAX {
        h * if l.portrait { 0.80 } else { 0.74 }
    } else {
        (y - 36.0 * l.u).clamp(h * 0.55, h * 0.84)
    }
}

pub fn draw(cv: &mut Canvas, l: &crate::layout::MonitorLayout, seed: u32) {
    let (w, h) = (l.w as usize, l.h as usize);
    let hf = l.h as f32;
    let yh = horizon(l).round() as usize;
    let a = crate::art::Rng::new(seed as u64 ^ 0xf10).range(0.35, 1.2) * if seed & 1 == 0 { 1.0 } else { -1.0 };
    let flow = Flow { seed, k: 5.5, dir: (a.sin(), a.cos()) };
    // field units per pixel
    let unit = 1.0 / hf * 0.85;
    let base_r = hf * 0.021;
    let env = Env { sky: 0.07, turn: 0.15, tilt: 0.34 };
    // keep the silver away from text
    let pad = 26.0 * l.u;
    let feather = 90.0 * l.u;
    let keep: Vec<Rect> = l.widgets.iter().filter(|(_, r)| (r.y as usize) < yh).map(|(_, r)| *r).collect();
    let clear = |x: f32, y: f32| -> f32 {
        let mut m = 1.0f32;
        for r in &keep {
            let dx = (r.x as f32 - x).max(x - r.right() as f32).max(0.0);
            let dy = (r.y as f32 - y).max(y - r.bottom() as f32).max(0.0);
            m = m.min(smooth(pad, pad + feather, dx.hypot(dy)));
        }
        m
    };
    // droplets, kept off the text
    let mut rng = crate::art::Rng::new(seed as u64 ^ 0xd1_0b);
    let mut drops = Vec::new();
    let want = ((w * yh) as f32 / 60_000.0) as usize;
    let mut tries = 0;
    while drops.len() < want && tries < want * 20 {
        tries += 1;
        let (x, y) = (rng.range(0.0, w as f32), rng.range(0.0, yh as f32 - base_r * 2.0));
        let r = base_r * rng.range(0.12, 0.55).powf(1.6) * 1.6;
        if clear(x, y) < 1.0 {
            continue;
        }
        drops.push(Drop { x, y, r });
    }
    // droplets looked up by row band
    let band = 8usize;
    let mut by_band: Vec<Vec<usize>> = vec![Vec::new(); h.div_ceil(band) + 1];
    for (i, d) in drops.iter().enumerate() {
        let b0 = ((d.y - d.r - 1.0).max(0.0) as usize) / band;
        let b1 = ((d.y + d.r + 1.0).max(0.0) as usize) / band;
        for b in b0..=b1.min(by_band.len() - 1) {
            by_band[b].push(i);
        }
    }

    // 16 samples a pixel on a tent filter
    let n = rt::samples(16);
    let ss: Vec<(f32, f32)> = (0..n).map(rt::tent).collect();
    // what a sample sees: tone-mapped colour and raw luminance, or None for black
    let sample = |x: f32, y: f32, v: f32, gx: f32, gy: f32, rad: f32, b: usize| -> Option<(V3, f32)> {
        // the nearest drop above the tube, if any
        let mut best: Option<(f32, V3)> = None;
        for &i in &by_band[b.min(by_band.len() - 1)] {
            let d = &drops[i];
            let (dx, dy) = (x - d.x, y - d.y);
            let q = d.r * d.r - dx * dx - dy * dy;
            if q > 0.0 {
                let z = q.sqrt();
                if best.map_or(true, |b| z > b.0) {
                    best = Some((z, v3(dx, dy, z).norm()));
                }
            }
        }
        // the tube along the nearest contour line
        let g = gx.hypot(gy).max(1e-6);
        let s = v - v.round();
        let d = s.abs() / g;
        let mut tube = None;
        if d < rad {
            let z = (rad * rad - d * d).sqrt();
            // surface slope: the profile falls away from the line
            let k = s.signum() * d / z.max(rad * 0.05);
            let n = v3(k * gx / g, k * gy / g, 1.0).norm();
            tube = Some((z, n));
        }
        let (n, crease) = match (tube, best) {
            (Some(t), Some(b)) => {
                if b.0 + rad * 0.2 > t.0 {
                    (b.1, 1.0)
                } else {
                    (t.1, 1.0)
                }
            }
            (Some(t), None) => {
                // the valley where two neighbouring tubes meet
                let mid = (0.5 - s.abs()) / g;
                // and where the field goes flat the silver spreads into a
                // still, dark puddle
                let flat = smooth(0.0, 1.0, g * rad * 3.0);
                (t.1, (0.35 + 0.65 * smooth(0.0, rad * 0.35, mid)) * (0.3 + 0.7 * flat))
            }
            (None, Some(b)) => (b.1, 1.0),
            (None, None) => return None,
        };
        let r = v3(2.0 * n.z * n.x, 2.0 * n.z * n.y, 2.0 * n.z * n.z - 1.0);
        let f = rt::silver(n.z);
        let e = env.at(r);
        let c = v3(e.x * f.x * crease, e.y * f.y * crease, e.z * f.z * crease);
        Some((rt::aces(c, 1.1), 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z))
    };

    let mut out = vec![(0u32, 0.0f32, 0.0f32); w * yh];
    rt::par_rows(&mut out, w, |row0, rows| {
        let nrows = rows.len() / w;
        // the field on a half-pixel grid for these rows, one cell of margin
        let gw = 2 * w + 3;
        let gh = 2 * nrows + 3;
        let mut fld = vec![0.0f32; gw * gh];
        for gy in 0..gh {
            let py = row0 as f32 + (gy as f32 - 1.0) * 0.5;
            for gx in 0..gw {
                let px = (gx as f32 - 1.0) * 0.5;
                fld[gy * gw + gx] = flow.at(px * unit, py * unit);
            }
        }
        // the field and its gradient (per pixel) at a point, bilinear
        let look = |x: f32, y: f32| -> (f32, f32, f32) {
            let fx = (x * 2.0 + 1.0).clamp(0.0, (gw - 2) as f32);
            let fy = ((y - row0 as f32) * 2.0 + 1.0).clamp(0.0, (gh - 2) as f32);
            let (ix, iy) = (fx as usize, fy as usize);
            let (tx, ty) = (fx - ix as f32, fy - iy as f32);
            let a = fld[iy * gw + ix];
            let b = fld[iy * gw + ix + 1];
            let c = fld[(iy + 1) * gw + ix];
            let d = fld[(iy + 1) * gw + ix + 1];
            let v = a + (b - a) * tx + (c - a) * ty + (a - b - c + d) * tx * ty;
            let gx = ((b - a) + (a - b - c + d) * ty) * 2.0;
            let gy = ((c - a) + (a - b - c + d) * tx) * 2.0;
            (v, gx, gy)
        };
        for j in 0..nrows {
            let y = (row0 + j) as f32;
            let b = (row0 + j) / band;
            for i in 0..w {
                let x = i as f32;
                // the tubes swell and thin along their length, fade into the
                // black in places, and keep clear of the text
                let m = clear(x, y);
                let swell = 0.55 + 0.9 * (fbm(x * unit * 1.7 + 40.0, y * unit * 1.7, seed ^ 0x99, 2) + 0.5).clamp(0.0, 1.0);
                let rad = base_r * swell * m;
                let (mut sum, mut hits, mut raw) = (v3(0.0, 0.0, 0.0), 0, 0.0);
                if rad > 0.3 || !by_band[b.min(by_band.len() - 1)].is_empty() {
                    for &(sx, sy) in &ss {
                        let (v, gx, gy) = look(x + sx, y + sy);
                        if let Some((c, l)) = sample(x + sx, y + sy, v, gx, gy, rad.max(0.0), b) {
                            sum = sum.add(c);
                            raw += l;
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    // samples that miss see the black behind
                    let c = sum.mul(1.0 / n as f32);
                    rows[j * w + i] = (rt::gamma(c), 1.0, (raw / n as f32 - 1.1).max(0.0));
                }
            }
        }
    });
    // ---- lay it down on black, with bloom
    let full = cv.bounds();
    cv.fill(full, 0x000000);
    let hot: Vec<f32> = out.iter().map(|p| p.2).collect();
    for y in 0..yh {
        for x in 0..w {
            let p = out[y * w + x];
            if p.1 > 0.0 {
                cv.px[y * w + x] = p.0;
            }
        }
    }
    drop(out);
    let fs = 4usize;
    let (mut bl, bw, bh) = rt::shrink(&hot, w, yh, fs);
    drop(hot);
    rt::blur(&mut bl, bw, bh, ((hf * 0.010) / fs as f32).round().max(2.0) as usize);
    for y in 0..yh {
        for x in 0..w {
            let g = rt::sample(&bl, bw, bh, fs, x as f32, y as f32) * 120.0;
            if g > 0.4 {
                let i = y * w + x;
                cv.px[i] = rt::add(cv.px[i], g * 0.94, g * 0.97, g);
            }
        }
    }
    pool(cv, yh, seed);
}

/// The black pool under the flow: a dark, rippled mirror, brightest at the
/// waterline and fading as it comes towards the viewer.
fn pool(cv: &mut Canvas, yh: usize, seed: u32) {
    let (w, h) = (cv.w as usize, cv.h as usize);
    if yh + 1 >= h {
        return;
    }
    let depth = (h - yh) as f32;
    let src = cv.px[..w * yh].to_vec();
    let at = |x: f32, y: f32| -> V3 {
        let x = x.clamp(0.0, (w - 1) as f32);
        let y = y.clamp(0.0, (yh - 1) as f32);
        let (ix, iy) = (x as usize, y as usize);
        let (ix1, iy1) = ((ix + 1).min(w - 1), (iy + 1).min(yh - 1));
        let (tx, ty) = (x - ix as f32, y - iy as f32);
        let c = |p: u32| v3((p >> 16 & 255) as f32, (p >> 8 & 255) as f32, (p & 255) as f32);
        let a = c(src[iy * w + ix]).mul((1.0 - tx) * (1.0 - ty));
        let b = c(src[iy * w + ix1]).mul(tx * (1.0 - ty));
        let d = c(src[iy1 * w + ix]).mul((1.0 - tx) * ty);
        let e = c(src[iy1 * w + ix1]).mul(tx * ty);
        a.add(b).add(d).add(e)
    };
    let mut rows = vec![0u32; w * (h - yh)];
    let hf = h as f32;
    rt::par_rows(&mut rows, w, |row0, band| {
        for (j, out) in band.chunks_mut(w).enumerate() {
            let y = (row0 + j) as f32;
            let t = (y + 0.5) / depth;
            // ripples: longer and stronger nearer the viewer
            let amp = hf * (0.002 + 0.012 * t);
            for (i, o) in out.iter_mut().enumerate() {
                let x = i as f32;
                let wv = (fbm(x / hf * 3.0, (y / hf) * 26.0 / (0.3 + t), seed ^ 0x77, 3)) * amp;
                let sy = yh as f32 - 1.0 - y * (1.0 + 0.15 * t) + wv;
                let sx = x + wv * 0.6;
                let c = at(sx, sy);
                // the reflection weakens away from the waterline
                let k = 0.62 * (1.0 - smooth(0.0, 1.0, t).powf(0.7) * 0.85);
                // and a few lighter ripple crests catch the light
                let crest = (fbm(x / hf * 1.2, y / hf * 40.0, seed ^ 0x13, 2) - 0.32).max(0.0) * 30.0 * (1.0 - t);
                let q = |v: f32| ((v * k + crest).min(255.0)) as u32;
                *o = q(c.x) << 16 | q(c.y) << 8 | q(c.z);
            }
        }
    });
    cv.px[w * yh..].copy_from_slice(&rows);
    // the waterline itself, a fine bright edge
    for x in 0..w {
        let i = yh * w + x;
        cv.px[i] = rt::add(cv.px[i], 14.0, 14.0, 15.0);
    }
}

/// Molten silver as one sheet over the whole screen: deep folds flowing
/// across it, lit by a dark studio so the troughs go black and only the
/// crests and slopes catch the lights. The surface goes still and dark
/// behind the stats.
pub fn sheet(cv: &mut Canvas, l: &crate::layout::MonitorLayout, seed: u32) {
    let (w, h) = (l.w as usize, l.h as usize);
    let hf = l.h as f32;
    let a = crate::art::Rng::new(seed as u64 ^ 0x5e7).range(0.25, 0.9) * if seed & 2 == 0 { 1.0 } else { -1.0 };
    let flow = Flow { seed: seed ^ 0x1100, k: 1.0, dir: (a.cos(), a.sin()) };
    let unit = 1.0 / hf * 0.75;
    // folds per unit of field, and their height in pixels
    let folds = 2.8f32;
    let amp = hf * 0.07;
    // a dark studio with broad, soft lights, so the folds shade in long
    // smooth gradients instead of hard reflections
    let lights = [
        (v3(-0.45, -0.75, 0.5).norm(), 70.0f32, 5.0f32),
        (v3(-0.45, -0.75, 0.5).norm(), 9.0, 0.45),
        (v3(0.75, -0.3, 0.6).norm(), 30.0, 1.6),
        (v3(0.1, 0.85, 0.5).norm(), 12.0, 0.12),
        (v3(-0.2, -0.5, 0.85).norm(), 2.5, 0.07),
    ];
    let env = |r: V3| -> V3 {
        let mut l = 0.004;
        for (d, sharp, power) in lights {
            l += power * r.dot(d).max(0.0).powf(sharp);
        }
        // a thin bright line where the lights meet the horizon
        l += 0.35 * (-(r.z.abs()) / 0.04).exp() * (-r.y).max(0.0);
        v3(l, l, l)
    };
    let pad = 18.0 * l.u;
    let feather = 200.0 * l.u;
    let keep: Vec<Rect> = l.widgets.iter().map(|(_, r)| *r).collect();
    let calm = |x: f32, y: f32| -> f32 {
        let mut m = 1.0f32;
        for r in &keep {
            let dx = (r.x as f32 - x).max(x - r.right() as f32).max(0.0);
            let dy = (r.y as f32 - y).max(y - r.bottom() as f32).max(0.0);
            m = m.min(smooth(-pad, pad + feather, dx.hypot(dy)));
        }
        m
    };
    // 16 samples a pixel on a tent filter
    let n = rt::samples(16);
    let ss: Vec<(f32, f32)> = (0..n).map(rt::tent).collect();
    let mut out = vec![(0u32, 0.0f32); w * h];
    rt::par_rows(&mut out, w, |row0, rows| {
        let nrows = rows.len() / w;
        let gw = 2 * w + 3;
        let gh = 2 * nrows + 3;
        let mut fld = vec![0.0f32; gw * gh];
        for gy in 0..gh {
            let py = row0 as f32 + (gy as f32 - 1.0) * 0.5;
            for gx in 0..gw {
                let px = (gx as f32 - 1.0) * 0.5;
                fld[gy * gw + gx] = flow.at(px * unit, py * unit);
            }
        }
        let look = |x: f32, y: f32| -> (f32, f32, f32) {
            let fx = (x * 2.0 + 1.0).clamp(0.0, (gw - 2) as f32);
            let fy = ((y - row0 as f32) * 2.0 + 1.0).clamp(0.0, (gh - 2) as f32);
            let (ix, iy) = (fx as usize, fy as usize);
            let (tx, ty) = (fx - ix as f32, fy - iy as f32);
            let a = fld[iy * gw + ix];
            let b = fld[iy * gw + ix + 1];
            let c = fld[(iy + 1) * gw + ix];
            let d = fld[(iy + 1) * gw + ix + 1];
            let v = a + (b - a) * tx + (c - a) * ty + (a - b - c + d) * tx * ty;
            let gx = ((b - a) + (a - b - c + d) * ty) * 2.0;
            let gy = ((c - a) + (a - b - c + d) * tx) * 2.0;
            (v, gx, gy)
        };
        for j in 0..nrows {
            let y = (row0 + j) as f32;
            for i in 0..w {
                let x = i as f32;
                let m = calm(x, y);
                // the folds grow and settle across the sheet
                let swell = 0.45 + 0.8 * (fbm(x * unit * 1.3 + 17.0, y * unit * 1.3, seed ^ 0x2b, 2) + 0.5).clamp(0.0, 1.0);
                let am = amp * swell * (0.08 + 0.92 * m);
                let (mut sum, mut raw) = (v3(0.0, 0.0, 0.0), 0.0f32);
                for &(sx, sy) in &ss {
                    let (v, gx, gy) = look(x + sx, y + sy);
                    // height = am * sin(2 pi folds v); its slope per pixel
                    let ph = v * folds * std::f32::consts::TAU;
                    let k = am * folds * std::f32::consts::TAU * ph.cos();
                    let n = v3(-k * gx, -k * gy, 1.0).norm();
                    let r = v3(2.0 * n.z * n.x, 2.0 * n.z * n.y, 2.0 * n.z * n.z - 1.0);
                    let f = rt::silver(n.z);
                    let e = env(r);
                    // the troughs sit in their own shadow
                    let depth = 0.5 + 0.5 * ph.sin();
                    // and the sheet goes dark and still behind the stats
                    let ao = (0.12 + 0.88 * depth.powf(0.9)) * (0.3 + 0.7 * m);
                    let c = v3(e.x * f.x * ao, e.y * f.y * ao, e.z * f.z * ao);
                    sum = sum.add(rt::aces(c, 1.3));
                    raw += 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z;
                }
                rows[j * w + i] = (rt::gamma(sum.mul(1.0 / n as f32)), (raw / n as f32 - 1.4).max(0.0));
            }
        }
    });
    for (p, o) in cv.px.iter_mut().zip(&out) {
        *p = o.0;
    }
    let hot: Vec<f32> = out.iter().map(|p| p.1).collect();
    drop(out);
    let fs = 4usize;
    let (mut bl, bw, bh) = rt::shrink(&hot, w, h, fs);
    drop(hot);
    rt::blur(&mut bl, bw, bh, ((hf * 0.012) / fs as f32).round().max(2.0) as usize);
    for y in 0..h {
        for x in 0..w {
            let g = rt::sample(&bl, bw, bh, fs, x as f32, y as f32) * 60.0;
            if g > 0.4 {
                let i = y * w + x;
                cv.px[i] = rt::add(cv.px[i], g, g, g);
            }
        }
    }
}

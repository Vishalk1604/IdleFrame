//! Polished chrome. Strokes are rasterised into a height field, each one a
//! rounded tube with a faint blade ridge down its middle, then lit as mirror
//! metal reflecting a studio: a bright sky that burns out at the horizon, a
//! hard dark horizon line with a near-black floor under it, an overhead
//! softbox and two strip lights. A key light adds the hot specular,
//! where strokes meet they shade each other, and under it all sit a soft drop
//! shadow, bloom and a few star glints. It is drawn once per layout, never
//! per tick, so the cost doesn't matter at runtime.

use crate::art::Rng;
use crate::canvas::Canvas;

pub type P = (f32, f32);

struct Stroke {
    pts: Vec<(P, f32)>,
    z: f32,
}

#[derive(Clone, Copy)]
struct Hair {
    a: P,
    b: P,
    col: u32,
}

#[derive(Default)]
pub struct Metal {
    strokes: Vec<Stroke>,
    hairs: Vec<Hair>,
}

/// How a piece is lit.
#[derive(Clone, Copy)]
pub struct Look {
    pub seed: u64,
    /// Bloom strength (0..1).
    pub glow: f32,
    /// Drop shadow strength (0..1).
    pub shadow: f32,
    /// Star glints on the brightest highlights.
    pub glints: usize,
}

impl Look {
    pub fn new(seed: u64) -> Look {
        Look { seed, glow: 0.55, shadow: 0.7, glints: 5 }
    }
}

#[inline]
fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 inside [a, b], with soft edges `e` wide.
#[inline]
fn band(x: f32, a: f32, b: f32, e: f32) -> f32 {
    smooth(a - e, a + e, x) * (1.0 - smooth(b - e, b + e, x))
}

/// Reflected brightness of the studio in direction (rx, ry, rz); screen y is
/// down, z points at the viewer.
fn studio(rx: f32, ry: f32, rz: f32, strip: f32) -> f32 {
    // A surface facing the viewer sees a little above the horizon.
    let el = (-ry * 0.94 + rz * 0.24).clamp(-1.0, 1.0);
    let sky = {
        let mut v = 0.46 + 0.54 * (-el * 5.5).exp();
        v -= 0.22 * smooth(0.3, 0.75, el);
        // overhead softbox
        v + band(el, 0.80, 0.93, 0.012) * (1.08 - v)
    };
    let ground = 0.03 + 0.17 * smooth(-0.06, -0.9, el) + 0.16 * (-((el + 0.34) / 0.035).powi(2)).exp();
    let mut v = ground + (sky - ground) * smooth(-0.010, 0.010, el);
    // vertical strip lights, seen left and right
    let up = smooth(-0.35, -0.1, el);
    v += band(rx, strip, strip + 0.16, 0.018) * up * (1.1 - v) * 0.9;
    v += band(rx, -strip - 0.36, -strip - 0.26, 0.014) * up * (1.0 - v) * 0.5;
    v
}

#[inline]
fn add(px: u32, r: f32, g: f32, b: f32) -> u32 {
    let cr = ((px >> 16 & 255) as f32 + r).min(255.0) as u32;
    let cg = ((px >> 8 & 255) as f32 + g).min(255.0) as u32;
    let cb = ((px & 255) as f32 + b).min(255.0) as u32;
    cr << 16 | cg << 8 | cb
}

/// Average down by `f` in both directions.
fn shrink(src: &[f32], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
    let (w2, h2) = (w.div_ceil(f), h.div_ceil(f));
    let mut out = vec![0.0; w2 * h2];
    let mut n = vec![0u16; w2 * h2];
    for y in 0..h {
        let row = y / f * w2;
        for x in 0..w {
            out[row + x / f] += src[y * w + x];
            n[row + x / f] += 1;
        }
    }
    for (o, k) in out.iter_mut().zip(n) {
        *o /= k.max(1) as f32;
    }
    (out, w2, h2)
}

/// Box blur run three times in each direction (close to a gaussian).
fn blur(buf: &mut [f32], w: usize, h: usize, r: usize) {
    blur_n(buf, w, h, r, 3);
}

fn blur_n(buf: &mut [f32], w: usize, h: usize, r: usize, passes: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0.0f32; w.max(h)];
    let norm = 1.0 / (2 * r + 1) as f32;
    for _ in 0..passes {
        for y in 0..h {
            let row = &mut buf[y * w..y * w + w];
            let mut acc = 0.0;
            for i in 0..=r.min(w - 1) {
                acc += row[i];
            }
            acc += row[0] * r as f32;
            for x in 0..w {
                tmp[x] = acc * norm;
                let add = row[(x + r + 1).min(w - 1)];
                let sub = row[x.saturating_sub(r)];
                acc += add - sub;
            }
            row.copy_from_slice(&tmp[..w]);
        }
        for x in 0..w {
            let mut acc = 0.0;
            for i in 0..=r.min(h - 1) {
                acc += buf[i * w + x];
            }
            acc += buf[x] * r as f32;
            for y in 0..h {
                tmp[y] = acc * norm;
                let add = buf[(y + r + 1).min(h - 1) * w + x];
                let sub = buf[y.saturating_sub(r) * w + x];
                acc += add - sub;
            }
            for y in 0..h {
                buf[y * w + x] = tmp[y];
            }
        }
    }
}

/// Bilinear sample of a shrunk buffer at full-size pixel (x, y).
#[inline]
fn sample(buf: &[f32], w: usize, h: usize, f: usize, x: f32, y: f32) -> f32 {
    let fx = (x / f as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (y / f as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let a = buf[y0 * w + x0] + (buf[y0 * w + x1] - buf[y0 * w + x0]) * tx;
    let b = buf[y1 * w + x0] + (buf[y1 * w + x1] - buf[y1 * w + x0]) * tx;
    a + (b - a) * ty
}

impl Metal {
    pub fn new() -> Metal {
        Metal::default()
    }

    /// A stroke through `pts`, each point with its half width; `z` lifts it
    /// above (positive) or below other strokes where they cross.
    pub fn stroke(&mut self, pts: &[(P, f32)], z: f32) {
        if pts.len() >= 2 {
            self.strokes.push(Stroke { pts: pts.to_vec(), z });
        }
    }

    /// A flat construction hairline, drawn under the metal.
    pub fn hair(&mut self, a: P, b: P, col: u32) {
        self.hairs.push(Hair { a, b, col });
    }

    /// Bounding box of the strokes: (x0, y0, x1, y1).
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for s in &self.strokes {
            for &(p, w) in &s.pts {
                b = (b.0.min(p.0 - w), b.1.min(p.1 - w), b.2.max(p.0 + w), b.3.max(p.1 + w));
            }
        }
        if self.strokes.is_empty() {
            (0.0, 0.0, 0.0, 0.0)
        } else {
            b
        }
    }

    /// Scale by `k` about the origin, then move by (dx, dy).
    pub fn place(&mut self, k: f32, dx: f32, dy: f32) {
        let t = |p: P| (p.0 * k + dx, p.1 * k + dy);
        for s in &mut self.strokes {
            for p in &mut s.pts {
                p.0 = t(p.0);
                p.1 *= k;
            }
            s.z *= k;
        }
        for h in &mut self.hairs {
            h.a = t(h.a);
            h.b = t(h.b);
        }
    }

    pub fn render(&self, cv: &mut Canvas, look: Look) {
        if self.strokes.is_empty() {
            return;
        }
        for h in &self.hairs {
            cv.line_aa(h.a.0, h.a.1, h.b.0, h.b.1, h.col);
        }
        let (bx0, by0, bx1, by1) = self.bounds();
        let size = (bx1 - bx0).max(by1 - by0).max(1.0);
        // glow and shadow reach past the strokes
        let reach = (size * 0.06).clamp(6.0, 90.0);
        let cl = cv.clip();
        let x0 = ((bx0 - reach).floor() as i32).max(cl.x);
        let y0 = ((by0 - reach).floor() as i32).max(cl.y);
        let x1 = ((bx1 + reach).ceil() as i32).min(cl.right());
        let y1 = ((by1 + reach).ceil() as i32).min(cl.bottom());
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let mut hgt = vec![f32::MIN; w * h];
        let mut cov = vec![0.0f32; w * h];

        // ---- height field. Each stroke measures every pixel against its
        // nearest point on the centre line, so the surface stays smooth along
        // the stroke; strokes then merge by taking the higher surface.
        let mut near: Vec<(f32, f32)> = Vec::new();
        for s in &self.strokes {
            let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for &(p, r) in &s.pts {
                b = (b.0.min(p.0 - r), b.1.min(p.1 - r), b.2.max(p.0 + r), b.3.max(p.1 + r));
            }
            let sx0 = ((b.0 - 1.0).floor() as i32).max(x0);
            let sy0 = ((b.1 - 1.0).floor() as i32).max(y0);
            let sx1 = ((b.2 + 1.0).ceil() as i32).min(x1 - 1);
            let sy1 = ((b.3 + 1.0).ceil() as i32).min(y1 - 1);
            if sx1 < sx0 || sy1 < sy0 {
                continue;
            }
            let lw = (sx1 - sx0 + 1) as usize;
            near.clear();
            near.resize(lw * (sy1 - sy0 + 1) as usize, (f32::MAX, 0.0));
            for seg in s.pts.windows(2) {
                let ((a, wa), (bb, wb)) = (seg[0], seg[1]);
                let wm = wa.max(wb);
                let qx0 = ((a.0.min(bb.0) - wm - 1.0).floor() as i32).max(sx0);
                let qy0 = ((a.1.min(bb.1) - wm - 1.0).floor() as i32).max(sy0);
                let qx1 = ((a.0.max(bb.0) + wm + 1.0).ceil() as i32).min(sx1);
                let qy1 = ((a.1.max(bb.1) + wm + 1.0).ceil() as i32).min(sy1);
                let (dx, dy) = (bb.0 - a.0, bb.1 - a.1);
                let l2 = (dx * dx + dy * dy).max(1e-6);
                for py in qy0..=qy1 {
                    for px in qx0..=qx1 {
                        let (qx, qy) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                        let t = ((qx * dx + qy * dy) / l2).clamp(0.0, 1.0);
                        let (ex, ey) = (qx - dx * t, qy - dy * t);
                        let d2 = ex * ex + ey * ey;
                        let j = (py - sy0) as usize * lw + (px - sx0) as usize;
                        if d2 < near[j].0 {
                            near[j] = (d2, wa + (wb - wa) * t);
                        }
                    }
                }
            }
            for py in sy0..=sy1 {
                for px in sx0..=sx1 {
                    let (d2, r) = near[(py - sy0) as usize * lw + (px - sx0) as usize];
                    if d2 == f32::MAX {
                        continue;
                    }
                    let d = d2.sqrt();
                    let c = (r - d + 0.5).clamp(0.0, 1.0);
                    if c <= 0.0 {
                        continue;
                    }
                    let i = (py - y0) as usize * w + (px - x0) as usize;
                    let x = (d / r.max(1e-3)).min(1.0);
                    let z = s.z + r * (0.62 * (1.0 - x * x).max(0.0).sqrt() + 0.38 * (1.0 - x));
                    if z > hgt[i] {
                        hgt[i] = z;
                    }
                    if c > cov[i] {
                        cov[i] = c;
                    }
                }
            }
        }
        for v in &mut hgt {
            if *v == f32::MIN {
                *v = 0.0;
            }
        }
        // a touch of smoothing keeps the reflections from stair-stepping
        blur_n(&mut hgt, w, h, 1, 1);

        // ---- drop shadow, cast down and to the right
        let fs = 4usize;
        let (mut sh, sw, shh) = shrink(&cov, w, h, fs);
        blur(&mut sh, sw, shh, ((size * 0.010) / fs as f32).round().max(1.0) as usize);
        let (ox, oy) = (size * 0.006, size * 0.014);
        // ---- contact shading where strokes pass over each other
        let fa = 2usize;
        let (mut ao, aw, ah) = shrink(&hgt, w, h, fa);
        blur(&mut ao, aw, ah, ((size * 0.008) / fa as f32).round().max(1.0) as usize);

        let mut rng = Rng::new(look.seed ^ 0xC4_80_3E);
        let strip = rng.range(0.38, 0.62);
        let key = {
            let (lx, ly, lz) = (rng.range(-0.6, -0.3), -0.8f32, 0.55f32);
            let n = (lx * lx + ly * ly + lz * lz).sqrt();
            (lx / n, ly / n, lz / n)
        };
        // half vector between key light and the viewer
        let hv = {
            let (x, y, z) = (key.0, key.1, key.2 + 1.0);
            let n = (x * x + y * y + z * z).sqrt();
            (x / n, y / n, z / n)
        };

        let mut out = vec![0u32; w * h];
        let mut lum = vec![0.0f32; w * h];
        // the hottest highlight in each cell, for the glints
        let cell = ((size * 0.07) as usize).max(8);
        let cols = w.div_ceil(cell);
        let mut hot = vec![(0.0f32, 0usize, 0usize); cols * h.div_ceil(cell)];
        let at = |x: usize, y: usize| hgt[y * w + x];
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                let c = cov[i];
                if c <= 0.0 {
                    continue;
                }
                let gx = (at((x + 1).min(w - 1), y) - at(x.saturating_sub(1), y)) * 0.5;
                let gy = (at(x, (y + 1).min(h - 1)) - at(x, y.saturating_sub(1))) * 0.5;
                let (mut nx, mut ny, mut nz) = (-gx, -gy, 1.0f32);
                let nl = (nx * nx + ny * ny + nz * nz).sqrt();
                nx /= nl;
                ny /= nl;
                nz /= nl;
                // mirror reflection of the view ray
                let (rx, ry, rz) = (2.0 * nz * nx, 2.0 * nz * ny, 2.0 * nz * nz - 1.0);
                // a hint of dispersion: the channels see the studio a touch apart
                let lr = studio(rx, ry - 0.012, rz, strip);
                let lg = studio(rx, ry, rz, strip);
                let lb = studio(rx, ry + 0.012, rz, strip);
                let nh = (nx * hv.0 + ny * hv.1 + nz * hv.2).max(0.0);
                let spec = nh.powi(96) * 1.5 + nh.powi(18) * 0.10;
                let rim = (1.0 - nz).powi(3) * 0.28;
                let occl = ((sample(&ao, aw, ah, fa, x as f32, y as f32) - hgt[i]) / (size * 0.02)).clamp(0.0, 1.0);
                let dim = 1.0 - 0.65 * occl;
                let tone = |v: f32, t: f32| ((v * 0.94 * t + spec + rim) * dim).clamp(0.0, 1.25);
                let (r, g, b) = (tone(lr, 0.97), tone(lg, 0.99), tone(lb, 1.03));
                lum[i] = (0.3 * r + 0.59 * g + 0.11 * b) * c;
                if c >= 1.0 {
                    let k = y / cell * cols + x / cell;
                    if spec * dim > hot[k].0 {
                        hot[k] = (spec * dim, x, y);
                    }
                }
                let q = |v: f32| (v.min(1.0) * 255.0) as u32;
                out[i] = q(r) << 16 | q(g) << 8 | q(b);
            }
        }

        drop(hgt);
        // ---- bloom from the brightest parts
        let fb = 4usize;
        for v in &mut lum {
            *v = (*v - 0.78).max(0.0);
        }
        let (mut bl, bw, bh) = shrink(&lum, w, h, fb);
        drop(lum);
        blur(&mut bl, bw, bh, ((size * 0.014) / fb as f32).round().max(2.0) as usize);

        // ---- composite
        for y in 0..h {
            let row = (y as i32 + y0) as usize * cv.w as usize + x0 as usize;
            for x in 0..w {
                let i = y * w + x;
                let mut p = cv.px[row + x];
                let s = sample(&sh, sw, shh, fs, x as f32 - ox, y as f32 - oy) * look.shadow;
                if s > 0.003 {
                    p = crate::canvas::mix(p, 0, (s.min(1.0) * 200.0) as u32);
                }
                if cov[i] > 0.0 {
                    p = crate::canvas::mix(p, out[i], (cov[i] * 255.0) as u32);
                }
                let g = sample(&bl, bw, bh, fb, x as f32, y as f32) * look.glow * 900.0;
                if g > 0.5 {
                    p = add(p, g * 0.92, g * 0.96, g);
                }
                cv.px[row + x] = p;
            }
        }

        // ---- star glints on the hottest highlights
        if look.glints == 0 {
            return;
        }
        let mut cands: Vec<(f32, usize, usize)> = hot.into_iter().filter(|c| c.0 > 0.6).collect();
        cands.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut picked: Vec<(usize, usize)> = Vec::new();
        for (v, x, y) in cands {
            if picked.len() >= look.glints {
                break;
            }
            if picked.iter().any(|p| ((p.0 as f32 - x as f32).hypot(p.1 as f32 - y as f32)) < size * 0.18) {
                continue;
            }
            picked.push((x, y));
            let len = size * rng.range(0.035, 0.075) * v.min(1.3);
            star(cv, x as f32 + x0 as f32, y as f32 + y0 as f32, len, 0.9);
        }
    }
}

/// A lens glint: long thin horizontal and vertical rays, short diagonals,
/// and a hot core.
pub fn star(cv: &mut Canvas, x: f32, y: f32, len: f32, power: f32) {
    let (cx, cy) = (x.round() as i32, y.round() as i32);
    let n = len.ceil() as i32;
    let cl = cv.clip();
    let mut put = |px: i32, py: i32, v: f32| {
        if px >= cl.x && py >= cl.y && px < cl.right() && py < cl.bottom() && v > 0.004 {
            let i = (py * cv.w + px) as usize;
            let g = v * 255.0;
            cv.px[i] = add(cv.px[i], g * 0.95, g * 0.97, g);
        }
    };
    for k in -n..=n {
        let t = 1.0 - k.abs() as f32 / len;
        if t <= 0.0 {
            continue;
        }
        let v = t.powf(2.4) * power;
        put(cx + k, cy, v);
        put(cx, cy + k, v * 0.85);
        put(cx + k, cy - 1, v * 0.22);
        put(cx + k, cy + 1, v * 0.22);
        put(cx - 1, cy + k, v * 0.18);
        put(cx + 1, cy + k, v * 0.18);
    }
    let ld = len * 0.3;
    for k in -(ld as i32)..=ld as i32 {
        if k == 0 {
            continue;
        }
        let v = (1.0 - k.abs() as f32 / ld).max(0.0).powf(2.5) * power * 0.4;
        put(cx + k, cy + k, v);
        put(cx + k, cy - k, v);
    }
    let r = (len * 0.08).max(1.5);
    let ri = r.ceil() as i32 + 1;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let d = ((dx * dx + dy * dy) as f32).sqrt() / r;
            if d < 1.6 {
                put(cx + dx, cy + dy, (1.0 - d / 1.6).powi(2) * power * 0.8);
            }
        }
    }
}

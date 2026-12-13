//! Shared pieces of the ray tracer: vectors, the studio the silver reflects,
//! the silver itself, tone mapping, the finishing passes (drop shadow, bloom,
//! glints) and a small parallel-rows helper. Everything here runs once per
//! layout (and the result is cached on disk), never per tick.

use crate::canvas::{mix, Canvas};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    #[inline]
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    #[inline]
    pub fn norm(self) -> V3 {
        let l = self.len().max(1e-12);
        v3(self.x / l, self.y / l, self.z / l)
    }
    #[inline]
    pub fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    pub fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    pub fn mul(self, k: f32) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
    /// Mirror `self` (a direction) about the normal `n`.
    #[inline]
    pub fn reflect(self, n: V3) -> V3 {
        self.sub(n.mul(2.0 * self.dot(n)))
    }
}

#[inline]
pub fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The lit studio around the piece, in linear light (lights go well above 1).
/// Screen x right, y down, z towards the viewer; the camera looks down -z.
#[derive(Clone, Copy)]
pub struct Env {
    /// Brightness of the dim sky / the dark behind the camera. 0 for deep blacks.
    pub sky: f32,
    /// Turns the studio around the vertical axis.
    pub turn: f32,
    /// Tilts the studio forward, so a face pointing at the viewer sees this
    /// far above the horizon.
    pub tilt: f32,
}

impl Env {
    pub fn studio(seed: u64) -> Env {
        let mut r = crate::art::Rng::new(seed ^ 0x57_0D_10);
        Env { sky: 0.28, turn: r.range(-0.25, 0.25), tilt: 0.30 }
    }

    /// Radiance seen in direction `d`.
    pub fn at(&self, d: V3) -> V3 {
        // tilt about the x axis, then measure elevation (up is -y) and azimuth
        let (c, s) = (self.tilt.cos(), self.tilt.sin());
        let up = (-d.y) * c + d.z * s;
        let fwd = d.z * c - (-d.y) * s;
        let el = up.clamp(-1.0, 1.0).asin();
        let az = d.x.atan2(fwd) + self.turn;
        let rect = |a0: f32, e0: f32, ha: f32, he: f32, soft: f32| {
            let da = ((az - a0 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs();
            (1.0 - smooth(ha - soft, ha + soft, da)) * (1.0 - smooth(he - soft, he + soft, (el - e0).abs()))
        };
        let mut l = if el > 0.0 {
            // dim sky, a little brighter low down
            self.sky * (0.35 + 0.65 * (-el * 2.5).exp())
        } else {
            // the floor: near black, faintly lit far away
            0.004 + 0.02 * (1.0 - smooth(-0.5, -0.02, el))
        };
        // the bright band just above the horizon, cut hard at the horizon
        l += 1.6 * (-el.max(0.0) / 0.045).exp() * smooth(-0.012, 0.004, el);
        // a big softbox up front-left, a smaller one right, two tall strips
        l += 9.0 * rect(-0.55, 0.70, 0.42, 0.17, 0.06);
        l += 3.5 * rect(0.65, 0.42, 0.20, 0.09, 0.05);
        l += 5.0 * rect(-1.45, 0.35, 0.05, 0.55, 0.03);
        l += 3.0 * rect(1.30, 0.30, 0.04, 0.50, 0.025);
        // a cool sky and a warm floor, very slightly
        if el > 0.0 {
            v3(l * 0.97, l * 0.99, l * 1.03)
        } else {
            v3(l * 1.02, l, l * 0.97)
        }
    }
}

/// Polished silver: Schlick's Fresnel on silver's colour at normal incidence.
#[inline]
pub fn silver(cos: f32) -> V3 {
    let f0 = v3(0.962, 0.949, 0.922);
    let k = (1.0 - cos.clamp(0.0, 1.0)).powi(5);
    v3(f0.x + (1.0 - f0.x) * k, f0.y + (1.0 - f0.y) * k, f0.z + (1.0 - f0.z) * k)
}

/// Filmic tone curve (ACES fit): linear light in, 0..1 (still linear) out.
/// Averaging samples after this keeps one blazing sample from turning a
/// whole edge pixel white.
#[inline]
pub fn aces(c: V3, exposure: f32) -> V3 {
    let f = |v: f32| {
        let x = (v * exposure).max(0.0);
        ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
    };
    v3(f(c.x), f(c.y), f(c.z))
}

/// Display gamma for a tone-mapped colour.
#[inline]
pub fn gamma(c: V3) -> u32 {
    let g = |v: f32| (v.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0 + 0.5) as u32;
    g(c.x) << 16 | g(c.y) << 8 | g(c.z)
}

/// Leave a core free so the desktop stays smooth while art renders.
/// The `k`th sample offset inside a pixel: a low-discrepancy (R2) point
/// warped to a tent filter a pixel wide either side of the centre, so each
/// pixel blends softly into its neighbours instead of ending in a hard box.
#[inline]
pub fn tent(k: usize) -> (f32, f32) {
    let u = (0.5 + k as f32 * 0.754_877_7).fract();
    let v = (0.5 + k as f32 * 0.569_840_3).fract();
    let t = |u: f32| if u < 0.5 { (2.0 * u).sqrt() - 1.0 } else { 1.0 - (2.0 - 2.0 * u).sqrt() };
    (0.5 + t(u), 0.5 + t(v))
}

pub fn threads() -> usize {
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    n.saturating_sub(1).clamp(1, 32)
}

/// Run the calling thread (and the workers it starts) at the lowest
/// priority, so rendering only uses time nothing else wants.
pub fn idle_priority() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_IDLE};
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_IDLE);
    }
}

thread_local! {
    static QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    static DRAFT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Quick, low-sample renders on this thread (for small previews).
pub fn set_draft(on: bool) {
    DRAFT.with(|d| d.set(on));
}

/// Samples a pixel: `full` normally, 4 in draft mode.
pub fn samples(full: usize) -> usize {
    if DRAFT.with(|d| d.get()) {
        4.min(full)
    } else {
        full
    }
}

/// Mark this thread as a background renderer: its workers run at idle priority.
pub fn set_quiet() {
    QUIET.with(|q| q.set(true));
    idle_priority();
}

/// Run `f(first_row, rows)` over bands of `buf` (rows `w` long) on every core.
pub fn par_rows<T: Send>(buf: &mut [T], w: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if w == 0 || buf.is_empty() {
        return;
    }
    let band = 8usize;
    let jobs = Mutex::new(buf.chunks_mut(w * band).enumerate());
    let quiet = QUIET.with(|q| q.get());
    let (jobs, f) = (&jobs, &f);
    std::thread::scope(|s| {
        for _ in 0..threads() {
            s.spawn(move || loop {
                if quiet {
                    idle_priority();
                }
                let job = jobs.lock().unwrap().next();
                match job {
                    Some((i, rows)) => f(i * band, rows),
                    None => break,
                }
            });
        }
    });
}

/// Average down by `f` in both directions.
pub fn shrink(src: &[f32], w: usize, h: usize, f: usize) -> (Vec<f32>, usize, usize) {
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
pub fn blur(buf: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0.0f32; w.max(h)];
    let norm = 1.0 / (2 * r + 1) as f32;
    for _ in 0..3 {
        for y in 0..h {
            let row = &mut buf[y * w..y * w + w];
            let mut acc = row[0] * r as f32;
            for i in 0..=r {
                acc += row[i.min(w - 1)];
            }
            for x in 0..w {
                tmp[x] = acc * norm;
                acc += row[(x + r + 1).min(w - 1)] - row[x.saturating_sub(r)];
            }
            row.copy_from_slice(&tmp[..w]);
        }
        for x in 0..w {
            let mut acc = buf[x] * r as f32;
            for i in 0..=r {
                acc += buf[i.min(h - 1) * w + x];
            }
            for y in 0..h {
                tmp[y] = acc * norm;
                acc += buf[(y + r + 1).min(h - 1) * w + x] - buf[y.saturating_sub(r) * w + x];
            }
            for y in 0..h {
                buf[y * w + x] = tmp[y];
            }
        }
    }
}

/// Bilinear sample of a shrunk buffer at full-size pixel (x, y).
#[inline]
pub fn sample(buf: &[f32], w: usize, h: usize, f: usize, x: f32, y: f32) -> f32 {
    let fx = (x / f as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (y / f as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (fx as usize, fy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let a = buf[y0 * w + x0] + (buf[y0 * w + x1] - buf[y0 * w + x0]) * tx;
    let b = buf[y1 * w + x0] + (buf[y1 * w + x1] - buf[y1 * w + x0]) * tx;
    a + (b - a) * ty
}

#[inline]
pub fn add(px: u32, r: f32, g: f32, b: f32) -> u32 {
    let cr = ((px >> 16 & 255) as f32 + r).min(255.0) as u32;
    let cg = ((px >> 8 & 255) as f32 + g).min(255.0) as u32;
    let cb = ((px & 255) as f32 + b).min(255.0) as u32;
    cr << 16 | cg << 8 | cb
}

/// A traced region ready to lay over the canvas: colour, coverage and how
/// far over white each pixel burns (for the bloom).
pub struct Layer {
    pub x0: i32,
    pub y0: i32,
    pub w: usize,
    pub h: usize,
    pub col: Vec<u32>,
    pub cov: Vec<f32>,
    pub hot: Vec<f32>,
}

/// Lay a layer over the canvas with a soft drop shadow under it, bloom
/// around its brightest parts and up to `glints` star glints.
pub fn composite(cv: &mut Canvas, l: &Layer, size: f32, shadow: f32, glow: f32, glints: usize, seed: u64) {
    let (w, h) = (l.w, l.h);
    if w == 0 || h == 0 {
        return;
    }
    let fs = 4usize;
    let (mut sh, sw, shh) = shrink(&l.cov, w, h, fs);
    blur(&mut sh, sw, shh, ((size * 0.010) / fs as f32).round().max(1.0) as usize);
    let (ox, oy) = (size * 0.006, size * 0.014);
    let (mut bl, bw, bh) = shrink(&l.hot, w, h, fs);
    blur(&mut bl, bw, bh, ((size * 0.012) / fs as f32).round().max(2.0) as usize);
    for y in 0..h {
        let cy = y as i32 + l.y0;
        if cy < 0 || cy >= cv.h {
            continue;
        }
        for x in 0..w {
            let cx = x as i32 + l.x0;
            if cx < 0 || cx >= cv.w {
                continue;
            }
            let i = y * w + x;
            let o = (cy * cv.w + cx) as usize;
            let mut p = cv.px[o];
            if shadow > 0.0 {
                let s = sample(&sh, sw, shh, fs, x as f32 - ox, y as f32 - oy) * shadow;
                if s > 0.003 {
                    p = mix(p, 0, (s.min(1.0) * 210.0) as u32);
                }
            }
            if l.cov[i] > 0.0 {
                p = mix(p, l.col[i], (l.cov[i] * 255.0).round() as u32);
            }
            let g = sample(&bl, bw, bh, fs, x as f32, y as f32) * glow * 160.0;
            if g > 0.4 {
                p = add(p, g * 0.94, g * 0.97, g);
            }
            cv.px[o] = p;
        }
    }
    if glints == 0 {
        return;
    }
    // glints on the hottest points, kept apart
    let cell = ((size * 0.06) as usize).max(8);
    let cols = w.div_ceil(cell);
    let mut best = vec![(0.0f32, 0usize, 0usize); cols * h.div_ceil(cell)];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if l.cov[i] >= 1.0 && l.hot[i] > best[y / cell * cols + x / cell].0 {
                best[y / cell * cols + x / cell] = (l.hot[i], x, y);
            }
        }
    }
    let mut cands: Vec<_> = best.into_iter().filter(|c| c.0 > 1.5).collect();
    cands.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut rng = crate::art::Rng::new(seed ^ 0x61_17);
    let mut picked: Vec<(usize, usize)> = Vec::new();
    for (v, x, y) in cands {
        if picked.len() >= glints {
            break;
        }
        if picked.iter().any(|p| (p.0 as f32 - x as f32).hypot(p.1 as f32 - y as f32) < size * 0.16) {
            continue;
        }
        picked.push((x, y));
        let len = size * rng.range(0.03, 0.065) * (v / 4.0).clamp(0.6, 1.3);
        star(cv, x as f32 + l.x0 as f32, y as f32 + l.y0 as f32, len, 0.85);
    }
}

/// A lens glint: long thin horizontal and vertical rays, short diagonals,
/// and a soft core.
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
        put(cx + k, cy - 1, v * 0.2);
        put(cx + k, cy + 1, v * 0.2);
        put(cx - 1, cy + k, v * 0.17);
        put(cx + 1, cy + k, v * 0.17);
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

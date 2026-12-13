//! The flow fields behind the liquid themes. The plates themselves are path
//! traced offline in Blender from the height maps made here (see
//! `art-src/liquid.py`) and built into the program.

use crate::rt;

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

/// Height maps for the offline renders, `n` pixels square, as 16-bit
/// greyscale (0 = lowest). The scale matches a 16:9 screen cropped from
/// the middle: `n * 9 / 16` pixels per screen height.
/// `sheet`: the molten sheet's folds. Otherwise mercury: ribbons and drops
/// (0 where there is no metal), and returns how tall, in pixels, 1.0 is.
pub fn heightmap(sheet: bool, n: usize, seed: u32) -> (Vec<u16>, f32) {
    let hf = n as f32 * 9.0 / 16.0;
    let mut out = vec![0.0f32; n * n];
    let amp;
    if sheet {
        let a = crate::art::Rng::new(seed as u64 ^ 0x5e7).range(0.25, 0.9) * if seed & 2 == 0 { 1.0 } else { -1.0 };
        let flow = Flow { seed: seed ^ 0x1100, k: 1.0, dir: (a.cos(), a.sin()) };
        let unit = 1.25 / hf;
        amp = hf * 0.045;
        rt::par_rows(&mut out, n, |row0, rows| {
            for (j, row) in rows.chunks_mut(n).enumerate() {
                let y = (row0 + j) as f32;
                for (i, o) in row.iter_mut().enumerate() {
                    let x = i as f32;
                    let v = flow.at(x * unit, y * unit);
                    // no wide flat swells: they mirror the lights as soft,
                    // out-of-focus blobs
                    let swell = 0.75 + 0.25 * (fbm(x * unit * 1.3 + 17.0, y * unit * 1.3, seed ^ 0x2b, 2) + 0.5).clamp(0.0, 1.0);
                    let ph = v * 2.8 * std::f32::consts::TAU;
                    *o = (0.5 + 0.5 * ph.sin()) * swell;
                }
            }
        });
    } else {
        let a = crate::art::Rng::new(seed as u64 ^ 0xf10).range(0.35, 1.2) * if seed & 1 == 0 { 1.0 } else { -1.0 };
        let flow = Flow { seed, k: 3.6, dir: (a.sin(), a.cos()) };
        let unit = 1.05 / hf;
        let base_r = hf * 0.019;
        amp = base_r * 1.45;
        let eps = 0.5;
        rt::par_rows(&mut out, n, |row0, rows| {
            for (j, row) in rows.chunks_mut(n).enumerate() {
                let y = (row0 + j) as f32;
                for (i, o) in row.iter_mut().enumerate() {
                    let x = i as f32;
                    let v = flow.at(x * unit, y * unit);
                    let gx = (flow.at((x + eps) * unit, y * unit) - flow.at((x - eps) * unit, y * unit)) / (2.0 * eps);
                    let gy = (flow.at(x * unit, (y + eps) * unit) - flow.at(x * unit, (y - eps) * unit)) / (2.0 * eps);
                    let g = gx.hypot(gy).max(1e-6);
                    let swell = 0.55 + 0.9 * (fbm(x * unit * 1.7 + 40.0, y * unit * 1.7, seed ^ 0x99, 2) + 0.5).clamp(0.0, 1.0);
                    let rad = base_r * swell;
                    let d = (v - v.round()).abs() / g;
                    if d < rad {
                        *o = (rad * rad - d * d).sqrt() / amp;
                    }
                }
            }
        });
        // drops
        let mut rng = crate::art::Rng::new(seed as u64 ^ 0xd1_0b);
        for _ in 0..(n * n / 160_000) {
            let (cx, cy) = (rng.range(0.0, n as f32), rng.range(0.0, n as f32));
            let r = base_r * rng.range(0.12, 0.55).powf(1.6) * 1.6;
            let ri = r.ceil() as i32 + 1;
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                    if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
                        continue;
                    }
                    let q = r * r - ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2));
                    if q > 0.0 {
                        let i = y as usize * n + x as usize;
                        out[i] = out[i].max(q.sqrt() / amp);
                    }
                }
            }
        }
    }
    (out.iter().map(|v| (v.clamp(0.0, 1.0) * 65535.0) as u16).collect(), amp)
}

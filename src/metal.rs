//! Ray-traced silver. Each stroke is a real 3D tube (its radius follows the
//! stroke's taper) lying on the picture plane; tubes are joined with a
//! smooth union, so where a branch leaves a stem the metal flows into it with
//! a small rounded fillet instead of a crease. Every pixel is sampled four
//! times; each sample is sphere-traced to the surface, reflected off it as
//! polished silver (Fresnel), traced again so the metal reflects itself, and
//! finally sees the studio in `rt::Env`. Ambient occlusion darkens the
//! crevices. A soft drop shadow, bloom and star glints finish it.
//!
//! This runs once per layout on every CPU core, and the finished scene is
//! cached on disk, so it costs nothing while the wallpaper runs.

use crate::canvas::Canvas;
use crate::rt::{self, v3, Env, Layer, V3};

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

/// How a piece is lit and finished.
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

#[derive(Clone, Copy)]
struct Seg {
    a: V3,
    d: V3,
    l2: f32,
    ra: f32,
    rb: f32,
    /// ra - rb, and l2 - (ra - rb)^2, for the round-cone distance.
    rr: f32,
    a2: f32,
    stroke: u32,
}

/// Exact distance to a "round cone": two spheres joined by the cone tangent
/// to both (after Inigo Quilez). Pieces of a stroke share their end spheres,
/// so a chain of them is smooth.
#[inline]
fn round_cone(p: V3, s: &Seg) -> f32 {
    let pa = p.sub(s.a);
    if s.a2 <= 1e-6 {
        // one sphere swallows the other
        let t = (pa.dot(s.d) / s.l2).clamp(0.0, 1.0);
        return pa.sub(s.d.mul(t)).len() - (s.ra + (s.rb - s.ra) * t);
    }
    let l2 = s.l2;
    let y = pa.dot(s.d);
    let z = y - l2;
    let q = pa.mul(l2).sub(s.d.mul(y));
    let x2 = q.dot(q);
    let y2 = y * y * l2;
    let z2 = z * z * l2;
    let k = s.rr.signum() * s.rr * s.rr * x2;
    let il2 = 1.0 / l2;
    if z.signum() * s.a2 * z2 > k {
        return (x2 + z2).sqrt() * il2 - s.rb;
    }
    if y.signum() * s.a2 * y2 < k {
        return (x2 + y2).sqrt() * il2 - s.ra;
    }
    ((x2 * s.a2 * il2).sqrt() + y * s.rr) * il2 - s.ra
}

/// The scene as the tracer sees it: segments bucketed in a 2D grid.
struct Scene {
    segs: Vec<Seg>,
    /// For each cell, the indices of segments that may be near it, sorted by
    /// stroke.
    cells: Vec<Vec<u32>>,
    gx0: f32,
    gy0: f32,
    cs: f32,
    gw: usize,
    gh: usize,
    /// Largest fillet radius.
    k: f32,
    /// Top of the tallest tube.
    zmax: f32,
}

#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// Subdivide a stroke along a Catmull-Rom curve through its points, finely
/// enough (relative to its width) that the joints between the straight
/// pieces don't show in the reflections.
fn resample(pts: &[(P, f32)]) -> Vec<(P, f32)> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n - 1 {
        let (p0, r0) = pts[i.saturating_sub(1)];
        let (p1, r1) = pts[i];
        let (p2, r2) = pts[i + 1];
        let (p3, r3) = pts[(i + 2).min(n - 1)];
        let len = (p2.0 - p1.0).hypot(p2.1 - p1.1);
        let step = (0.15 * r1.max(r2)).clamp(1.0, 4.0);
        let k = ((len / step).ceil() as usize).clamp(1, 64);
        for j in 0..k {
            let t = j as f32 / k as f32;
            let (t2, t3) = (t * t, t * t * t);
            let cr = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            // the radius follows a curve too, or every original point would
            // show as a step in the reflections
            let r = cr(r0, r1, r2, r3).max(r1.min(r2) * 0.5);
            out.push(((cr(p0.0, p1.0, p2.0, p3.0), cr(p0.1, p1.1, p2.1, p3.1)), r));
        }
    }
    out.push(pts[n - 1]);
    out
}

impl Scene {
    fn build(m: &Metal, size: f32) -> Scene {
        let k = (size * 0.009).clamp(1.5, 12.0);
        let mut segs = Vec::new();
        let mut zmax = 0.0f32;
        for (si, s) in m.strokes.iter().enumerate() {
            let pts = resample(&s.pts);
            for w in pts.windows(2) {
                let ((p, ra), (q, rb)) = (w[0], w[1]);
                let a = v3(p.0, p.1, s.z);
                let d = v3(q.0 - p.0, q.1 - p.1, 0.0);
                let (ra, rb) = (ra.max(0.05), rb.max(0.05));
                let l2 = d.dot(d).max(1e-6);
                let rr = ra - rb;
                segs.push(Seg { a, d, l2, ra, rb, rr, a2: l2 - rr * rr, stroke: si as u32 });
                zmax = zmax.max(s.z + ra.max(rb));
            }
        }
        let (bx0, by0, bx1, by1) = m.bounds();
        let cs = (size / 90.0).clamp(4.0, 24.0);
        let gx0 = bx0 - k - cs;
        let gy0 = by0 - k - cs;
        let gw = ((bx1 - gx0 + k + cs) / cs).ceil() as usize + 1;
        let gh = ((by1 - gy0 + k + cs) / cs).ceil() as usize + 1;
        let mut cells = vec![Vec::new(); gw * gh];
        for (i, s) in segs.iter().enumerate() {
            // every cell within reach of the tube, its fillet and one cell
            let e = s.ra.max(s.rb) + k + cs;
            let (x0, x1) = (s.a.x.min(s.a.x + s.d.x) - e, s.a.x.max(s.a.x + s.d.x) + e);
            let (y0, y1) = (s.a.y.min(s.a.y + s.d.y) - e, s.a.y.max(s.a.y + s.d.y) + e);
            let cx0 = ((x0 - gx0) / cs).floor().max(0.0) as usize;
            let cy0 = ((y0 - gy0) / cs).floor().max(0.0) as usize;
            let cx1 = (((x1 - gx0) / cs).floor() as usize).min(gw - 1);
            let cy1 = (((y1 - gy0) / cs).floor() as usize).min(gh - 1);
            for cy in cy0..=cy1 {
                for cx in cx0..=cx1 {
                    cells[cy * gw + cx].push(i as u32);
                }
            }
        }
        Scene { segs, cells, gx0, gy0, cs, gw, gh, k, zmax }
    }

    #[inline]
    fn cell(&self, x: f32, y: f32) -> Option<&[u32]> {
        let cx = ((x - self.gx0) / self.cs).floor();
        let cy = ((y - self.gy0) / self.cs).floor();
        if cx < 0.0 || cy < 0.0 || cx >= self.gw as f32 || cy >= self.gh as f32 {
            return None;
        }
        let c = &self.cells[cy as usize * self.gw + cx as usize];
        if c.is_empty() {
            None
        } else {
            Some(c)
        }
    }

    /// Signed distance to the metal (negative inside).
    fn sdf(&self, p: V3) -> f32 {
        let Some(list) = self.cell(p.x, p.y) else {
            // nothing within a cell's width
            return self.cs * 0.9;
        };
        let mut acc = f32::MAX;
        let mut acc_r = 1.0f32;
        let (mut cur, mut best, mut best_r) = (u32::MAX, f32::MAX, 1.0f32);
        let fold = |acc: &mut f32, acc_r: &mut f32, d: f32, r: f32| {
            if *acc == f32::MAX {
                *acc = d;
                *acc_r = r;
            } else {
                // the fillet is no wider than the thinner of the two strokes
                let k = (0.8 * acc_r.min(r)).clamp(0.4, self.k);
                if d < *acc {
                    *acc_r = r;
                }
                *acc = smin(*acc, d, k);
            }
        };
        for &i in list {
            let s = &self.segs[i as usize];
            if s.stroke != cur {
                if cur != u32::MAX {
                    fold(&mut acc, &mut acc_r, best, best_r);
                }
                cur = s.stroke;
                best = f32::MAX;
            }
            let d = round_cone(p, s);
            let t = (p.sub(s.a).dot(s.d) / s.l2).clamp(0.0, 1.0);
            let r = s.ra + (s.rb - s.ra) * t;
            if d < best {
                best = d;
                best_r = r;
            }
        }
        if cur != u32::MAX {
            fold(&mut acc, &mut acc_r, best, best_r);
        }
        acc
    }

    fn normal(&self, p: V3) -> V3 {
        let e = 0.2;
        let g = v3(
            self.sdf(v3(p.x + e, p.y, p.z)) - self.sdf(v3(p.x - e, p.y, p.z)),
            self.sdf(v3(p.x, p.y + e, p.z)) - self.sdf(v3(p.x, p.y - e, p.z)),
            self.sdf(v3(p.x, p.y, p.z + e)) - self.sdf(v3(p.x, p.y, p.z - e)),
        );
        // exactly between two mirrored strokes the gradient can vanish
        if g.len() < 1e-5 {
            v3(0.0, 0.0, 1.0)
        } else {
            g.norm()
        }
    }

    /// Sphere-trace from `o` along `d`; the hit point, if any.
    fn march(&self, o: V3, d: V3, max: f32) -> Option<V3> {
        let mut t = 0.0;
        for _ in 0..72 {
            let p = o.add(d.mul(t));
            if p.z > self.zmax + 1.0 && d.z >= 0.0 {
                return None;
            }
            if p.z < -self.zmax - 1.0 && d.z <= 0.0 {
                return None;
            }
            let s = self.sdf(p);
            if s < 0.03 {
                return Some(p);
            }
            t += s.max(0.05);
            if t > max {
                return None;
            }
        }
        None
    }

    /// Light leaving silver at `p` towards direction `-d`.
    fn shade(&self, env: &Env, p: V3, d: V3, depth: u32, jit: (f32, f32)) -> V3 {
        let n = self.normal(p);
        // a whisper of roughness, different for each sample
        let r = d.reflect(n).add(v3(jit.0, jit.1, 0.0)).norm();
        let f = rt::silver(-d.dot(n));
        let seen = if depth > 0 {
            match self.march(p.add(n.mul(0.6)), r, self.cs * 30.0) {
                Some(q) => self.shade(env, q, r, depth - 1, (0.0, 0.0)),
                None => env.at(r),
            }
        } else {
            env.at(r)
        };
        // ambient occlusion: how much metal crowds the space above the point
        let mut occ = 0.0;
        for i in 1..=4 {
            let h = i as f32 * 1.6;
            occ += (h - self.sdf(p.add(n.mul(h)))).max(0.0) / h * (0.5f32).powi(i - 1);
        }
        let ao = (1.0 - 0.45 * occ).clamp(0.25, 1.0);
        v3(seen.x * f.x * ao, seen.y * f.y * ao, seen.z * f.z * ao)
    }
}

impl Metal {
    pub fn new() -> Metal {
        Metal::default()
    }

    /// A stroke through `pts`, each point with its half width; `z` lifts it
    /// towards the viewer.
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
        let scene = Scene::build(self, size);
        let env = Env::studio(look.seed);
        // four samples a pixel on a rotated grid; where they disagree (edges,
        // sharp reflections) twelve more
        const SS: [(f32, f32); 4] = [(0.375, 0.125), (0.875, 0.375), (0.125, 0.625), (0.625, 0.875)];
        let top = scene.zmax + 2.0;
        let mut px = vec![(0u32, 0.0f32, 0.0f32); w * h];
        // returns (tone-mapped colour, raw luminance)
        let trace = |x: f32, y: f32, k: usize| -> Option<(V3, f32)> {
            let d = v3(0.0, 0.0, -1.0);
            let p = scene.march(v3(x, y, top), d, top * 2.0 + 2.0)?;
            let a = k as f32 * 2.399;
            let c = scene.shade(&env, p, d, 1, (a.cos() * 0.012, a.sin() * 0.012));
            if c.x.is_finite() && c.y.is_finite() && c.z.is_finite() {
                Some((rt::aces(c, 1.2), 0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z))
            } else {
                None
            }
        };
        rt::par_rows(&mut px, w, |row0, rows| {
            for (j, out) in rows.chunks_mut(w).enumerate() {
                let y = (row0 + j) as f32 + y0 as f32;
                for (i, o) in out.iter_mut().enumerate() {
                    let x = i as f32 + x0 as f32;
                    if scene.cell(x + 0.5, y + 0.5).is_none() && scene.cell(x, y).is_none() && scene.cell(x + 1.0, y + 1.0).is_none() {
                        continue;
                    }
                    let (mut sum, mut hits, mut n, mut raw) = (v3(0.0, 0.0, 0.0), 0usize, 0usize, 0.0f32);
                    let (mut lo, mut hi) = (f32::MAX, 0.0f32);
                    for (k, (sx, sy)) in SS.iter().enumerate() {
                        n += 1;
                        if let Some((c, l)) = trace(x + sx, y + sy, k) {
                            lo = lo.min(c.y);
                            hi = hi.max(c.y);
                            sum = sum.add(c);
                            raw += l;
                            hits += 1;
                        }
                    }
                    if hits > 0 && (hits < 4 || hi - lo > 0.12) {
                        for k in 0..12 {
                            let (sx, sy) = (((k % 4) as f32 + 0.5) / 4.0, ((k / 4) as f32 + 0.5 + (k % 4) as f32 * 0.25) / 3.0 % 1.0);
                            n += 1;
                            if let Some((c, l)) = trace(x + sx, y + sy, k + 4) {
                                sum = sum.add(c);
                                raw += l;
                                hits += 1;
                            }
                        }
                    }
                    if hits > 0 {
                        let c = sum.mul(1.0 / hits as f32);
                        let lum = raw / hits as f32;
                        *o = (rt::gamma(c), hits as f32 / n as f32, (lum - 1.2).max(0.0));
                    }
                }
            }
        });
        let layer = Layer {
            x0,
            y0,
            w,
            h,
            col: px.iter().map(|p| p.0).collect(),
            cov: px.iter().map(|p| p.1).collect(),
            hot: px.iter().map(|p| p.2).collect(),
        };
        drop(px);
        rt::composite(cv, &layer, size, look.shadow, look.glow, look.glints, look.seed);
    }
}

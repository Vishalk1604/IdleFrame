//! Cybersigilism artwork: mirrored, needle-sharp chrome linework built from
//! tapering curves, barbs and four-point stars. Everything is generated from a
//! seed, so each screen gets its own piece.

use crate::art::{gray, Rng};
use crate::canvas::Canvas;

type P = (f32, f32);

fn bez(a: P, b: P, c: P, d: P, t: f32) -> P {
    let u = 1.0 - t;
    let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (a.0 * k0 + b.0 * k1 + c.0 * k2 + d.0 * k3, a.1 * k0 + b.1 * k1 + c.1 * k2 + d.1 * k3)
}

/// How a stroke's width runs from its start to its tip.
#[derive(Clone, Copy)]
pub enum Taper {
    /// Thick at the root, needle tip.
    Blade,
    /// Needle at both ends.
    Spindle,
}

impl Taper {
    fn at(self, t: f32) -> f32 {
        match self {
            Taper::Blade => (1.0 - t).powf(1.15),
            Taper::Spindle => (std::f32::consts::PI * t).sin().max(0.0).powf(0.8),
        }
    }
}

/// Outline of a tapered curve as a polygon.
fn ribbon(a: P, b: P, c: P, d: P, width: f32, taper: Taper) -> Vec<P> {
    const N: usize = 36;
    let mut left = Vec::with_capacity(N * 2 + 2);
    let mut right = Vec::with_capacity(N + 1);
    for i in 0..=N {
        let t = i as f32 / N as f32;
        let p = bez(a, b, c, d, t);
        let (q0, q1) = (bez(a, b, c, d, (t - 0.01).max(0.0)), bez(a, b, c, d, (t + 0.01).min(1.0)));
        let (dx, dy) = (q1.0 - q0.0, q1.1 - q0.1);
        let l = dx.hypot(dy).max(1e-4);
        let w = width * taper.at(t) / 2.0;
        left.push((p.0 - dy / l * w, p.1 + dx / l * w));
        right.push((p.0 + dy / l * w, p.1 - dx / l * w));
    }
    right.reverse();
    left.extend(right);
    left
}

/// A tapered chrome stroke: dark body, bright leading edge.
fn blade(cv: &mut Canvas, a: P, b: P, c: P, d: P, width: f32, taper: Taper, shade: f32) {
    let body = ribbon(a, b, c, d, width, taper);
    cv.fill_poly(&body, gray(shade * 0.45), 255);
    let core = ribbon(a, b, c, d, width * 0.45, taper);
    cv.fill_poly(&core, gray(shade), 255);
    let n = body.len() / 2;
    for i in 1..n {
        cv.line_aa(body[i - 1].0, body[i - 1].1, body[i].0, body[i].1, gray((shade * 1.35).min(235.0)));
    }
}

/// The same stroke on both sides of the vertical axis `cx`.
fn pair(cv: &mut Canvas, cx: f32, a: P, b: P, c: P, d: P, width: f32, taper: Taper, shade: f32) {
    let m = |p: P| (cx + p.0, p.1);
    let n = |p: P| (cx - p.0, p.1);
    blade(cv, m(a), m(b), m(c), m(d), width, taper, shade);
    blade(cv, n(a), n(b), n(c), n(d), width, taper, shade);
}

/// Four-point star with pinched sides.
pub fn spark(cv: &mut Canvas, x: f32, y: f32, rx: f32, ry: f32, col: u32) {
    let mut pts = Vec::with_capacity(64);
    for k in 0..4 {
        let dir = |k: usize| [(0.0, -ry), (rx, 0.0), (0.0, ry), (-rx, 0.0)][k % 4];
        let (p, q) = (dir(k), dir(k + 1));
        for i in 0..16 {
            let t = i as f32 / 16.0;
            let u = 1.0 - t;
            // control point near the centre pulls the sides inwards
            let c = ((p.0 + q.0) * 0.08, (p.1 + q.1) * 0.08);
            pts.push((x + p.0 * u * u + c.0 * 2.0 * u * t + q.0 * t * t, y + p.1 * u * u + c.1 * 2.0 * u * t + q.1 * t * t));
        }
    }
    cv.fill_poly(&pts, col, 255);
}

fn diamond(cv: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, col: u32) {
    let p = [(cx, cy - ry), (cx + rx, cy), (cx, cy + ry), (cx - rx, cy)];
    for i in 0..4 {
        let (a, b) = (p[i], p[(i + 1) % 4]);
        cv.line_aa(a.0, a.1, b.0, b.1, col);
    }
}

/// A mirrored sigil: a spine, a few families of sweeping thorns with barbs,
/// and stars. `s` is half its height.
pub fn crest(cv: &mut Canvas, cx: f32, cy: f32, s: f32, seed: u64, shade: f32) {
    let mut r = Rng::new(seed ^ 0x51_61_1);
    let w = s * 0.05;
    // spine
    blade(cv, (cx, cy), (cx, cy - s * 0.35), (cx, cy - s * 0.7), (cx, cy - s * 1.15), w * 1.5, Taper::Blade, shade);
    blade(cv, (cx, cy), (cx, cy + s * 0.35), (cx, cy + s * 0.75), (cx, cy + s * 1.25), w * 1.3, Taper::Blade, shade);
    // main horns sweeping out and curling back
    for k in 0..4 {
        let up = if k % 2 == 0 { -1.0 } else { 1.0 };
        let y0 = cy + up * s * r.range(0.02, 0.32);
        let reach = s * r.range(0.45, 0.95) * if k < 2 { 1.0 } else { 0.7 };
        let lift = s * r.range(0.25, 0.8);
        let a = (0.0, y0);
        let b = (reach * 0.95, y0 - up * s * 0.12);
        let c = (reach * 1.05, y0 + up * lift * 0.55);
        let d = (reach * r.range(0.35, 0.75), y0 + up * lift);
        pair(cv, cx, a, b, c, d, w * r.range(0.8, 1.25), Taper::Blade, shade * r.range(0.8, 1.0));
        // barbs thrown off the horn
        for j in 0..3 {
            let t = 0.28 + 0.22 * j as f32 + r.range(-0.05, 0.05);
            let p = bez(a, b, c, d, t);
            let q = bez(a, b, c, d, (t + 0.03).min(1.0));
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            let l = dx.hypot(dy).max(1e-4);
            let (nx, ny) = (dy / l * up, -dx / l * up);
            let len = s * r.range(0.10, 0.28);
            let tip = (p.0 + nx * len + dx / l * len * 0.4, p.1 + ny * len + dy / l * len * 0.4);
            pair(cv, cx, p, (p.0 + nx * len * 0.55, p.1 + ny * len * 0.55), tip, (tip.0 + dx / l * len * 0.35, tip.1 + dy / l * len * 0.35), w * 0.45, Taper::Blade, shade * 0.85);
        }
    }
    // long hairline whips
    for _ in 0..3 {
        let y0 = cy + s * r.range(-0.5, 0.5);
        let up = if r.f() < 0.5 { -1.0 } else { 1.0 };
        let reach = s * r.range(0.7, 1.35);
        pair(cv, cx, (s * 0.03, y0), (reach * 0.5, y0 + up * s * 0.45), (reach * 0.8, y0 - up * s * 0.35), (reach, y0 + up * s * r.range(0.1, 0.5)), w * 0.22, Taper::Spindle, shade * 0.75);
    }
    spark(cv, cx, cy, s * 0.13, s * 0.34, gray((shade * 1.4).min(235.0)));
    spark(cv, cx, cy - s * 1.15, s * 0.05, s * 0.1, gray(shade));
    for side in [-1.0, 1.0] {
        spark(cv, cx + side * s * 0.62, cy, s * 0.045, s * 0.09, gray(shade * 0.9));
    }
    diamond(cv, cx, cy, s * 0.42, s * 0.62, gray(shade * 0.35));
}

/// Barbed vine along a curve, thorns alternating sides.
fn vine(cv: &mut Canvas, r: &mut Rng, a: P, b: P, c: P, d: P, width: f32, size: f32, shade: f32) {
    blade(cv, a, b, c, d, width, Taper::Spindle, shade);
    for i in 1..11 {
        let t = i as f32 / 11.5 + r.range(-0.02, 0.02);
        let p = bez(a, b, c, d, t);
        let q = bez(a, b, c, d, (t + 0.02).min(1.0));
        let (dx, dy) = (q.0 - p.0, q.1 - p.1);
        let l = dx.hypot(dy).max(1e-4);
        let (tx, ty) = (dx / l, dy / l);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let (nx, ny) = (-ty * side, tx * side);
        let len = size * r.range(0.45, 1.3) * (std::f32::consts::PI * t).sin().max(0.25);
        let tip = (p.0 + nx * len - tx * len * 0.9, p.1 + ny * len - ty * len * 0.9);
        blade(cv, p, (p.0 + nx * len * 0.7, p.1 + ny * len * 0.7), (p.0 + nx * len - tx * len * 0.2, p.1 + ny * len - ty * len * 0.2), tip, width * 0.75, Taper::Blade, shade);
    }
}

/// Thorn vines creeping in from the top and bottom, clear of `quiet_left`.
pub fn thorns(cv: &mut Canvas, seed: u64, quiet_right: bool) {
    let mut r = Rng::new(seed ^ 0x7402);
    let (w, h) = (cv.w as f32, cv.h as f32);
    let s = w.min(h);
    let x = |f: f32| if quiet_right { w * (1.0 - f) } else { w * f };
    for k in 0..4 {
        let j = k as f32;
        let a = (x(1.04), h * (0.02 + 0.11 * j));
        let d = (x(0.42 + 0.1 * j + r.range(-0.05, 0.05)), h * r.range(0.04, 0.34));
        let (b, c) = ((x(0.85), h * r.range(0.28, 0.6)), (x(0.62), h * r.range(-0.12, 0.1)));
        vine(cv, &mut r, a, b, c, d, s * 0.011, s * 0.06, 112.0 - 18.0 * j);
    }
    for k in 0..4 {
        let j = k as f32;
        let a = (x(1.04), h * (0.98 - 0.12 * j));
        let d = (x(0.36 + 0.09 * j + r.range(-0.05, 0.05)), h * r.range(0.7, 0.98));
        let (b, c) = ((x(0.82), h * r.range(0.45, 0.72)), (x(0.6), h * r.range(0.92, 1.12)));
        vine(cv, &mut r, a, b, c, d, s * 0.012, s * 0.065, 118.0 - 18.0 * j);
    }
    vine(cv, &mut r, (x(0.99), h * -0.05), (x(0.86), h * 0.3), (x(1.02), h * 0.66), (x(0.88), h * 1.05), s * 0.014, s * 0.08, 130.0);
    for _ in 0..7 {
        let sz = r.range(0.008, 0.03) * s;
        spark(cv, x(r.range(0.4, 0.92)), h * r.range(0.08, 0.92), sz * 0.5, sz, gray(r.range(70.0, 170.0)));
    }
}

/// Mirrored wings: fans of long hooked blades around a small crest.
pub fn wings(cv: &mut Canvas, cx: f32, cy: f32, s: f32, seed: u64) {
    let mut r = Rng::new(seed ^ 0x5E4A);
    const N: usize = 9;
    for i in (0..N).rev() {
        let f = i as f32 / (N - 1) as f32; // 0 = top feather
        let len = s * (1.55 - 0.85 * f) * r.range(0.93, 1.07);
        let a = (s * 0.05, cy - s * 0.12 + s * 0.32 * f);
        let b = (len * 0.30, cy - s * (0.55 - 0.62 * f));
        let c = (len * 0.72, cy - s * (1.05 - 1.15 * f));
        let d = (len, cy - s * (0.82 - 1.55 * f));
        let shade = 150.0 - 80.0 * f;
        pair(cv, cx, a, b, c, d, s * (0.085 - 0.035 * f), Taper::Blade, shade);
        // hooked barb under each feather
        let p = bez(a, b, c, d, 0.55);
        pair(cv, cx, p, (p.0 + s * 0.02, p.1 + s * 0.16), (p.0 + s * 0.13, p.1 + s * 0.2), (p.0 + s * 0.24, p.1 + s * 0.08), s * 0.018, Taper::Blade, shade * 0.8);
    }
    crest(cv, cx, cy, s * 0.52, seed, 170.0);
}

/// A radiating star inside pointed diamonds.
pub fn nova(cv: &mut Canvas, cx: f32, cy: f32, s: f32, seed: u64) {
    let mut r = Rng::new(seed ^ 0x40FA);
    for (k, f) in [1.05, 0.82, 0.56].iter().enumerate() {
        diamond(cv, cx, cy, s * f * 0.78, s * f, gray(28.0 + 16.0 * k as f32));
    }
    // needle rays, mirrored in four
    for i in 0..9 {
        let a = 0.08 + i as f32 * 0.172 + r.range(-0.03, 0.03);
        let len = s * r.range(0.55, 1.3);
        let bend = r.range(-0.22, 0.22);
        for (mx, my) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            let at = |d: f32, o: f32| (cx + mx * d * (a + o).sin(), cy - my * d * (a + o).cos());
            blade(cv, at(s * 0.10, 0.0), at(len * 0.4, bend), at(len * 0.7, -bend), at(len, 0.0), s * r.range(0.012, 0.03), Taper::Blade, r.range(70.0, 130.0));
        }
    }
    spark(cv, cx, cy, s * 0.34, s * 1.25, gray(52.0));
    spark(cv, cx, cy, s * 0.95, s * 0.2, gray(52.0));
    // hooked horns curling round the core, mirrored up and down
    for up in [-1.0f32, 1.0] {
        for (reach, lift, shade) in [(0.62, 0.78, 165.0), (0.82, 0.42, 130.0)] {
            let (reach, lift) = (s * reach * r.range(0.9, 1.1), s * lift * r.range(0.9, 1.1));
            let (a, b) = ((0.0, cy + up * s * 0.1), (reach * 0.9, cy + up * s * 0.04));
            let (c, d) = ((reach * 1.05, cy + up * lift * 0.7), (reach * 0.42, cy + up * lift));
            pair(cv, cx, a, b, c, d, s * 0.045, Taper::Blade, shade);
            let p = bez(a, b, c, d, 0.5);
            pair(cv, cx, p, (p.0 + s * 0.14, p.1), (p.0 + s * 0.22, p.1 + up * s * 0.06), (p.0 + s * 0.27, p.1 + up * s * 0.22), s * 0.022, Taper::Blade, shade * 0.85);
        }
    }
    spark(cv, cx, cy, s * 0.17, s * 0.72, gray(165.0));
    spark(cv, cx, cy, s * 0.085, s * 0.34, gray(232.0));
    for (dx, dy) in [(0.0, -1.3), (0.0, 1.3), (1.02, 0.0), (-1.02, 0.0)] {
        spark(cv, cx + dx * s, cy + dy * s, s * 0.04, s * 0.075, gray(160.0));
    }
}

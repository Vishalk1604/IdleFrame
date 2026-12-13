//! Cybersigilism artwork: mirrored, needle-sharp linework built from tapering
//! curves, barbs and four-point stars, rendered as polished chrome by
//! `metal`. Pieces are built around (0, 0) with a half height of about 1 and
//! then scaled into whatever room the layout leaves; everything comes from a
//! seed, so each screen gets its own piece.

use crate::art::Rng;
use crate::metal::{Metal, P};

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
    /// Needle at both ends, fullest in the middle.
    Spindle,
    /// Needle at both ends, fullest a third of the way along (a thorn).
    Thorn,
    /// Even width, closing quickly at both ends (a cross's arm).
    Bar,
}

impl Taper {
    fn at(self, t: f32) -> f32 {
        match self {
            Taper::Blade => (1.0 - t).powf(1.1) * (t * 14.0).min(1.0).max(0.55),
            Taper::Spindle => (std::f32::consts::PI * t).sin().max(0.0).powf(0.75),
            Taper::Bar => (std::f32::consts::PI * t).sin().max(0.0).powf(0.12),
            Taper::Thorn => {
                if t < 0.3 {
                    (t / 0.3).powf(0.6)
                } else {
                    ((1.0 - t) / 0.7).powf(1.2)
                }
            }
        }
    }
}

/// A tapered Bézier stroke. `width` is the full width at its widest.
pub fn blade(m: &mut Metal, a: P, b: P, c: P, d: P, width: f32, taper: Taper, z: f32) {
    const N: usize = 40;
    let pts: Vec<(P, f32)> = (0..=N)
        .map(|i| {
            let t = i as f32 / N as f32;
            (bez(a, b, c, d, t), width * 0.5 * taper.at(t))
        })
        .collect();
    m.stroke(&pts, z);
}

/// A straight tapered stroke.
pub fn needle(m: &mut Metal, a: P, d: P, width: f32, taper: Taper, z: f32) {
    let l = |t: f32| (a.0 + (d.0 - a.0) * t, a.1 + (d.1 - a.1) * t);
    blade(m, a, l(0.33), l(0.66), d, width, taper, z);
}

/// The same stroke on both sides of the vertical axis x = 0.
fn pair(m: &mut Metal, a: P, b: P, c: P, d: P, width: f32, taper: Taper, z: f32) {
    let f = |p: P| (-p.0, p.1);
    blade(m, a, b, c, d, width, taper, z);
    blade(m, f(a), f(b), f(c), f(d), width, taper, z);
}

/// Four-point chrome star: a long vertical and a shorter horizontal spindle.
pub fn spark(m: &mut Metal, x: f32, y: f32, rx: f32, ry: f32, z: f32) {
    let w = rx.min(ry) * 0.42;
    needle(m, (x, y - ry), (x, y + ry), w, Taper::Spindle, z);
    needle(m, (x - rx, y), (x + rx, y), w * 0.9, Taper::Spindle, z + w * 0.05);
}

fn diamond(m: &mut Metal, cx: f32, cy: f32, rx: f32, ry: f32, col: u32) {
    let p = [(cx, cy - ry), (cx + rx, cy), (cx, cy + ry), (cx - rx, cy)];
    for i in 0..4 {
        m.hair(p[i], p[(i + 1) % 4], col);
    }
}

/// Point and unit tangent of a curve at t.
fn along(a: P, b: P, c: P, d: P, t: f32) -> (P, P) {
    let p = bez(a, b, c, d, t);
    let q = bez(a, b, c, d, (t + 0.01).min(1.0));
    let o = bez(a, b, c, d, (t - 0.01).max(0.0));
    let (dx, dy) = (q.0 - o.0, q.1 - o.1);
    let l = dx.hypot(dy).max(1e-5);
    (p, (dx / l, dy / l))
}

/// Hooked barbs thrown off a curve; `side` picks which way they lean.
fn barbs(m: &mut Metal, r: &mut Rng, k: [P; 4], ts: &[f32], len: f32, width: f32, side: f32, z: f32, mirrored: bool) {
    for &t in ts {
        let (p, (tx, ty)) = along(k[0], k[1], k[2], k[3], t);
        let (nx, ny) = (-ty * side, tx * side);
        let l = len * r.range(0.7, 1.25);
        let mid = (p.0 + nx * l * 0.6 + tx * l * 0.1, p.1 + ny * l * 0.6 + ty * l * 0.1);
        let tip = (p.0 + nx * l + tx * l * 0.55, p.1 + ny * l + ty * l * 0.55);
        let hook = (tip.0 + tx * l * 0.35 - nx * l * 0.12, tip.1 + ty * l * 0.35 - ny * l * 0.12);
        if mirrored {
            pair(m, p, mid, tip, hook, width, Taper::Blade, z);
        } else {
            blade(m, p, mid, tip, hook, width, Taper::Blade, z);
        }
    }
}

/// A mirrored sigil: a lozenge core on a spine with vertebrae, sweeping
/// horns with barbs, hairline whips and stars.
pub fn crest(seed: u64) -> Metal {
    let mut m = Metal::new();
    crest_into(&mut m, seed, 1.0, 0.0);
    m
}

fn crest_into(m: &mut Metal, seed: u64, s: f32, cy: f32) {
    let mut r = Rng::new(seed ^ 0x51_61_1);
    let w = s * 0.05;
    let y = |v: f32| cy + v * s;
    diamond(m, 0.0, cy, s * 0.46, s * 0.7, 0x2a2a2a);
    diamond(m, 0.0, cy, s * 0.3, s * 0.46, 0x1e1e1e);
    // spine
    needle(m, (0.0, y(-0.1)), (0.0, y(-1.22)), w * 1.5, Taper::Blade, s * 0.03);
    needle(m, (0.0, y(0.1)), (0.0, y(1.3)), w * 1.35, Taper::Blade, s * 0.03);
    // vertebrae: small paired spikes along the spine, shrinking outwards
    for i in 0..5 {
        let f = i as f32 / 4.0;
        for up in [-1.0f32, 1.0] {
            let y0 = cy + up * s * (0.5 + 0.15 * i as f32);
            let len = s * (0.2 - 0.12 * f);
            pair(m, (0.0, y0), (len * 0.5, y0 - up * len * 0.05), (len * 0.9, y0 - up * len * 0.4), (len, y0 - up * len * 0.95), w * 0.55, Taper::Blade, s * 0.02);
        }
    }
    // main horns sweeping out and curling back
    for k in 0..4 {
        let up = if k % 2 == 0 { -1.0 } else { 1.0 };
        let y0 = cy + up * s * r.range(0.04, 0.3);
        let reach = s * r.range(0.55, 0.98) * if k < 2 { 1.0 } else { 0.72 };
        let lift = s * r.range(0.3, 0.8);
        let a = (s * 0.04, y0);
        let b = (reach * 0.95, y0 - up * s * 0.14);
        let c = (reach * 1.08, y0 + up * lift * 0.55);
        let d = (reach * r.range(0.35, 0.7), y0 + up * lift);
        pair(m, a, b, c, d, w * r.range(0.95, 1.35), Taper::Blade, s * 0.012);
        barbs(m, &mut r, [a, b, c, d], &[0.3, 0.52, 0.74], s * 0.2, w * 0.5, up, s * 0.006, true);
    }
    // long hairline whips
    for _ in 0..3 {
        let y0 = cy + s * r.range(-0.55, 0.55);
        let up = if r.f() < 0.5 { -1.0 } else { 1.0 };
        let reach = s * r.range(0.75, 1.3);
        pair(m, (s * 0.05, y0), (reach * 0.5, y0 + up * s * 0.45), (reach * 0.8, y0 - up * s * 0.35), (reach, y0 + up * s * r.range(0.1, 0.5)), w * 0.3, Taper::Spindle, 0.0);
    }
    // the core: a fat lozenge crossed by a short bar
    needle(m, (0.0, y(-0.5)), (0.0, y(0.5)), s * 0.17, Taper::Spindle, s * 0.06);
    needle(m, (-s * 0.26, cy), (s * 0.26, cy), s * 0.075, Taper::Spindle, s * 0.075);
    spark(m, 0.0, y(-1.22), s * 0.06, s * 0.13, s * 0.04);
    for side in [-1.0, 1.0] {
        spark(m, side * s * 0.66, cy, s * 0.05, s * 0.1, s * 0.03);
    }
}

/// Barbed vine along a curve, thorns alternating sides.
fn vine(m: &mut Metal, r: &mut Rng, k: [P; 4], width: f32, size: f32, z: f32) {
    vine_n(m, r, k, width, size, z, 12);
}

fn vine_n(m: &mut Metal, r: &mut Rng, k: [P; 4], width: f32, size: f32, z: f32, n: usize) {
    blade(m, k[0], k[1], k[2], k[3], width, Taper::Spindle, z);
    for i in 1..n {
        let t = i as f32 / (n as f32 + 0.5) + r.range(-0.02, 0.02) * (12.0 / n as f32);
        let (p, (tx, ty)) = along(k[0], k[1], k[2], k[3], t);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let (nx, ny) = (-ty * side, tx * side);
        let len = size * r.range(0.5, 1.3) * (std::f32::consts::PI * t).sin().max(0.3);
        let tip = (p.0 + nx * len - tx * len * 0.85, p.1 + ny * len - ty * len * 0.85);
        blade(m, p, (p.0 + nx * len * 0.7, p.1 + ny * len * 0.7), (p.0 + nx * len - tx * len * 0.2, p.1 + ny * len - ty * len * 0.2), tip, width * 0.8, Taper::Blade, z + width * 0.1);
    }
}

/// Thorn vines creeping in from both side edges, mirrored, leaving the
/// middle of a `w`×`h` screen clear. Built in screen pixels, one piece per
/// side (so each is rendered over only its own part of the screen).
pub fn thorns(w: f32, h: f32, seed: u64) -> [Metal; 2] {
    let mut out = [Metal::new(), Metal::new()];
    let mut r = Rng::new(seed ^ 0x7402);
    let s = w.min(h);
    let reach = (w * 0.24).min(h * 0.5);
    for (si, side) in [false, true].into_iter().enumerate() {
        let m = &mut out[si];
        let x = |f: f32| if side { w - f * reach } else { f * reach };
        let mut r2 = Rng::new(seed ^ 0x7402 ^ 77);
        for k in 0..3 {
            let j = k as f32;
            let a = (x(-0.05), h * (0.04 + 0.14 * j));
            let d = (x(0.75 + 0.18 * j + r2.range(-0.08, 0.08)), h * r2.range(0.04, 0.3));
            let (b, c) = ((x(0.35), h * r2.range(0.3, 0.55)), (x(0.75), h * r2.range(-0.1, 0.1)));
            vine(m, &mut r2, [a, b, c, d], s * 0.013, s * 0.06, s * 0.004 * j);
        }
        for k in 0..3 {
            let j = k as f32;
            let a = (x(-0.05), h * (0.96 - 0.14 * j));
            let d = (x(0.7 + 0.2 * j + r2.range(-0.08, 0.08)), h * r2.range(0.72, 0.97));
            let (b, c) = ((x(0.4), h * r2.range(0.45, 0.7)), (x(0.8), h * r2.range(0.92, 1.1)));
            vine(m, &mut r2, [a, b, c, d], s * 0.014, s * 0.065, s * 0.004 * j);
        }
        // one long stem down the edge
        vine(m, &mut r2, [(x(0.12), h * -0.05), (x(0.45), h * 0.3), (x(-0.05), h * 0.66), (x(0.3), h * 1.05)], s * 0.017, s * 0.08, s * 0.012);
        let sz = s * 0.03;
        spark(m, x(0.62), h * 0.5, sz * 0.45, sz, s * 0.02);
    }
    for _ in 0..4 {
        let sz = r.range(0.01, 0.022) * s;
        let fx = r.range(0.1, 0.9);
        let si = (r.f() < 0.5) as usize;
        let sx = if si == 0 { fx * reach } else { w - fx * reach };
        spark(&mut out[si], sx, h * r.range(0.15, 0.85), sz * 0.45, sz, s * 0.01);
    }
    out
}

/// Mirrored wings: fans of long hooked blades around a small crest.
pub fn wings(seed: u64) -> Metal {
    let mut m = Metal::new();
    let mut r = Rng::new(seed ^ 0x5E4A);
    const N: usize = 9;
    for i in (0..N).rev() {
        let f = i as f32 / (N - 1) as f32; // 0 = top feather
        let len = (1.55 - 0.85 * f) * r.range(0.93, 1.07);
        let a = (0.06, -0.12 + 0.32 * f);
        let b = (len * 0.30, -(0.55 - 0.62 * f));
        let c = (len * 0.72, -(1.05 - 1.15 * f));
        let d = (len, -(0.82 - 1.55 * f));
        let z = 0.03 * (1.0 - f);
        pair(&mut m, a, b, c, d, 0.085 - 0.035 * f, Taper::Blade, z);
        // a hooked barb under each feather and a thorn on top of the long ones
        let p = bez(a, b, c, d, 0.55);
        pair(&mut m, p, (p.0 + 0.02, p.1 + 0.16), (p.0 + 0.13, p.1 + 0.2), (p.0 + 0.24, p.1 + 0.08), 0.022, Taper::Blade, z + 0.004);
        if i < 4 {
            let q = bez(a, b, c, d, 0.35);
            pair(&mut m, q, (q.0 + 0.03, q.1 - 0.1), (q.0 + 0.1, q.1 - 0.16), (q.0 + 0.2, q.1 - 0.15), 0.018, Taper::Blade, z + 0.004);
        }
    }
    crest_into(&mut m, seed, 0.52, 0.0);
    m
}

/// A radiating star inside pointed diamonds.
pub fn nova(seed: u64) -> Metal {
    let mut m = Metal::new();
    let mut r = Rng::new(seed ^ 0x40FA);
    for (k, f) in [1.05, 0.82, 0.56].iter().enumerate() {
        let g = 0x22 + 0x0c * k as u32;
        diamond(&mut m, 0.0, 0.0, f * 0.78, *f, g << 16 | g << 8 | g);
    }
    // needle rays, mirrored in four
    for i in 0..8 {
        let a = 0.1 + i as f32 * 0.19 + r.range(-0.03, 0.03);
        let len = r.range(0.6, 1.3);
        let bend = r.range(-0.2, 0.2);
        let width = r.range(0.016, 0.034);
        for (mx, my) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            let at = |d: f32, o: f32| (mx * d * (a + o).sin(), -my * d * (a + o).cos());
            blade(&mut m, at(0.1, 0.0), at(len * 0.4, bend), at(len * 0.7, -bend), at(len, 0.0), width, Taper::Blade, 0.0);
        }
    }
    // the cross: long vertical and horizontal spindles
    needle(&mut m, (0.0, -1.32), (0.0, 1.32), 0.07, Taper::Spindle, 0.02);
    needle(&mut m, (-1.0, 0.0), (1.0, 0.0), 0.055, Taper::Spindle, 0.018);
    // hooked horns curling round the core, mirrored up and down
    for up in [-1.0f32, 1.0] {
        for (reach, lift, z) in [(0.62, 0.78, 0.035), (0.84, 0.42, 0.025)] {
            let (reach, lift) = (reach * r.range(0.9, 1.1), lift * r.range(0.9, 1.1));
            let (a, b) = ((0.0, up * 0.1), (reach * 0.9, up * 0.04));
            let (c, d) = ((reach * 1.05, up * lift * 0.7), (reach * 0.42, up * lift));
            pair(&mut m, a, b, c, d, 0.05, Taper::Blade, z);
            barbs(&mut m, &mut r, [a, b, c, d], &[0.45, 0.7], 0.2, 0.022, -up, z + 0.003, true);
        }
    }
    needle(&mut m, (0.0, -0.62), (0.0, 0.62), 0.2, Taper::Spindle, 0.07);
    needle(&mut m, (-0.3, 0.0), (0.3, 0.0), 0.09, Taper::Spindle, 0.08);
    for (dx, dy) in [(0.0, -1.42), (0.0, 1.42), (1.1, 0.0), (-1.1, 0.0)] {
        spark(&mut m, dx, dy, 0.045, 0.085, 0.03);
    }
    m
}

/// A thin chrome blade for the stats: a needle running from `a` to `b`,
/// thickest a third of the way along, with a small star at its root.
pub fn rule(m: &mut Metal, a: P, b: P, width: f32) {
    needle(m, a, b, width, Taper::Thorn, 0.0);
    let sz = width * 2.6;
    spark(m, a.0, a.1, sz * 0.5, sz, width * 0.3);
}

/// Mirrored thorn bracket at a corner: `dir` is (+1/-1, +1/-1) pointing
/// away from the box.
pub fn bracket(m: &mut Metal, x: f32, y: f32, len: f32, dir: (f32, f32)) {
    let w = len * 0.09;
    needle(m, (x, y), (x - dir.0 * len, y), w, Taper::Blade, 0.0);
    needle(m, (x, y), (x, y - dir.1 * len * 0.6), w, Taper::Blade, 0.0);
    let p = (x + dir.0 * len * 0.05, y + dir.1 * len * 0.05);
    blade(m, p, (p.0 + dir.0 * len * 0.25, p.1 + dir.1 * len * 0.05), (p.0 + dir.0 * len * 0.45, p.1 + dir.1 * len * 0.25), (p.0 + dir.0 * len * 0.5, p.1 + dir.1 * len * 0.55), w * 0.8, Taper::Blade, w * 0.1);
}

/// A ring of chrome.
fn ring(m: &mut Metal, cx: f32, cy: f32, r: f32, width: f32, z: f32) {
    const N: usize = 72;
    let pts: Vec<(P, f32)> = (0..=N)
        .map(|i| {
            let a = i as f32 / N as f32 * std::f32::consts::TAU;
            ((cx + r * a.cos(), cy + r * a.sin()), width * 0.5)
        })
        .collect();
    m.stroke(&pts, z);
}

/// The end of one arm of a gothic cross, pointing along `dir` from `p`:
/// a spike with scrolls curling back either side, or a trefoil of rings.
fn terminal(m: &mut Metal, r: &mut Rng, p: P, dir: P, s: f32, style: u32, z: f32) {
    let (dx, dy) = dir;
    let (nx, ny) = (-dy, dx);
    let at = |f: f32, g: f32| (p.0 + dx * f * s + nx * g * s, p.1 + dy * f * s + ny * g * s);
    match style {
        0 => {
            // fleur: a spike and two curling scrolls
            needle(m, at(-0.05, 0.0), at(0.42, 0.0), s * 0.11, Taper::Blade, z + s * 0.01);
            for side in [-1.0f32, 1.0] {
                blade(m, at(-0.02, 0.0), at(0.12, side * 0.2), at(0.3, side * 0.26), at(0.22, side * 0.08), s * 0.07, Taper::Blade, z);
                blade(m, at(0.16, side * 0.13), at(0.06, side * 0.3), at(-0.12, side * 0.24), at(-0.1, side * 0.12), s * 0.045, Taper::Blade, z);
            }
            spark(m, at(0.5, 0.0).0, at(0.5, 0.0).1, s * 0.05, s * 0.05, z + s * 0.02);
        }
        1 => {
            // trefoil: three rings, a bead and a point
            for (f, g) in [(0.2, 0.0), (0.08, -0.13), (0.08, 0.13)] {
                let c = at(f, g);
                ring(m, c.0, c.1, s * 0.085, s * 0.035, z);
            }
            needle(m, at(0.25, 0.0), at(0.5, 0.0), s * 0.06, Taper::Blade, z);
        }
        _ => {
            // flared spikes, like thorns
            needle(m, at(-0.05, 0.0), at(0.55, 0.0), s * 0.13, Taper::Blade, z + s * 0.01);
            for side in [-1.0f32, 1.0] {
                let l = r.range(0.25, 0.35);
                blade(m, at(0.0, 0.0), at(0.1, side * 0.1), at(0.2, side * 0.2), at(l, side * 0.3), s * 0.06, Taper::Blade, z);
            }
        }
    }
}

/// An ornate gothic cross, about 2 tall around (0, 0): flared and scrolled
/// arms, a thorned ring round the crossing, filigree along the shaft.
pub fn gothic_cross(seed: u64) -> Metal {
    let mut m = Metal::new();
    let mut r = Rng::new(seed ^ 0xC2055);
    let w = r.range(0.085, 0.12);
    let cy = -0.38;
    let arm = r.range(0.55, 0.72);
    let style = (seed % 3) as u32;
    // shaft and crossbar, with a thin inlay along each
    needle(&mut m, (0.0, -0.95), (0.0, 1.0), w, Taper::Bar, 0.0);
    needle(&mut m, (-arm, cy), (arm, cy), w, Taper::Bar, 0.0);
    // spines all along the arms, leaning outwards, and beads between them
    let arms: [(P, P); 4] = [((0.0, cy), (0.0, -0.95)), ((0.0, cy), (0.0, 1.0)), ((0.0, cy), (-arm, cy)), ((0.0, cy), (arm, cy))];
    for (a, b) in arms {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        let (tx, ty) = (dx / len, dy / len);
        let (nx, ny) = (-ty, tx);
        let steps = (len / 0.09) as usize;
        for i in 2..steps {
            let f = i as f32 / steps as f32;
            let p = (a.0 + dx * f, a.1 + dy * f);
            if i % 4 == 0 {
                ring(&mut m, p.0, p.1, w * 0.62, w * 0.22, w * 0.05);
                continue;
            }
            let l = w * r.range(0.9, 1.6) * if i % 2 == 0 { 1.0 } else { 0.7 };
            for side in [-1.0f32, 1.0] {
                let (sx, sy) = (nx * side, ny * side);
                let root = (p.0 + sx * w * 0.35, p.1 + sy * w * 0.35);
                let tip = (root.0 + sx * l + tx * l * 0.7, root.1 + sy * l + ty * l * 0.7);
                blade(&mut m, root, (root.0 + sx * l * 0.5, root.1 + sy * l * 0.5), (tip.0 - tx * l * 0.2, tip.1 - ty * l * 0.2), tip, w * 0.32, Taper::Blade, 0.0);
            }
        }
    }
    // arm ends
    for (p, d, k) in [((0.0, -0.95), (0.0, -1.0), 0.8), ((0.0, 1.0), (0.0, 1.0), 1.0), ((-arm, cy), (-1.0, 0.0), 0.8), ((arm, cy), (1.0, 0.0), 0.8)] {
        terminal(&mut m, &mut r, p, d, 0.42 * k, style, w * 0.1);
    }
    // the ring round the crossing, with thorns
    if seed % 4 != 3 {
        let rr = arm * r.range(0.48, 0.6);
        ring(&mut m, 0.0, cy, rr, w * 0.38, w * 0.15);
        ring(&mut m, 0.0, cy, rr * 0.8, w * 0.14, w * 0.2);
        let n = 12;
        for i in 0..n {
            let a = (i as f32 + 0.5) / n as f32 * std::f32::consts::TAU;
            let (ca, sa) = (a.cos(), a.sin());
            let p = (ca * rr, cy + sa * rr);
            let l = rr * 0.28;
            blade(&mut m, p, (p.0 + ca * l * 0.5, p.1 + sa * l * 0.5), (p.0 + ca * l * 0.9 - sa * l * 0.2, p.1 + sa * l * 0.9 + ca * l * 0.2), (p.0 + ca * l - sa * l * 0.45, p.1 + sa * l + ca * l * 0.45), w * 0.3, Taper::Blade, w * 0.1);
        }
    }
    // filigree: mirrored scrolls hugging the lower shaft
    let mut y = cy + 0.35;
    while y < 0.75 {
        let s = r.range(0.14, 0.2);
        pair(&mut m, (0.0, y), (s * 0.9, y + s * 0.05), (s * 1.1, y + s * 0.8), (s * 0.35, y + s * 0.6), w * 0.32, Taper::Blade, w * 0.05);
        pair(&mut m, (s * 0.35, y + s * 0.6), (s * 0.1, y + s * 0.45), (s * 0.15, y + s * 0.3), (s * 0.35, y + s * 0.35), w * 0.2, Taper::Blade, w * 0.05);
        y += s * 1.25;
    }
    // thorns down the upper shaft and arms
    for i in 0..3 {
        let t = 0.2 + 0.2 * i as f32;
        let yy = cy - 0.12 - t * 0.5;
        pair(&mut m, (w * 0.3, yy), (w * 1.2, yy - 0.02), (w * 1.8, yy - 0.06), (w * 2.3, yy - 0.14), w * 0.3, Taper::Blade, 0.0);
    }
    // a set stone at the crossing
    ring(&mut m, 0.0, cy, w * 1.05, w * 0.3, w * 0.2);
    spark(&mut m, 0.0, cy, w * 0.55, w * 0.85, w * 0.35);
    m
}

/// A full-screen spread of chrome for the offline renders, laid out in
/// pixels on an `n`×`n` square (the app shows the middle of it, cut to the
/// screen's shape): gothic crosses of many sizes, small sigils, thorn vines
/// and stars, spread over the whole frame rather than one centrepiece.
/// `kind`: 0 sigil, 1 seraph, 2 nova.
pub fn spread(kind: u32, n: f32, seed: u64) -> Metal {
    let mut out = Metal::new();
    let mut r = Rng::new(seed ^ 0x5B4EAD ^ kind as u64 * 0x9E37);
    let base = n / 3840.0;
    // (x, y, height in px of a 3840 frame, which piece). The middle 56 % of
    // the square is what every screen shape sees, so the big pieces sit there,
    // off centre; smaller ones gather round them and thin out to the edges.
    let mut spots: Vec<(f32, f32, f32, u32)> = vec![
        (0.3, 0.44, 1650.0, 0),
        (0.72, 0.58, 1250.0, if kind == 0 { 0 } else { 2 }),
        (0.52, 0.3, 700.0, 1),
        (0.14, 0.7, 640.0, 0),
        (0.86, 0.3, 720.0, 1),
        (0.5, 0.74, 560.0, 0),
    ];
    for _ in 0..16 {
        let (x, y) = (r.range(0.04, 0.96), r.range(0.04, 0.96));
        spots.push((x, y, r.range(170.0, 380.0), if r.f() < 0.75 { 0 } else { 1 }));
    }
    for (k, &(x, y, h, what)) in spots.iter().enumerate() {
        // each theme its own arrangement
        let (x, y) = match kind {
            1 => (1.0 - x, y),
            2 => (x, 1.0 - y),
            _ => (x, y),
        };
        let sd = seed + k as u64 * 31 + kind as u64 * 1009;
        let mut m = match (what, kind) {
            (2, 1) => wings(sd),
            (2, 2) => nova(sd),
            (1, _) => crest(sd),
            _ => gothic_cross(sd),
        };
        let tilt = if k < 2 { r.range(-0.12, 0.12) } else { r.range(-0.35, 0.35) };
        m.rotate(tilt);
        let (_, y0, _, y1) = m.bounds();
        m.place(base * h / (y1 - y0), x * n, y * n);
        out.append(m);
    }
    // thorn vines winding between the pieces
    for i in 0..4 {
        let y0 = r.range(0.15, 0.85) * n;
        let y1 = r.range(0.15, 0.85) * n;
        let lr = i % 2 == 0;
        let (xa, xd) = if lr { (-0.05 * n, 1.05 * n) } else { (1.05 * n, -0.05 * n) };
        let k = [(xa, y0), (n * r.range(0.2, 0.45), y0 + r.range(-0.45, 0.45) * n), (n * r.range(0.55, 0.8), y1 + r.range(-0.45, 0.45) * n), (xd, y1)];
        let wv = base * r.range(10.0, 17.0);
        vine_n(&mut out, &mut r, k, wv * 0.8, base * 60.0, 0.0, 34);
    }
    for _ in 0..30 {
        let s = base * r.range(16.0, 46.0);
        spark(&mut out, r.range(0.0, n), r.range(0.0, n), s * 0.45, s, s * 0.1);
    }
    out
}

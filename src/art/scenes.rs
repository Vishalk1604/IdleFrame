//! Procedural scenes designed around the clear areas of the desktop.
use super::{fbm, gray, hash, vnoise};
use crate::{
    canvas::Canvas,
    layout::MonitorLayout,
    rt::{par_rows, smooth},
};
use std::f32::consts::TAU;

fn center(l: &MonitorLayout) -> (f32, f32, f32) {
    let h = if l.portrait {
        l.space_above()
    } else {
        l.h as f32
    };
    (l.w as f32 * 0.5, h * 0.5, h.min(l.w as f32))
}

/// An eclipsed graphite disc above a slit of light. Distances are in
/// logical pixels so the penumbra and etched arcs stay in proportion.
pub fn axis(cv: &mut Canvas, l: &MonitorLayout) {
    let (cx, cy, height) = center(l);
    let k = 1080. / height;
    let w = cv.w as usize;
    par_rows(&mut cv.px, w, |first, rows| {
        for (j, row) in rows.chunks_mut(w).enumerate() {
            let y = (j + first) as f32 + 0.5;
            let v = (y - cy) * k + 52.;
            for (i, p) in row.iter_mut().enumerate() {
                let u = (i as f32 + 0.5 - cx) * k;
                let d = (u * u + v * v).sqrt();
                let edge = d - 292.;
                let light = (0.5 - 0.0012 * u - 0.0013 * v).clamp(0., 1.);
                let grain = hash(i as i32, y as i32, 21) - 0.5;
                let halo = (-edge.max(0.) / 68.).exp();
                let outer = 6. + light * (halo * 67. + 78. * halo.powi(8));
                let lit = light.powi(3) * (-edge.abs() / 32.).exp();
                let mut x = outer + (4. + 32. * lit - outer) * smooth(-0.6 * k, 0.6 * k, -edge);
                x += 186. * light * (-edge.abs() / 2.).exp();
                let floor = smooth(-k, k, v - 324.);
                x += floor * (1. - smooth(324., 510., v)) * 13.;
                x += (-u.abs() / 135.).exp()
                    * (115. * (-(v - 324.).abs() / k).exp()
                        + 22. * (-(v - 324.).abs() / 26.).exp());
                *p = gray(x + grain * (2. + x * 0.065));
            }
        }
    });
    let u = 1. / k;
    for (rad, shade) in [(321., 54.), (329., 29.), (393., 40.)] {
        cv.ring(cx, cy - 52. * u, rad * u, u.max(1.), 1., gray(shade));
    }
    for t in [0.115f32, 0.62, 0.742] {
        let (s, c) = (TAU * t).sin_cos();
        cv.ring(
            cx + 393. * u * s,
            cy - 52. * u - 393. * u * c,
            2. * u,
            4. * u,
            1.,
            0xc0c0c0,
        );
    }
}

/// Architectural pleats. Each crease casts a long soft shadow over the
/// next leaf. The opposite half stays quiet for the narrow text column.
pub fn fold(cv: &mut Canvas, l: &MonitorLayout) {
    let (_, cy, height) = center(l);
    let w = cv.w as usize;
    let mirror = l
        .widgets
        .iter()
        .filter(|(_, r)| r.x + r.w / 2 > l.w / 2)
        .count()
        > l.widgets.len() / 2;
    let k = 1080. / height;
    let cx = w as f32 * if l.portrait { 0.5 } else { 0.715 };
    par_rows(&mut cv.px, w, |first, rows| {
        for (j, row) in rows.chunks_mut(w).enumerate() {
            let y = (j + first) as f32 + 0.5;
            for (i, p) in row.iter_mut().enumerate() {
                let x = if mirror { w - i - 1 } else { i };
                let u = (x as f32 + 0.5 - cx) * k;
                let v = (y - cy) * k;
                let mut value = 9.;
                for n in 0..13 {
                    let t = n as f32;
                    let (s, c) = (-0.98 + t * 0.099).sin_cos();
                    let a = u * c + v * s;
                    let b = v * c - u * s;
                    let crease = a - (-330. + t * 47.);
                    let top = b + 280. - t * 9.;
                    let distance = crease.min(top);
                    if distance < -190. {
                        continue;
                    }
                    let face = 10.
                        + (1. - smooth(0., 113., crease)) * 66.
                        + (1. - smooth(0., 240., top)) * 19.;
                    let face = face * (0.55 + 0.45 * (t * 0.65).cos().abs())
                        + 55. * (-distance.abs() / 1.3).exp();
                    value *= 1. - 0.88 * (distance.min(0.) / 38.).exp();
                    value += (face - value) * smooth(-k * 0.65, k * 0.65, distance);
                }
                let grain = hash(i as i32, y as i32, 291) - 0.5;
                *p = gray(7. + (value - 7.) * (1. - smooth(315., 620., v)) + grain * 3.);
            }
        }
    });
}

fn rgb(r: f32, g: f32, b: f32) -> u32 {
    let ch = |v: f32| v.clamp(0., 255.) as u32;
    ch(r) << 16 | ch(g) << 8 | ch(b)
}

/// Integrate luminous curtains into columns, then reflect them in a lake.
/// Using a separate source for water keeps the reflection free of widgets.
pub fn aurora(cv: &mut Canvas, l: &MonitorLayout) {
    let (w, h) = (cv.w as usize, cv.h as usize);
    let horizon = if l.portrait {
        (l.space_above() * 0.77) as usize
    } else {
        (h as f32 * 0.655) as usize
    };
    let sky = horizon.max(1);
    let mut cols = vec![[(0f32, 0f32, 0f32); 5]; w];
    let mut skyline = vec![[0.; 3]; w];
    for (i, col) in cols.iter_mut().enumerate() {
        let u = i as f32 / w as f32;
        for (n, fold) in col.iter_mut().enumerate() {
            let t = n as f32;
            let x = u * 8. + t * 0.74;
            let drift = 0.11 * (x + 1.).sin()
                + 0.06 * (x * 2.5 + t * 0.5).sin()
                + 0.055 * (fbm(x * 2., t, 11, 4) - 0.5);
            let hem = 0.67 - t * 0.085 + drift;
            let rays = 0.45 + 0.89 * fbm(u * 128., t, 5, 4) + 0.24 * vnoise(u * 780., t, 25);
            let tint = 0.5 + 0.5 * (x * 1.7 + 2.).sin();
            *fold = (
                hem,
                rays * (0.35 + 0.65 * (x * 0.9).sin().abs()) / (1. + 0.5 * t),
                tint,
            );
        }
        for n in 0..3 {
            let rock = fbm(u * (7. + n as f32 * 4.), n as f32, 56, 8);
            let edge = (u - 0.46).abs() * 1.7;
            skyline[i][n] = (0.965 - 0.29 * edge - 0.37 * (rock - 0.38) + n as f32 * 0.082).min(1.);
        }
    }
    let (top, water) = cv.px.split_at_mut(w * sky);
    par_rows(top, w, |first, rows| {
        for (j, row) in rows.chunks_mut(w).enumerate() {
            let line = j + first;
            let v = line as f32 / sky as f32;
            for (i, p) in row.iter_mut().enumerate() {
                let mut r = 3. + v * v * 23.;
                let mut g = 5. + v * v * 39.;
                let mut b = 12. + v * v * 49.;
                for &(hem, amp, tint) in &cols[i] {
                    let d = hem - v;
                    let strength = amp * smooth(-0.018, 0.046, d) * (-d.max(0.) * 7.).exp();
                    r += strength * (17. + 47. * tint);
                    g += strength * (128. - 74. * tint);
                    b += strength * (91. + 37. * tint);
                }
                let noise = hash(i as i32, line as i32, 52);
                let star = if noise > 0.9989 {
                    hash(i as i32, line as i32, 383).powi(3) * 215.
                } else {
                    0.
                };
                let light = star + noise * 2. - 1.;
                let mut color = rgb(r + light, g + light, b + light);
                for (n, edge) in skyline[i].iter().enumerate() {
                    let d = (v - *edge) * sky as f32;
                    if d > -1. {
                        let m = 1. - n as f32 * 0.32;
                        color = crate::canvas::mix(
                            color,
                            rgb(13. * m, 25. * m, 34. * m),
                            (255. * (d + 0.5).clamp(0., 1.)) as u32,
                        );
                    }
                }
                *p = color;
            }
        }
    });
    par_rows(water, w, |first, rows| {
        for (j, row) in rows.chunks_mut(w).enumerate() {
            let dy = (first + j) as f32;
            let v = dy / (h - sky) as f32;
            for (i, p) in row.iter_mut().enumerate() {
                let ripples = vnoise(i as f32 * 0.024, dy * 0.6, 76) - 0.5;
                let offset = ((dy * 1.32 + (3. + v * 99.) * ripples).abs() as usize).min(sky - 1);
                let c = top[(sky - 1 - offset) * w + i];
                let reflect = (0.44 + 0.25 * ripples) * (1. - smooth(0.19, 1., v));
                *p = crate::canvas::mix(0x030609, c, (255. * reflect) as u32);
            }
        }
    });
}

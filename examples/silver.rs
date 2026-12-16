//! Offline artwork. Run cargo run --release --example silver, or append
//! -- 960 target for quick proofs. The desktop only decodes the finished JPEGs.
#[path = "silver/gothic.rs"]
mod gothic;
use image::{codecs::jpeg::JpegEncoder, GrayImage};
use std::f32::consts::PI;
use std::fs::File;

fn bell(x: f32) -> f32 {
    (-x * x).exp()
}
fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// A row of luminous panels in a black studio. The lower edge of each
// strip is sharp, the upper edge feathers out into the ceiling.
fn strip(x: f32, width: f32) -> f32 {
    bell(x / if x < 0. { width } else { width * 0.12 })
}
fn studio(x: f32, y: f32, z: f32) -> f32 {
    let a = y + 0.22 * x - 0.09 * z;
    4. + 48. * bell((a + 0.56) * 3.)
        + 210. * strip(a + 0.39, 0.18)
        + 150. * strip(a + 0.32, 0.022)
        + 94. * strip(0.61 - a, 0.15)
        + 225. * strip(x + 0.81, 0.08) * smooth(0.5 - y)
        + 240. * strip(0.84 - x, 0.04) * smooth(0.8 + y)
        + 98. * bell((x - 0.38) * 8.) * bell((y + 0.78) * 6.)
}
fn chrome(x: f32, y: f32, z: f32) -> f32 {
    studio(2. * x * z, 2. * y * z, 2. * z * z - 1.) + 120. * (1. - z).powi(5)
}
fn tide(x: f32, y: f32) -> f32 {
    // Floating droplet and its reflection.
    let a = x / 0.134;
    let b = (y + 0.169) / 0.134;
    let rr = a * a + b * b;
    if rr < 1. {
        let z = (1. - rr).sqrt();
        return chrome(a, b, z) + 95. * bell((b - 0.42 + 0.08 * a) * 34.) * z;
    }
    let v = y - 0.067;
    let sy = v * (2.65 - 1.3 * v);
    let sx = x + 0.018 * (13. * sy + 2. * x).sin() * x;
    let r = (sx * sx + sy * sy).sqrt();
    let angle = sy.atan2(sx);
    let p = r * 32. + 3.5 * (r * 4.).sin() + 0.28 * (angle * 4. + 4. * r).sin() * smooth(r * 3.);
    let slope =
        (p.sin() + 0.20 * (2. * p + 0.7).sin() + 0.06 * (3. * p + 1.1).sin()) / (1. + r * r);
    let h = slope * angle.sin() + 0.06 * (8. * x + 4. * sy).sin();
    let u = slope * angle.cos();
    let light = 4.
        + 27. * bell((h + 0.43) * 3.)
        + 195. * strip(h + 0.26 - 0.14 * u, 0.16)
        + 134. * strip(h + 0.18 - 0.14 * u, 0.018)
        + 145. * strip(0.52 - h + u * 0.2, 0.12)
        + 172. * strip(u + 0.49, 0.12)
        + 82. * strip(0.55 - u, 0.05);
    let reflected = bell((x + 0.052 * (p * 1.8).sin()) * 10.) * bell((v - 0.093) * 13.);
    let falloff = bell(r * 1.02) * smooth((0.46 + v) * 3.8) * smooth(r * 9.);
    3. + (light * (1. - 0.85 * reflected) + 30. * reflected) * falloff
        + 12. * bell(x * 3.) * bell(v * 5.)
}

fn veil(x: f32, y: f32) -> f32 {
    // A series of overlapping, curled edges. Change the separation and
    // reflection direction along each fold so the highlights wind around it.
    let mut c = 4.;
    for i in (0..8).rev() {
        let t = i as f32;
        let a = 3.8 * x + 0.48 * t - 0.95;
        let edge =
            0.37 - t * 0.109 - 0.22 * x + 0.145 * a.sin() + 0.048 * (6.5 * x - t * 0.41).sin();
        let v = y - edge;
        if v < 0. {
            continue;
        }
        let w = 0.016 + 0.126 * (a * 0.7 + 1.7 * t).cos().powi(2);
        let p = (v / w).sqrt();
        let shine = 0.5 + 0.5 * (x * 4.4 + 1.6 * t).cos();
        let z = 0.17 + 0.43 * shine;
        let m = 0.22 + 0.78 * (5.2 * x + 2. * t + 1.3 * p).sin().powi(2);
        let field = 172. * bell(23. * p)
            + 58. * bell(3.9 * p)
            + (182. * strip(p - z, 0.24)
                + 236. * strip(p - z - 0.056, 0.024)
                + 80. * strip(z + 0.19 - p, 0.08))
                * m
            + 73. * strip(1.02 - p, 0.45) * shine
            + 46. * strip(1.12 - p, 0.04);
        c = 3. + field + 27. * bell((p - 1.32) * 2.) * shine;
    }
    2. + c * bell(1.75 * y + 0.35 * x)
}

// Right half of a symmetrical calligraphic mark. Each cubic has a
// varying radius. Rasterise the upper envelope of its swept spheres.
fn emblem(n: usize, name: &str) -> Vec<f32> {
    let mut height = vec![0f32; n * n];
    let k = n as f32 / 1920.;
    let mut pen = |xy: [f32; 8], width: f32, bias: f32| {
        let length: f32 = (0..3)
            .map(|j| (xy[j * 2] - xy[j * 2 + 2]).hypot(xy[j * 2 + 1] - xy[j * 2 + 3]))
            .sum();
        let steps = if name == "vesper" {
            (1400. * k) as usize
        } else {
            (length * k * 1.55).max(8.) as usize
        };
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let q = 1. - t;
            let at = |j: usize| {
                (xy[j] * q * q * q
                    + 3. * xy[j + 2] * q * q * t
                    + 3. * xy[j + 4] * q * t * t
                    + xy[j + 6] * t * t * t)
                    * k
            };
            let x = at(0).abs();
            let y = at(1) + n as f32 * 0.5;
            let radius = if width < 0. {
                -width * k
            } else {
                (width * (PI * t).sin().max(0.).powf(1.35) * (1. + bias * (t - 0.5)) * k).max(0.2)
            };
            for row in (y - radius) as usize..=(y + radius) as usize {
                let v = radius * radius - (row as f32 - y).powi(2);
                for col in (x - radius) as usize..=(x + radius) as usize {
                    let h = &mut height[row * n + col];
                    *h = h.max(v - (col as f32 - x).powi(2));
                }
            }
        }
    };
    match name {
        "reliquary" => gothic::reliquary(&mut pen),
        "nocturne" => gothic::nocturne(&mut pen),
        _ => vesper(&mut pen),
    }
    height.iter_mut().for_each(|v| *v = v.sqrt());
    height
}

fn vesper(pen: &mut dyn FnMut([f32; 8], f32, f32)) {
    for (line, w, b) in [
        ([0., -421., -12., -191., 108., -140., 0., 48.], 18., 0.6),
        ([0., -353., 69., -154., 241., -169., 12., 67.], 7., 0.3),
        (
            [0., -106., 110., -185., 359., -119., 538., -359.],
            19.,
            -0.55,
        ),
        ([9., 69., 78., -119., 323., -44., 482., -271.], 9., 0.5),
        ([28., -27., 168., -175., 331., -270., 384., -417.], 6., -0.4),
        (
            [159., -126., 260., -177., 277., -297., 232., -328.],
            8.,
            0.4,
        ),
        ([181., -341., 327., -252., 65., -77., 33., -174.], 3.2, 0.),
        (
            [154., -113., 303., -185., 446., -74., 618., -221.],
            4.,
            -0.6,
        ),
        ([277., -150., 444., -169., 361., -5., 535., -36.], 6., -1.),
        ([434., -212., 372., -81., 269., -23., 153., -34.], 11., -0.5),
        ([358., -158., 273., -4., 404., 3., 474., 98.], 4., -1.),
        ([11., 251., 21., -38., 284., 42., 369., -124.], 15., -0.3),
        ([19., 143., 165., -65., 334., 122., 443., -15.], 6., 0.4),
        ([23., 228., 62., 23., 248., 72., 288., -56.], 5., 0.6),
        ([331., -95., 273., 86., 133., 67., 273., 261.], 11., -0.3),
        ([219., 47., 145., 126., 159., 222., 212., 278.], 4., -0.6),
        ([194., 98., 279., 78., 356., 60., 410., 178.], 3., -0.3),
        ([277., 33., 378., 4., 273., 132., 391., 202.], 5., -0.4),
        ([0., 408., 18., 195., 164., 209., 122., 20.], 9., 0.5),
        ([0., 439., 0., 191., 3., 52., 88., -28.], 13., 0.2),
        ([0., 375., 27., 181., 162., 251., 198., 101.], 4., 0.5),
        ([10., 310., 75., 146., 111., 104., 69., 57.], 5., 0.3),
        ([0., -259., 33., -129., 143., -70., 234., -221.], 4., 0.),
        ([2., -156., 40., -57., 1., -67., 0., 162.], 6., -0.2),
        ([65., -86., 151., -49., 149., 68., 59., 170.], 3., 0.),
        (
            [192., -106., 388., -194., 409., -289., 465., -423.],
            3.,
            -0.6,
        ),
        ([232., -88., 414., -182., 487., -55., 559., -149.], 4., -0.4),
        ([22., 310., 81., 188., 80., 303., 144., 327.], 4., -0.4),
        ([122., 34., 145., 117., 64., 190., 93., 232.], 4., -0.7),
        ([211., 124., 258., 13., 376., 147., 466., 109.], 3., -0.4),
        ([0., -139., 28., -245., 123., -228., 92., -337.], 5., 0.3),
        ([0., -229., 67., -143., 142., -339., 172., -352.], 3., 0.3),
    ] {
        pen(line, w, b);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let size = args.next().map(|s| s.parse().unwrap()).unwrap_or(3840usize);
    let dir = args.next().unwrap_or_else(|| "assets/art".into());
    let only = args.next();
    for name in ["tide", "veil", "vesper", "reliquary", "nocturne"] {
        if only
            .as_ref()
            .is_some_and(|a| !a.split(',').any(|k| k == name))
        {
            continue;
        }
        let samples = if size < 2000 { 2 } else { 3 };
        let n = size * samples;
        let heights = if matches!(name, "vesper" | "reliquary" | "nocturne") {
            emblem(n, name)
        } else {
            vec![]
        };
        let mut img = GrayImage::new(size as u32, size as u32);
        let workers = std::thread::available_parallelism().unwrap().get();
        std::thread::scope(|scope| {
            for (block, chunk) in img.chunks_mut(size * size.div_ceil(workers)).enumerate() {
                let h = &heights;
                scope.spawn(move || {
                    for (i, out) in chunk.iter_mut().enumerate() {
                        let mut sum = 0.;
                        for j in 0..samples * samples {
                            let u = (i % size) * samples + j % samples;
                            let v =
                                (i / size + block * size.div_ceil(workers)) * samples + j / samples;
                            let x = ((u as f32 + 0.5) / n as f32 - 0.5) * 16. / 9.;
                            let y = ((v as f32 + 0.5) / n as f32 - 0.5) * 16. / 9.;
                            sum += match name {
                                "tide" => tide(x, y),
                                "veil" => veil(x, y),
                                _ => {
                                    let col = u.abs_diff(n / 2);
                                    let idx = v * n + col;
                                    if h[idx] > 0. {
                                        let dx = if col == 0 {
                                            0.
                                        } else {
                                            (h[idx - 1] - h[idx + 1]) * 0.5
                                        };
                                        let dy = (h[idx - n] - h[idx + n]) * 0.5;
                                        let z = (1. + dx * dx + dy * dy).sqrt().recip();
                                        36. + 1.62 * chrome(dx * z, dy * z, z)
                                    } else {
                                        let r = x.hypot(y);
                                        if name == "nocturne" {
                                            let d = x.hypot(y + 0.219);
                                            3. + 24. * bell(d * 4.)
                                                + 55. * bell((d - 0.20) * 640.)
                                                + 20. * bell((d - 0.214) * 880.)
                                                + 18. * bell((d - 0.084) * 700.)
                                        } else if name == "reliquary" {
                                            let v = y + 0.049;
                                            let a = x.atan2(v);
                                            let d = x.hypot(v);
                                            let glass = (a * 12.).cos().abs();
                                            3. + bell(d * 4.) * (14. + 20. * glass.powi(2))
                                                + 22. * bell((d - 0.316) * 870.)
                                        } else {
                                            3. + 24. * bell(r * 4.)
                                                + 30. * bell((r - 0.286) * 1200.)
                                                + 15. * bell((r - 0.313) * 900.)
                                        }
                                    }
                                }
                            }
                            .min(255.);
                        }
                        *out = (sum / (samples * samples) as f32).round() as u8;
                    }
                });
            }
        });
        let file = File::create(format!("{dir}/{name}.jpg")).unwrap();
        JpegEncoder::new_with_quality(file, 97)
            .encode_image(&img)
            .unwrap();
    }
}

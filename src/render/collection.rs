//! Alternate clock faces and telemetry for the second collection.
use super::*;
use std::f32::consts::TAU;

impl P<'_, '_> {
    pub(super) fn collection_clock(&mut self, r: Rect, time: &str, ampm: &str) {
        let (u, x, y) = (self.u, r.x as f32, r.y as f32);
        let now = self.fr.now;
        let sec = if self.fr.cfg.show_seconds {
            now.format("%S").to_string()
        } else {
            String::new()
        };
        let date = now.format("%a    %d %b %Y").to_string().to_uppercase();
        let (h, m) = time.split_once(':').unwrap();
        let cx = x + r.w as f32 / 2.;
        if self.scene == Scene::Axis {
            self.centre(cx, y + 25. * u, 12., &date, self.c.dim);
            let size =
                145. * (365. * u / self.f.measure(Face::Display, 145. * u, time, 0.)).min(1.);
            self.disp_center(cx, y + 145. * u, size, time, self.c.text);
            self.centre(
                cx,
                y + 182. * u,
                14.,
                format!("{sec}   {ampm}").trim(),
                self.c.accent,
            );
            return;
        }
        if self.scene == Scene::Fold {
            let col = self.c.dim;
            let mid = x + 207. * u;
            let size =
                158. * (162. * u / self.f.measure(Face::Display, 158. * u, "00", 0.)).min(1.);
            self.disp_center(x + 94. * u, y + 132. * u, size, h, self.c.text);
            self.disp_center(x + 320. * u, y + 132. * u, size, m, col);
            let drift = 25. * u;
            self.cv.line_aa(
                mid - drift,
                y + 139. * u,
                mid + drift,
                y + 21. * u,
                self.c.accent,
            );
            self.mono(x + 18. * u, y + 173. * u, 13., &date, self.c.dim);
            self.mono_r(
                x + 399. * u,
                y + 173. * u,
                12.,
                &format!("{}  {}", ampm, sec),
                self.c.accent,
            );
            return;
        }
        let size = 139. * (405. * u / self.f.measure(Face::Display, 139. * u, time, 0.)).min(1.);
        let width = self.f.measure(Face::Display, size * u, time, 0.);
        let base = y + 125. * u;
        let face = self.skin;
        let cap = self.f.cap_height(Face::Display, size * u).max(1.);
        self.f.draw_fill(
            self.cv,
            Face::Display,
            size * u,
            cx - width / 2.,
            base,
            time,
            0.,
            &|gx, gy| {
                let d = (base - gy as f32) / cap;
                match face {
                    Skin::Flow => {
                        let v = d + 0.07 * ((gx as f32 - cx) / (43. * u)).sin();
                        art::gray(
                            142. + 89. * v + 41. * (v * TAU).cos()
                                - 82. * (-((v - 0.43) * 12.).powi(2)).exp(),
                        )
                    }
                    Skin::Horizon => mix(0x8bbfbc, 0xf0ffff, (255. * d.clamp(0., 1.)) as u32),
                    _ => art::gray(147. + 105. * d),
                }
            },
        );
        let tail = format!("{sec}  {ampm}");
        if !tail.trim().is_empty() {
            self.mono(
                cx + width / 2. + 9. * u,
                base,
                13.,
                tail.trim(),
                self.c.accent,
            );
        }
        self.f.draw_center(
            self.cv,
            Face::Mono,
            12. * u,
            cx,
            y + 167. * u,
            &date,
            self.c.dim,
            3. * u,
        );
        if face == Skin::Gothic {
            for s in [-1., 1.] {
                let a = cx + 130. * u * s;
                let b = cx + 238. * u * s;
                let v = y + 163. * u;
                self.cv.fill_poly(
                    &[
                        (a, v),
                        (a + s * 20. * u, v - 2. * u),
                        (b, v),
                        (a + s * 20. * u, v + 2. * u),
                    ],
                    self.c.dim,
                    255,
                );
                self.cv.fill_poly(
                    &[
                        (a, v),
                        (a + s * 9. * u, v - 8. * u),
                        (a + s * 17. * u, v),
                        (a + s * 9. * u, v + 8. * u),
                    ],
                    self.c.text,
                    255,
                );
            }
        }
    }

    /// The same readings feed a full-width scale, vertical traces or a
    /// radial figure. Missing sensor values keep their own placeholders.
    pub(super) fn device(&mut self, r: Rect, gpu: bool) {
        let (u, x, y) = (self.u, r.x as f32, r.y as f32);
        let s = self.fr.snap;
        let cfg = self.fr.cfg;
        let (key, model, load, heat, power, clock, awake) = if gpu {
            let Some(g) = s.gpu.as_ref() else {
                self.instrument_header(r, "GPU", "NOT DETECTED");
                self.mono(
                    x + 16. * u,
                    y + 88. * u,
                    13.,
                    "NO NVIDIA GPU / NVML",
                    self.c.label,
                );
                return;
            };
            (
                "GPU",
                short_gpu(&g.name),
                g.usage,
                g.temp,
                g.power,
                g.clock_core.map(|v| v as f32),
                g.awake,
            )
        } else {
            (
                "CPU",
                short_cpu(&s.cpu_name),
                s.cpu_usage,
                s.cpu_temp,
                s.cpu_power,
                s.cpu_freq_mhz,
                true,
            )
        };
        self.instrument_header(r, key, &model);
        let fraction = load.map_or(0., |v| (v / 100.).clamp(0., 1.));
        let value = opt(load, 0);
        let note = if awake { "LOAD %" } else { "ASLEEP" };
        let mid = x + 68. * u;
        let cy = y + 93. * u;
        let gothic = self.skin == Skin::Gothic;
        if gothic {
            // Pointed lancets light in sequence around a central number.
            let count = if self.scene == Scene::Reliquary {
                16
            } else {
                12
            };
            for i in 0..count {
                let angle = i as f32 * TAU / count as f32;
                let (sn, cs) = angle.sin_cos();
                let at = |a: f32, b: f32| (mid + u * (a * sn + b * cs), cy + u * (b * sn - a * cs));
                let tip = if i % 3 == 0 || self.scene == Scene::Reliquary {
                    57.
                } else {
                    49.
                };
                let points = [at(34., 0.), at(41., -5.), at(tip, 0.), at(41., 5.)];
                let fill = (fraction * count as f32 - i as f32).clamp(0., 1.);
                self.cv.fill_poly(
                    &points,
                    mix(self.c.line, self.c.accent, (255. * fill) as u32),
                    255,
                );
                if self.scene == Scene::Reliquary {
                    self.cv.loop_aa(&points, u, self.c.dim);
                }
            }
            self.disp_center(mid, cy + 5. * u, 31., &value, self.c.text);
            self.centre(mid, cy + 18. * u, 8., note, self.c.dim);
        } else {
            self.disp_center(
                mid,
                y + 91. * u,
                if fraction >= 0.995 { 54. } else { 67. },
                &value,
                self.c.text,
            );
            self.centre(mid, y + 111. * u, 10., note, self.c.dim);
        }
        for (i, (title, measurement, unit, col)) in [
            (
                "TEMP",
                opt(heat.map(|v| temp(cfg, v)), 0),
                temp_unit(cfg),
                temp_color(self.c, heat),
            ),
            ("POWER", opt(power, 1), "W", self.c.text),
            (
                "CLOCK",
                opt(clock.map(|v| v / 1000.), 2),
                "GHZ",
                self.c.text,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let center = x + (183. + i as f32 * 95.) * u;
            self.centre(center, y + 53. * u, 10., title, self.c.label);
            let text = if measurement == DASH {
                measurement
            } else {
                format!("{measurement} {unit}")
            };
            self.centre(center, y + 79. * u, 15., &text, col);
        }
        let left = if gothic { 137. } else { 16. };
        let width = 424. - left;
        if gpu {
            let g = s.gpu.as_ref().unwrap();
            let mem = match (g.vram_used, g.vram_total) {
                (Some(a), Some(b)) => format!("VRAM {} / {} GB", fmt_gb(a), fmt_gb(b)),
                _ => "VRAM —".into(),
            };
            self.mono(x + 137. * u, y + 107. * u, 9.5, &mem, self.c.dim);
            let mut extra = vec![];
            if let Some(v) = g.clock_mem {
                extra.push(format!("{v}M"));
            }
            if let Some(v) = g.pstate {
                extra.push(format!("P{v}"));
            }
            if let Some(v) = g.power_limit {
                extra.push(format!("{v:.0}W"));
            }
            self.mono_r(
                x + 424. * u,
                y + 107. * u,
                9.,
                &extra.join("  "),
                self.c.label,
            );
        } else {
            let n = s.cpu_cores.len().min(self.pi(135.) as usize);
            for i in 0..n {
                let a = x + (138. + 282. * (i as f32 + 0.5) / n as f32) * u;
                let v = s.cpu_cores[i * s.cpu_cores.len() / n..(i + 1) * s.cpu_cores.len() / n]
                    .iter()
                    .copied()
                    .fold(0., f32::max);
                let ht = (v * 0.22).clamp(2., 22.);
                if self.scene == Scene::Fold {
                    self.cv.line_aa(
                        a,
                        y + 112. * u,
                        a + ht * 0.34 * u,
                        y + (112. - ht) * u,
                        self.c.dim,
                    );
                } else {
                    self.cv.fill(
                        Rect::new(
                            a as i32,
                            (y + (112. - ht) * u) as i32,
                            self.pi((154. / n as f32).min(5.)),
                            self.pi(ht),
                        ),
                        self.c.dim,
                    );
                }
            }
        }
        let base = y + 137. * u;
        let start = x + left * u;
        let extent = width * u;
        match self.skin {
            Skin::Flow | Skin::Horizon => {
                let series = if gpu {
                    &self.fr.hist.gpu
                } else {
                    &self.fr.hist.cpu
                };
                let col = if self.skin == Skin::Flow {
                    self.c.accent
                } else {
                    0x95d3c4
                };
                self.spark(
                    Rect::new(
                        start as i32,
                        r.y + self.pi(119.),
                        extent as i32,
                        self.pi(31.),
                    ),
                    series,
                    100.,
                    col,
                    true,
                );
                self.cv.hline(
                    start as i32,
                    (start + extent) as i32,
                    base as i32 + self.pi(13.),
                    self.c.line,
                );
            }
            Skin::Minimal => {
                self.cv.hline(
                    start as i32,
                    (start + extent) as i32,
                    base as i32,
                    self.c.faint,
                );
                if self.scene == Scene::Axis {
                    for i in 0..=40 {
                        let a = (start + extent * i as f32 / 40.) as i32;
                        let d = self.pi(if i % 10 == 0 { 7. } else { 3. });
                        self.cv
                            .vline(a, base as i32 - d, base as i32 + d, self.c.label);
                    }
                    if load.is_some() {
                        self.cv.ring(
                            start + extent * fraction,
                            base,
                            2.6 * u,
                            5.2 * u,
                            1.,
                            self.c.text,
                        );
                    }
                } else {
                    self.bar(
                        start as i32,
                        base as i32,
                        extent as i32,
                        self.pi(3.),
                        fraction,
                        self.c.accent,
                    );
                }
            }
            _ => {
                // A double-ended taper carries the current load beneath the figures.
                let end = start + extent;
                self.cv.fill_poly(
                    &[
                        (start, base),
                        (start + 0.5 * extent, base - 3. * u),
                        (end, base),
                        (start + 0.5 * extent, base + 3. * u),
                    ],
                    self.c.faint,
                    255,
                );
                self.cv.fill_poly(
                    &[
                        (start, base),
                        (start + fraction * extent, base - 3. * u),
                        (start + fraction * extent, base + 3. * u),
                    ],
                    self.c.accent,
                    255,
                );
            }
        }
    }
}

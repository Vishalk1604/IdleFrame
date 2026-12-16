//! Theme-specific treatments inside the existing dirty rectangles.
use super::*;
use std::f32::consts::TAU;

impl P<'_, '_> {
    pub(super) fn centre(&mut self, x: f32, y: f32, size: f32, text: &str, col: u32) {
        self.f.draw_center(
            self.cv,
            Face::Mono,
            size * self.u,
            x,
            y,
            text,
            col,
            size * self.u * 0.11,
        );
    }

    pub(super) fn instrument_header(&mut self, r: Rect, title: &str, right: &str) {
        let (x, y) = (r.x as f32 + self.px(16.), r.y as f32 + self.px(23.));
        let chip = matches!(title, "CPU" | "GPU" | "SYSTEM");
        let mut name = title.to_owned();
        if self.skin == Skin::Tile {
            let idx = match title {
                "CPU" => 1,
                "GPU" => 2,
                "SYSTEM" => 3,
                "PEAKS" => 5,
                _ => 4,
            };
            name = format!("{idx:02}  /  {title}");
        }
        let left = if chip
            && matches!(self.skin, Skin::Orbit | Skin::Glass | Skin::Minimal)
            && (self.skin != Skin::Minimal || title == "SYSTEM")
        {
            x + self.px(116.)
        } else {
            x
        };
        let used = self.mono(left, y, 11., &name, self.c.text);
        let end = r.right() as f32 - self.px(16.);
        let mut label = right.to_string();
        while !label.is_empty()
            && self
                .f
                .measure(Face::Mono, self.px(10.), &label, self.px(1.4))
                > end - left - used - self.px(10.)
        {
            label.pop();
        }
        self.mono_r(end, y, 10., &label, self.c.dim);
        if self.skin == Skin::Tile {
            self.cv
                .hline(x as i32, end as i32, r.y + self.pi(32.), self.c.faint);
        }
    }

    /// Lunar uses an orbital pointer. Tide shows the load as a meniscus.
    fn orbit(&mut self, r: Rect, amount: Option<f32>, caption: &str) {
        let u = self.u;
        let (x, y) = (r.x as f32 + 62. * u, r.y as f32 + r.h as f32 / 2.);
        let rad = 49. * u;
        let t = (amount.unwrap_or(0.) / 100.).clamp(0., 1.);
        if self.skin == Skin::Glass {
            let level = y + rad * (1. - 2. * t);
            for i in -(rad.ceil() as i32)..=rad.ceil() as i32 {
                let dx = (x as i32 + i) as f32 + 0.5 - x;
                let a = dx / rad;
                let dy = rad * (1. - a * a).max(0.).sqrt();
                let line = level + rad * 0.09 * (a * 3.6 + t * TAU).sin() * (4. * t * (1. - t));
                for j in line.max(y - dy).floor() as i32..=(y + dy).ceil() as i32 {
                    let d = j as f32 + 0.5 - line;
                    let glint = (1.3 * u - d + 0.5).clamp(0., 1.);
                    let lum = 30. + 52. * (-d / rad).exp() + glint * 108.;
                    let cov = (d + 0.5).clamp(0., 1.)
                        * (rad + 0.5 - dx.hypot(j as f32 + 0.5 - y)).clamp(0., 1.);
                    self.cv
                        .blend(x as i32 + i, j, self.c.accent, (cov * lum) as u32);
                }
            }
            self.cv.ring(x, y, rad + 3. * u, 1.2 * u, 1., self.c.dim);
        } else {
            self.cv.ring(x, y, rad, 3. * u, 1., self.c.line);
            self.cv.ring(x, y, rad, 3. * u, t, self.c.accent);
            for j in 0..48 {
                let (s, c) = (TAU * j as f32 / 48.).sin_cos();
                let d = if j % 4 == 0 { 59. * u } else { 55. * u };
                self.cv.line_aa(
                    x + s * 52. * u,
                    y - c * 52. * u,
                    x + s * d,
                    y - c * d,
                    if j % 4 == 0 { self.c.dim } else { self.c.faint },
                );
            }
            let (s, c) = (t * TAU).sin_cos();
            if amount.is_some() {
                self.cv
                    .ring(x + s * rad, y - c * rad, 2.1 * u, 4.2 * u, 1., self.c.text);
            }
        }
        self.disp_center(x, y + 7. * u, 38., &opt(amount, 0), self.c.text);
        self.centre(x, y + 25. * u, 9., caption, self.c.dim);
    }

    pub(super) fn load_meter(&mut self, r: Rect, value: Option<f32>, note: &str) {
        if matches!(self.skin, Skin::Glass | Skin::Orbit) {
            return self.orbit(r, value, note);
        }
        let (x, y, u) = (r.x as f32, r.y as f32, self.u);
        let t = value.unwrap_or_default() / 100.;
        let mid = x + 65. * u;
        self.disp_center(
            mid,
            y + 99. * u,
            if t >= 0.995 { 57. } else { 73. },
            &opt(value, 0),
            self.c.text,
        );
        self.centre(mid, y + 120. * u, 10., note, self.c.dim);
        if self.skin == Skin::Tile {
            self.cells(
                Rect::new(
                    r.x + self.pi(16.),
                    r.y + self.pi(134.),
                    self.pi(99.),
                    self.pi(8.),
                ),
                12,
                t,
                self.c.accent,
            );
        } else {
            for i in 0..3 {
                let wave = |v: f32| {
                    y + (134. + i as f32 * 4. + (v * TAU + t * TAU + i as f32 * 0.7).sin() * 4.) * u
                };
                let n = self.pi(98.);
                for j in 0..n {
                    let v = j as f32 / n as f32;
                    let x = x + 16. * u + j as f32;
                    self.cv.line_aa(
                        x,
                        wave(v),
                        x + 1.,
                        wave(v + 1. / n as f32),
                        if v < t { self.c.accent } else { self.c.faint },
                    );
                }
            }
        }
    }

    /// Two tapered arcs close towards the centre as load increases.
    pub(super) fn sigil_meter(&mut self, r: Rect, value: Option<f32>, note: &str) {
        let u = self.u;
        let x = r.x as f32 + 64. * u;
        let y = r.y as f32 + 84. * u;
        let load = (value.unwrap_or_default() / 100.).clamp(0., 1.);
        for sign in [-1., 1.] {
            for side in [-1., 1.] {
                let blade = |cv: &mut Canvas, extent: f32, col: u32| {
                    let point = |j: i32, inside: f32| {
                        let t = j as f32 * extent / 32.;
                        let h = 36. * t * (2. - t) - inside * 6. * (t * std::f32::consts::PI).sin();
                        (x + side * u * (57. * (1. - t)), y + sign * u * h)
                    };
                    let pts: Vec<_> = (0..=32)
                        .map(|i| point(i, 0.))
                        .chain((0..=32).rev().map(|i| point(i, 1.)))
                        .collect();
                    cv.fill_poly(&pts, col, 255);
                };
                blade(self.cv, 1., self.c.faint);
                if load > 0. {
                    blade(self.cv, load, self.c.accent);
                }
                self.cv.fill_poly(
                    &[
                        (x + side * 18. * u, y + sign * 34. * u),
                        (x + side * 38. * u, y + sign * 20. * u),
                        (x + side * 47. * u, y + sign * 39. * u),
                        (x + side * 36. * u, y + sign * 25. * u),
                    ],
                    self.c.dim,
                    255,
                );
            }
            self.cv.fill_poly(
                &[
                    (x - 3. * u, y + sign * 35. * u),
                    (x, y + sign * 23. * u),
                    (x + 3. * u, y + sign * 35. * u),
                    (x, y + sign * 51. * u),
                ],
                self.c.text,
                255,
            );
        }
        self.disp_center(x, y + 11. * u, 32., &opt(value, 0), self.c.text);
        self.centre(x, y + 68. * u, 10., note, self.c.dim);
    }

    /// An asymmetric clock with a folded divider and a date in the margin.
    pub(super) fn wave_clock(&mut self, r: Rect, time: &str, ampm: &str) {
        let now = self.fr.now;
        let (x, y, u) = (r.x as f32, r.y as f32, self.u);
        let (hours, minutes) = time.split_once(':').unwrap();
        let width = self.f.measure(Face::Display, 152. * u, "00", 0.);
        let size = 152. * (150. * u / width).min(1.);
        self.disp_center(x + 80. * u, y + 143. * u, size, hours, self.c.text);
        self.disp_center(x + 289. * u, y + 143. * u, size, minutes, self.c.dim);
        for i in 0..5 {
            let at = |j: i32| {
                let t = j as f32 / 48.;
                (
                    x + (180. + i as f32 * 3. + 14. * (TAU * t + 0.22 * i as f32).sin()) * u,
                    y + (35. + t * 112.) * u,
                )
            };
            for j in 0..48 {
                let (a, b) = at(j);
                let (c, d) = at(j + 1);
                self.cv.line_aa(
                    a,
                    b,
                    c,
                    d,
                    if i == 2 { self.c.accent } else { self.c.faint },
                );
            }
        }
        let left = x + 395. * u;
        self.mono(
            left,
            y + 63. * u,
            13.,
            &now.format("%A").to_string().to_uppercase(),
            self.c.text,
        );
        self.mono(
            left,
            y + 88. * u,
            12.,
            &now.format("%d %b %Y").to_string().to_uppercase(),
            self.c.dim,
        );
        self.mono(
            left,
            y + 113. * u,
            10.,
            &format!("UP {}", fmt_uptime(self.fr.snap.uptime_secs)),
            self.c.label,
        );
        if self.fr.cfg.show_seconds {
            self.mono(
                left,
                y + 144. * u,
                14.,
                &format!("{:02} SEC  {ampm}", now.second()),
                self.c.accent,
            );
        } else {
            self.mono(left, y + 144. * u, 14., ampm, self.c.accent);
        }
    }

    pub(super) fn instrument_clock(&mut self, r: Rect, time: &str, ampm: &str) {
        let (x, y, u) = (r.x as f32, r.y as f32, self.u);
        let now = self.fr.now;
        let sec = self.fr.cfg.show_seconds;
        let orbit = self.skin == Skin::Orbit;
        let tile = self.skin == Skin::Tile;
        let left = x + if orbit { 152. * u } else { 8. * u };
        let mut size = 142.;
        let avail = r.right() as f32 - left - 65. * u;
        while size > 50.
            && (self.f.measure(Face::Display, size * u, time, 0.) > avail
                || self.f.cap_height(Face::Display, size * u) > 102. * u)
        {
            size -= 2.;
        }
        if orbit {
            let (cx, cy) = (x + 65. * u, y + 92. * u);
            for j in 0..60 {
                let (s, c) = (j as f32 / 60. * TAU).sin_cos();
                let d = if j % 5 == 0 { 50. } else { 56. };
                self.cv.line_aa(
                    cx + s * d * u,
                    cy - c * d * u,
                    cx + s * 61. * u,
                    cy - c * 61. * u,
                    if j % 5 == 0 {
                        self.c.text
                    } else {
                        self.c.faint
                    },
                );
            }
            for (phase, len, col) in [
                (
                    now.hour() as f32 / 12. + now.minute() as f32 / 720.,
                    29.,
                    self.c.text,
                ),
                (now.minute() as f32 / 60., 46., self.c.accent),
            ] {
                let (s, c) = (phase * TAU).sin_cos();
                self.cv.fill_poly(
                    &[
                        (cx - 2. * u * c, cy - 2. * u * s),
                        (cx + s * len * u, cy - c * len * u),
                        (cx + 2. * u * c, cy + 2. * u * s),
                    ],
                    col,
                    255,
                );
            }
            self.cv.ring(cx, cy, 1.8 * u, 3.6 * u, 1., self.c.text);
            if sec {
                self.cv.ring(
                    cx,
                    cy,
                    64. * u,
                    1.7 * u,
                    now.second() as f32 / 60.,
                    self.c.accent,
                );
            }
        }
        let date = now.format("%A   %d %B %Y").to_string().to_uppercase();
        self.mono(left, y + 21. * u, 12., &date, self.c.dim);
        let base = y + 134. * u;
        let w = self.disp(left - 3. * u, base, size, time, self.c.text);
        let tail = left + w + 5. * u;
        if sec {
            self.disp(tail, base, 36., &format!("{:02}", now.second()), self.c.dim);
        }
        self.mono(tail, base - 39. * u, 12., ampm, self.c.label);
        let status = format!(
            "WK {:02}    /    DAY {:03}    /    UP {}",
            now.iso_week().week(),
            now.ordinal(),
            fmt_uptime(self.fr.snap.uptime_secs)
        );
        self.mono(left, y + 172. * u, 11., &status, self.c.label);
        if tile {
            let weeks = chrono::NaiveDate::from_ymd_opt(now.iso_week().year(), 12, 28)
                .unwrap()
                .iso_week()
                .week();
            for i in 0..weeks {
                let col = if i < now.iso_week().week() {
                    self.c.accent
                } else {
                    self.c.line
                };
                self.cv.fill(
                    Rect::new(
                        left as i32 + self.pi(i as f32 * 8.),
                        r.y + self.pi(184.),
                        self.pi(6.),
                        self.pi(4.),
                    ),
                    col,
                );
            }
        }
    }

    pub(super) fn memory_orbit(&mut self, r: Rect) {
        let s = self.fr.snap;
        let used = (s.mem_total > 0).then(|| s.mem_used as f32 / s.mem_total as f32 * 100.);
        if self.skin == Skin::Minimal {
            let cx = r.x as f32 + self.px(68.);
            self.disp_center(
                cx,
                r.y as f32 + self.px(80.),
                54.,
                &opt(used, 0),
                self.c.text,
            );
            self.centre(cx, r.y as f32 + self.px(104.), 10., "RAM %", self.c.label);
        } else {
            self.orbit(r, used, "RAM %");
        }
        self.instrument_header(
            r,
            "SYSTEM",
            &format!("{} / {} GB", fmt_gb(s.mem_used), fmt_gb(s.mem_total)),
        );
        let rate = |v: Option<f64>| {
            v.map(|v| {
                let (a, b) = fmt_rate(v);
                format!("{a} {b}")
            })
            .unwrap_or(DASH.into())
        };
        for (i, (key, a, b)) in [
            (
                "NET",
                format!("↓ {}", rate(s.net_rx)),
                format!("↑ {}", rate(s.net_tx)),
            ),
            (
                "DISK",
                format!("R {}", rate(s.disk_read)),
                format!("W {}", rate(s.disk_write)),
            ),
            (
                "SELF",
                self.fr
                    .own_w
                    .map(crate::selfpower::fmt_watts)
                    .unwrap_or(DASH.into()),
                crate::selfpower::fmt_energy(self.fr.own_wh),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = r.y as f32 + self.px(56. + i as f32 * 31.);
            let x = r.x as f32 + self.px(132.);
            self.mono(x, y, 10., key, self.c.label);
            self.mono(x + self.px(47.), y, 11., &a, self.c.text);
            self.mono_r(r.right() as f32 - self.px(16.), y, 11., &b, self.c.dim);
        }
    }

    pub(super) fn traces(&mut self, r: Rect) {
        let h = self.fr.hist;
        let s = self.fr.snap;
        self.instrument_header(r, "HISTORY", "LAST 3 MIN");
        for (i, (label, series, val, unit, max)) in [
            ("CPU", &h.cpu, s.cpu_usage, "%", 100.),
            (
                "GPU",
                &h.gpu,
                s.gpu.as_ref().and_then(|g| g.usage),
                "%",
                100.,
            ),
            (
                "PWR",
                &h.power,
                s.total_power(),
                "W",
                (h.power.max() * 1.15).max(30.),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = r.y + self.pi(56. + i as f32 * 38.);
            self.mono(r.x as f32 + self.px(16.), y as f32, 10., label, self.c.dim);
            self.mono_r(
                r.right() as f32 - self.px(16.),
                y as f32,
                12.,
                &format!("{} {unit}", opt(val, 0)),
                self.c.text,
            );
            let g = Rect::new(
                r.x + self.pi(58.),
                y - self.pi(22.),
                r.w - self.pi(142.),
                self.pi(25.),
            );
            self.cv.hline(g.x, g.right(), g.bottom(), self.c.line);
            self.spark(g, series, max, self.c.accent, true);
        }
    }
}

pub(super) fn almanac(
    cv: &mut Canvas,
    f: &mut Fonts,
    pal: &Palette,
    r: Rect,
    u: f32,
    kind: CardArt,
    now: DateTime<Local>,
) {
    let (cx, cy) = (r.x as f32 + r.w as f32 / 2., r.y as f32 + r.h as f32 / 2.);
    let label = |cv: &mut Canvas, f: &mut Fonts, x: f32, y: f32, text: &str, col: u32| {
        f.draw_center(cv, Face::Mono, 11. * u, x, y, text, col, 1.6 * u);
    };
    match kind {
        CardArt::Compass => {
            let mut rng = art::Rng::new(now.ordinal() as u64);
            for r in [42., 82., 113.] {
                cv.ring(cx, cy, r * u, u.max(1.), 1., 0x476e72);
            }
            for i in 0..24 {
                let (s, c) = (i as f32 * TAU / 24.).sin_cos();
                cv.line_aa(
                    cx + s * 109. * u,
                    cy - c * 109. * u,
                    cx + s * 117. * u,
                    cy - c * 117. * u,
                    pal.dim,
                );
            }
            for (dx, dy, dir) in [
                (0., -133., "N"),
                (0., 141., "S"),
                (-132., 4., "W"),
                (132., 4., "E"),
            ] {
                label(cv, f, cx + dx * u, cy + dy * u, dir, pal.text);
            }
            let mut last = None;
            for i in 0..106 {
                let (s, c) = (rng.f() * TAU).sin_cos();
                let d = rng.f().sqrt() * 104. * u;
                let (x, y) = (cx + s * d, cy - c * d);
                let size = if i < 6 { 3. } else { rng.range(0.35, 1.2) } * u;
                if i < 6 {
                    if let Some((a, b)) = last {
                        cv.line_aa(a, b, x, y, 0x86bab9);
                    }
                    last = Some((x, y));
                }
                cv.ring(x, y, size * 0.5, size, 1., 0xc3e9ee);
            }
        }
        CardArt::Year => {
            let days = chrono::NaiveDate::from_ymd_opt(now.year(), 12, 31)
                .unwrap()
                .ordinal();
            for day in 0..days {
                let x = cx + (day as f32 % 21. - 10.) * 11. * u;
                let y = cy + ((day / 21) as f32 - 9.) * 11. * u;
                let today = day + 1 == now.ordinal();
                let col = if today {
                    pal.text
                } else if day < now.ordinal() {
                    pal.dim
                } else {
                    pal.line
                };
                let radius = if today { 4. * u } else { 1.55 * u };
                cv.ring(x, y, radius * 0.5, radius, 1., col);
            }
            label(
                cv,
                f,
                cx,
                cy + 129. * u,
                &format!("DAY {:03}  /  {days}", now.ordinal()),
                pal.dim,
            );
        }
        CardArt::Rosette => {
            let petals = if now.ordinal() % 2 == 0 { 6. } else { 8. };
            for i in 0..9 {
                let points: Vec<_> = (0..384)
                    .map(|j| {
                        let a = j as f32 * TAU / 384.;
                        let r =
                            (65. + 35. * (a * petals + i as f32 * 0.31).cos() + i as f32 * 1.8) * u;
                        (cx + r * a.cos(), cy + r * a.sin() - 20. * u)
                    })
                    .collect();
                cv.loop_aa(&points, u, if i % 4 == 0 { pal.text } else { pal.faint });
            }
            cv.ring(cx, cy - 20. * u, 119. * u, u, 1., pal.label);
            label(
                cv,
                f,
                cx,
                cy + 132. * u,
                &format!("ROSE   /   {:03}", now.ordinal()),
                pal.dim,
            );
        }
        CardArt::Phases => {
            label(cv, f, cx, cy - 159. * u, "LUNAR WEEK", pal.dim);
            for i in -3i64..=3 {
                let day = now.date_naive() + chrono::Duration::days(i);
                let age = art::moon_age(now.timestamp() + 86400 * i);
                let y = cy + i as f32 * 42. * u;
                if i == 0 {
                    cv.fill_alpha(
                        Rect::new(
                            (cx - 111. * u) as i32,
                            (y - 20. * u) as i32,
                            (222. * u) as i32,
                            (40. * u) as i32,
                        ),
                        pal.accent,
                        22,
                    );
                }
                let col = if i == 0 { pal.text } else { pal.label };
                art::moon(cv, cx, y, 13. * u, age, 123, 1.65);
                label(
                    cv,
                    f,
                    cx - 66. * u,
                    y + 4. * u,
                    &day.format("%d %b").to_string().to_uppercase(),
                    col,
                );
                label(
                    cv,
                    f,
                    cx + 68. * u,
                    y + 4. * u,
                    &format!("{:.0}%", art::moon_illumination(age) * 100.),
                    col,
                );
            }
        }
        CardArt::Calendar => {
            let start = now
                .date_naive()
                .with_day(1)
                .unwrap()
                .weekday()
                .num_days_from_monday();
            label(
                cv,
                f,
                cx,
                cy - 113. * u,
                &now.format("%B   /   %Y").to_string().to_uppercase(),
                pal.text,
            );
            for (i, name) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
                label(
                    cv,
                    f,
                    cx + (i as f32 - 3.) * 38. * u,
                    cy - 74. * u,
                    name,
                    pal.label,
                );
            }
            for day in 1..=31 {
                if now.date_naive().with_day(day).is_none() {
                    break;
                }
                let i = start + day - 1;
                let x = cx + (i as f32 % 7. - 3.) * 38. * u;
                let y = cy + (i / 7) as f32 * 32. * u - 40. * u;
                let today = now.day() == day;
                if today {
                    cv.fill(
                        Rect::new(
                            (x - 15. * u) as i32,
                            (y - 17. * u) as i32,
                            (30. * u) as i32,
                            (26. * u) as i32,
                        ),
                        pal.accent,
                    );
                }
                label(
                    cv,
                    f,
                    x,
                    y,
                    &format!("{day:02}"),
                    if today { 0x080808 } else { pal.text },
                );
            }
        }
        CardArt::Ripple => {
            // Interference figure, indexed by the day of the year.
            let phase = now.ordinal() as f32 * 0.17;
            for i in 0..33 {
                let k = i as f32 / 32.;
                let at = |j: i32| {
                    let a = j as f32 * TAU / 192.;
                    let rr = u
                        * (38.
                            + 66. * k
                            + 13. * (3. * a + phase + 4. * k).sin()
                            + 7. * (2. * a - 3. * k).cos());
                    (cx + a.cos() * rr, cy + a.sin() * rr - 18. * u)
                };
                let pts: Vec<_> = (0..192).map(at).collect();
                cv.loop_aa(
                    &pts,
                    (0.8 * u).max(1.),
                    art::gray(65. + 102. * (k * 4.).sin().abs()),
                );
            }
            label(
                cv,
                f,
                cx,
                cy + 131. * u,
                &format!("WAVE   /   {:03}", now.ordinal()),
                pal.dim,
            );
        }
        _ => unreachable!(),
    }
}

//! A tiny software canvas: a 32-bit 0x00RRGGBB pixel buffer with just the
//! primitives the wallpaper needs. Little-endian byte order is B,G,R,X, which
//! is exactly what both a Windows 32bpp DIB and an X11 24/32-depth ZPixmap want,
//! so frames are blitted without any conversion.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(
            self.x + d,
            self.y + d,
            (self.w - 2 * d).max(0),
            (self.h - 2 * d).max(0),
        )
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        Rect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
    clip: Rect,
}

#[inline]
pub fn mix(dst: u32, src: u32, a: u32) -> u32 {
    // a in 0..=255
    if a >= 255 {
        return src;
    }
    if a == 0 {
        return dst;
    }
    let ia = 255 - a;
    let rb = ((src & 0xFF00FF) * a + (dst & 0xFF00FF) * ia + 0x800080) >> 8 & 0xFF00FF;
    let g = ((src & 0x00FF00) * a + (dst & 0x00FF00) * ia + 0x008000) >> 8 & 0x00FF00;
    rb | g
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        let w = w.max(1);
        let h = h.max(1);
        Canvas { w, h, px: vec![0; (w * h) as usize], clip: Rect::new(0, 0, w, h) }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    pub fn set_clip(&mut self, r: Rect) {
        self.clip = r.intersect(&self.bounds());
    }

    pub fn clip(&self) -> Rect {
        self.clip
    }

    pub fn reset_clip(&mut self) {
        self.clip = self.bounds();
    }

    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, c: u32, a: u32) {
        let cl = self.clip;
        if x < cl.x || y < cl.y || x >= cl.right() || y >= cl.bottom() {
            return;
        }
        let i = (y * self.w + x) as usize;
        self.px[i] = mix(self.px[i], c, a);
    }

    pub fn fill(&mut self, r: Rect, c: u32) {
        let r = r.intersect(&self.clip);
        if r.is_empty() {
            return;
        }
        for y in r.y..r.bottom() {
            let s = (y * self.w + r.x) as usize;
            self.px[s..s + r.w as usize].fill(c);
        }
    }

    pub fn fill_alpha(&mut self, r: Rect, c: u32, a: u32) {
        let r = r.intersect(&self.clip);
        if r.is_empty() {
            return;
        }
        for y in r.y..r.bottom() {
            let s = (y * self.w + r.x) as usize;
            for p in &mut self.px[s..s + r.w as usize] {
                *p = mix(*p, c, a);
            }
        }
    }

    pub fn hline(&mut self, x0: i32, x1: i32, y: i32, c: u32) {
        self.fill(Rect::new(x0.min(x1), y, (x1 - x0).abs() + 1, 1), c);
    }

    pub fn vline(&mut self, x: i32, y0: i32, y1: i32, c: u32) {
        self.fill(Rect::new(x, y0.min(y1), 1, (y1 - y0).abs() + 1), c);
    }

    pub fn hdash(&mut self, x0: i32, x1: i32, y: i32, on: i32, off: i32, c: u32) {
        let mut x = x0;
        while x <= x1 {
            self.hline(x, (x + on - 1).min(x1), y, c);
            x += on + off;
        }
    }

    pub fn vdash(&mut self, x: i32, y0: i32, y1: i32, on: i32, off: i32, c: u32) {
        let mut y = y0;
        while y <= y1 {
            self.vline(x, y, (y + on - 1).min(y1), c);
            y += on + off;
        }
    }

    pub fn outline(&mut self, r: Rect, c: u32) {
        if r.is_empty() {
            return;
        }
        self.hline(r.x, r.right() - 1, r.y, c);
        self.hline(r.x, r.right() - 1, r.bottom() - 1, c);
        self.vline(r.x, r.y, r.bottom() - 1, c);
        self.vline(r.right() - 1, r.y, r.bottom() - 1, c);
    }

    /// L-shaped brackets on the four corners of a rect.
    pub fn corners(&mut self, r: Rect, len: i32, c: u32) {
        let (x0, y0, x1, y1) = (r.x, r.y, r.right() - 1, r.bottom() - 1);
        self.hline(x0, x0 + len, y0, c);
        self.vline(x0, y0, y0 + len, c);
        self.hline(x1 - len, x1, y0, c);
        self.vline(x1, y0, y0 + len, c);
        self.hline(x0, x0 + len, y1, c);
        self.vline(x0, y1 - len, y1, c);
        self.hline(x1 - len, x1, y1, c);
        self.vline(x1, y1 - len, y1, c);
    }

    pub fn cross(&mut self, x: i32, y: i32, arm: i32, c: u32) {
        self.hline(x - arm, x + arm, y, c);
        self.vline(x, y - arm, y + arm, c);
    }

    /// Anti-aliased line (Xiaolin Wu), used for graph strokes.
    pub fn line_aa(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: u32) {
        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        let (mut x0, mut y0, mut x1, mut y1) = if steep { (y0, x0, y1, x1) } else { (x0, y0, x1, y1) };
        if x0 > x1 {
            std::mem::swap(&mut x0, &mut x1);
            std::mem::swap(&mut y0, &mut y1);
        }
        let dx = x1 - x0;
        let grad = if dx.abs() < 1e-6 { 0.0 } else { (y1 - y0) / dx };
        let xs = x0.round() as i32;
        let mut y = y0 + (xs as f32 - x0) * grad;
        let xe = x1.round() as i32;
        for x in xs..=xe {
            let fy = y.floor();
            let frac = y - fy;
            let a1 = ((1.0 - frac) * 255.0) as u32;
            let a2 = (frac * 255.0) as u32;
            if steep {
                self.blend(fy as i32, x, c, a1);
                self.blend(fy as i32 + 1, x, c, a2);
            } else {
                self.blend(x, fy as i32, c, a1);
                self.blend(x, fy as i32 + 1, c, a2);
            }
            y += grad;
        }
    }

    /// A closed stroke with round joins. Take maximum coverage across
    /// adjacent segments so the joins don't leave bright specks.
    pub fn loop_aa(&mut self, pts: &[(f32, f32)], width: f32, col: u32) {
        let reach = width * 0.5 + 0.5;
        let bounds = |axis: fn(&(f32, f32)) -> f32| {
            let min = pts.iter().map(axis).fold(f32::INFINITY, f32::min);
            let max = pts.iter().map(axis).fold(f32::NEG_INFINITY, f32::max);
            ((min - reach).floor() as i32, (max + reach).ceil() as i32)
        };
        if pts.len() < 2 {
            return;
        }
        let (x0, x1) = bounds(|p| p.0);
        let (y0, y1) = bounds(|p| p.1);
        let b = Rect::new(x0, y0, x1 - x0, y1 - y0).intersect(&self.clip);
        if b.is_empty() {
            return;
        }
        let mut coverage = vec![0u8; (b.w * b.h) as usize];
        for (&(x, y), &(tx, ty)) in pts.iter().zip(pts.iter().cycle().skip(1)) {
            let (dx, dy) = (tx - x, ty - y);
            let inv = (dx * dx + dy * dy).max(1e-8).recip();
            for j in b.y.max((y.min(ty) - reach).floor() as i32)..b.bottom().min((y.max(ty) + reach).ceil() as i32) {
                for i in b.x.max((x.min(tx) - reach).floor() as i32)..b.right().min((x.max(tx) + reach).ceil() as i32) {
                    let (u, v) = (i as f32 + 0.5 - x, j as f32 + 0.5 - y);
                    let t = ((u * dx + v * dy) * inv).clamp(0., 1.);
                    let dist = ((u - t * dx).powi(2) + (v - t * dy).powi(2)).sqrt();
                    let a = &mut coverage[((j - b.y) * b.w + i - b.x) as usize];
                    *a = (*a).max(((reach - dist).clamp(0., 1.) * 255.).round() as u8);
                }
            }
        }
        for (j, row) in coverage.chunks(b.w as usize).enumerate() {
            for (i, &a) in row.iter().enumerate() {
                if a != 0 {
                    self.blend(b.x + i as i32, b.y + j as i32, col, a as u32);
                }
            }
        }
    }

    /// Annulus with fractional coverage at both edges. Zero angle is noon.
    pub fn ring(&mut self, cx: f32, cy: f32, radius: f32, width: f32, progress: f32, col: u32) {
        if progress <= 0.0 {
            return;
        }
        let outer = radius + width / 2.;
        let inner = (radius - width / 2.).max(0.);
        let reach = (outer + 1.).ceil() as i32;
        let b = Rect::new(cx as i32 - reach, cy as i32 - reach, 2 * reach + 1, 2 * reach + 1).intersect(&self.clip);
        let arc = std::f32::consts::TAU * progress;
        for y in b.y..b.bottom() {
            let dy = y as f32 + 0.5 - cy;
            let skip = ((inner - 1.).max(0.).powi(2) - dy * dy).max(0.).sqrt();
            for x in (b.x..b.right().min((cx - skip).ceil() as i32)).chain(b.x.max((cx + skip).ceil() as i32)..b.right()) {
                let dx = x as f32 + 0.5 - cx;
                let d = (dx * dx + dy * dy).sqrt();
                let mut a = (outer - d + 0.5).clamp(0., 1.);
                if inner > 0. {
                    a -= (inner - d + 0.5).clamp(0., 1.);
                }
                if progress < 1. && a > 0. {
                    let angle = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
                    a *= ((arc - angle) * d + 0.5).clamp(0., 1.);
                }
                if a > 0. {
                    self.blend(x, y, col, (255. * a).round() as u32);
                }
            }
        }
    }

    /// Rectangle with a vertical gradient from `top` to `bottom`.
    pub fn grad_fill(&mut self, r: Rect, top: u32, bottom: u32, a: u32) {
        let c = r.intersect(&self.clip);
        for y in c.y..c.bottom() {
            let col = mix(top, bottom, ((y - r.y) * 255 / r.h.max(1)) as u32);
            let s = (y * self.w + c.x) as usize;
            for p in &mut self.px[s..s + c.w.max(0) as usize] {
                *p = mix(*p, col, a);
            }
        }
    }

    /// Square-cornered outline of the given width, fading from top to bottom.
    pub fn frame(&mut self, r: Rect, width: i32, col: u32, a_top: u32, a_bottom: u32) {
        let w = width.max(1);
        self.fill_alpha(Rect::new(r.x, r.y, r.w, w), col, a_top);
        self.fill_alpha(Rect::new(r.x, r.bottom() - w, r.w, w), col, a_bottom);
        for y in r.y + w..r.bottom() - w {
            let a = a_top as i32 + (a_bottom as i32 - a_top as i32) * (y - r.y) / r.h.max(1);
            self.fill_alpha(Rect::new(r.x, y, w, 1), col, a as u32);
            self.fill_alpha(Rect::new(r.right() - w, y, w, 1), col, a as u32);
        }
    }

    /// Anti-aliased polygon fill (non-zero winding), for sharp shapes.
    pub fn fill_poly(&mut self, pts: &[(f32, f32)], c: u32, a: u32) {
        if pts.len() < 3 {
            return;
        }
        let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in pts {
            x0 = x0.min(p.0);
            x1 = x1.max(p.0);
            y0 = y0.min(p.1);
            y1 = y1.max(p.1);
        }
        let b = Rect::new(x0.floor() as i32, y0.floor() as i32, (x1.ceil() - x0.floor()) as i32 + 1, (y1.ceil() - y0.floor()) as i32 + 1)
            .intersect(&self.clip);
        if b.is_empty() {
            return;
        }
        const SUB: usize = 4;
        let mut cov = vec![0.0f32; b.w as usize];
        let mut xs: Vec<(f32, i32)> = Vec::new();
        for y in b.y..b.bottom() {
            cov.iter_mut().for_each(|v| *v = 0.0);
            for k in 0..SUB {
                let sy = y as f32 + (k as f32 + 0.5) / SUB as f32;
                xs.clear();
                for i in 0..pts.len() {
                    let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
                    if (p.1 <= sy) != (q.1 <= sy) {
                        xs.push((p.0 + (sy - p.1) / (q.1 - p.1) * (q.0 - p.0), if q.1 > p.1 { 1 } else { -1 }));
                    }
                }
                xs.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut wind = 0;
                let mut from = 0.0;
                for &(x, d) in &xs {
                    if wind == 0 {
                        from = x;
                    }
                    wind += d;
                    if wind == 0 {
                        let (s, e) = ((from - b.x as f32).max(0.0), (x - b.x as f32).min(b.w as f32));
                        let mut px = s.floor() as usize;
                        while (px as f32) < e {
                            cov[px] += (e.min(px as f32 + 1.0) - s.max(px as f32)) / SUB as f32;
                            px += 1;
                        }
                    }
                }
            }
            let row = (y * self.w + b.x) as usize;
            for (i, v) in cov.iter().enumerate() {
                if *v > 0.0 {
                    self.px[row + i] = mix(self.px[row + i], c, (v.min(1.0) * a as f32) as u32);
                }
            }
        }
    }

    /// Copy a sub-rectangle of the buffer out as tightly packed rows.
    pub fn copy_rect(&self, r: Rect) -> Vec<u32> {
        let r = r.intersect(&self.bounds());
        let mut out = Vec::with_capacity((r.w * r.h).max(0) as usize);
        for y in r.y..r.bottom() {
            let s = (y * self.w + r.x) as usize;
            out.extend_from_slice(&self.px[s..s + r.w as usize]);
        }
        out
    }

    /// Write the buffer as a 32-bit BMP file (used for snapshots/export mode).
    pub fn save_bmp(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let data_len = (self.w * self.h * 4) as u32;
        let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut hdr = Vec::with_capacity(54);
        hdr.extend_from_slice(b"BM");
        hdr.extend_from_slice(&(54 + data_len).to_le_bytes());
        hdr.extend_from_slice(&0u32.to_le_bytes());
        hdr.extend_from_slice(&54u32.to_le_bytes());
        hdr.extend_from_slice(&40u32.to_le_bytes());
        hdr.extend_from_slice(&self.w.to_le_bytes());
        hdr.extend_from_slice(&(-self.h).to_le_bytes()); // top-down
        hdr.extend_from_slice(&1u16.to_le_bytes());
        hdr.extend_from_slice(&32u16.to_le_bytes());
        hdr.extend_from_slice(&0u32.to_le_bytes());
        hdr.extend_from_slice(&data_len.to_le_bytes());
        hdr.extend_from_slice(&2835u32.to_le_bytes());
        hdr.extend_from_slice(&2835u32.to_le_bytes());
        hdr.extend_from_slice(&0u32.to_le_bytes());
        hdr.extend_from_slice(&0u32.to_le_bytes());
        f.write_all(&hdr)?;
        for p in &self.px {
            f.write_all(&(p | 0xFF00_0000).to_le_bytes())?;
        }
        f.flush()
    }
}

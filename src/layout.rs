//! Which panels go on which monitor, and where they sit.
//!
//! Panels are spread across monitors by area (the clock always lives on the
//! primary display), then packed per monitor in a masonry grid whose column
//! count is chosen to make the panels as large as possible for that screen's
//! size and orientation. A portrait screen naturally ends up with fewer,
//! taller columns.

use crate::canvas::Rect;
use crate::config::LayoutCfg;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelKind {
    Clock,
    Cpu,
    Gpu,
    Memory,
    Power,
    Peaks,
    Network,
}

pub const ALL_PANELS: [PanelKind; 7] = [
    PanelKind::Clock,
    PanelKind::Cpu,
    PanelKind::Gpu,
    PanelKind::Memory,
    PanelKind::Power,
    PanelKind::Peaks,
    PanelKind::Network,
];

impl PanelKind {
    pub fn from_name(s: &str) -> Option<PanelKind> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "clock" | "time" => PanelKind::Clock,
            "cpu" | "processor" => PanelKind::Cpu,
            "gpu" | "graphics" => PanelKind::Gpu,
            "memory" | "mem" | "ram" => PanelKind::Memory,
            "power" | "watts" => PanelKind::Power,
            "peaks" | "peak" => PanelKind::Peaks,
            "network" | "net" | "disk" => PanelKind::Network,
            _ => return None,
        })
    }

    fn span(self, cols: usize) -> usize {
        match self {
            PanelKind::Clock => cols.min(2),
            _ => 1,
        }
    }

    /// Height in units of one column width.
    fn h_units(self, span: usize) -> f32 {
        match self {
            PanelKind::Clock => {
                if span >= 2 {
                    0.92
                } else {
                    0.66
                }
            }
            PanelKind::Cpu | PanelKind::Gpu => 1.08,
            PanelKind::Memory => 0.56,
            PanelKind::Power => 0.80,
            PanelKind::Peaks => 0.98,
            PanelKind::Network => 0.80,
        }
    }

    fn weight(self) -> f32 {
        let s = self.span(4);
        s as f32 * self.h_units(s)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    /// Stable-ish identifier (device name / RandR output).
    pub id: String,
    /// Position and size on the virtual desktop, in physical pixels.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// Work area (excluding taskbars/panels), relative to the monitor.
    pub work: Rect,
    pub primary: bool,
}

#[derive(Clone, Debug)]
pub struct MonitorLayout {
    pub w: i32,
    pub h: i32,
    pub work: Rect,
    pub panels: Vec<(PanelKind, Rect)>,
    /// Rendering scale: 1.0 is a 440px-wide column.
    pub scale: f32,
    /// Scale of the screen itself relative to 1080p (for background details).
    pub screen_scale: f32,
    pub index: usize,
    pub count: usize,
    pub portrait: bool,
}

/// Primary first, then left-to-right, top-to-bottom.
pub fn sort_monitors(m: &mut [Monitor]) {
    m.sort_by_key(|x| (!x.primary, x.x, x.y));
}

pub fn assign(monitors: &[Monitor], cfg: &LayoutCfg) -> Vec<Vec<PanelKind>> {
    let n = monitors.len();
    if n == 0 {
        return vec![];
    }
    if !cfg.monitors.is_empty() {
        return (0..n)
            .map(|i| {
                cfg.monitors
                    .get(i)
                    .map(|l| l.iter().filter_map(|s| PanelKind::from_name(s)).collect())
                    .unwrap_or_default()
            })
            .collect();
    }
    if !cfg.spread || n == 1 {
        return vec![ALL_PANELS.to_vec(); n];
    }
    let mut out = vec![Vec::new(); n];
    let cap: Vec<f32> = monitors
        .iter()
        .map(|m| (m.w as f32 * m.h as f32) / (1920.0 * 1080.0))
        .collect();
    let mut load = vec![0.0f32; n];
    out[0].push(PanelKind::Clock);
    load[0] += PanelKind::Clock.weight();
    for k in ALL_PANELS.iter().skip(1) {
        let mut best = 0;
        let mut best_v = f32::MAX;
        for i in 0..n {
            let v = (load[i] + k.weight()) / cap[i].max(0.1);
            if v < best_v - 1e-3 {
                best_v = v;
                best = i;
            }
        }
        out[best].push(*k);
        load[best] += k.weight();
    }
    out
}

struct Placed {
    kind: PanelKind,
    col: usize,
    span: usize,
    y: f32,
    h: f32,
}

fn pack(kinds: &[PanelKind], cols: usize, col_w: f32, gap: f32) -> Option<(Vec<Placed>, f32)> {
    let mut heights = vec![0.0f32; cols];
    let mut out = Vec::new();
    for &k in kinds {
        let span = k.span(cols).min(cols);
        let h = k.h_units(span) * col_w;
        let mut best_c = 0;
        let mut best_y = f32::MAX;
        for c in 0..=(cols - span) {
            let y = heights[c..c + span].iter().cloned().fold(0.0, f32::max);
            if y < best_y - 0.5 {
                best_y = y;
                best_c = c;
            }
        }
        for hh in &mut heights[best_c..best_c + span] {
            *hh = best_y + h + gap;
        }
        out.push(Placed {
            kind: k,
            col: best_c,
            span,
            y: best_y,
            h,
        });
    }
    if heights.iter().any(|&h| h == 0.0) {
        return None; // an empty column looks broken
    }
    let total = heights.iter().cloned().fold(0.0, f32::max) - gap;
    // Stretch the last panel of each column down to the common bottom.
    for i in 0..out.len() {
        let (c0, c1, y) = (out[i].col, out[i].col + out[i].span, out[i].y);
        let last = !out
            .iter()
            .enumerate()
            .any(|(j, q)| j != i && q.col < c1 && q.col + q.span > c0 && q.y > y);
        if last {
            out[i].h = total - y;
        }
    }
    Some((out, total))
}

pub fn layout(
    mon: &Monitor,
    kinds: &[PanelKind],
    cfg: &LayoutCfg,
    index: usize,
    count: usize,
) -> MonitorLayout {
    let short = mon.w.min(mon.h) as f32;
    let margin = (short * cfg.margin.clamp(0.0, 0.25)).round();
    let work = if mon.work.is_empty() {
        Rect::new(0, 0, mon.w, mon.h)
    } else {
        mon.work
    };
    let avail = Rect::new(
        work.x + margin as i32,
        work.y + margin as i32,
        work.w - 2 * margin as i32,
        work.h - 2 * margin as i32,
    );
    let gap = (short * 0.017).round().max(6.0);
    let max_col_w = short * 0.8;
    let mut base = MonitorLayout {
        w: mon.w,
        h: mon.h,
        work,
        panels: vec![],
        scale: 1.0,
        screen_scale: short / 1080.0,
        index,
        count,
        portrait: mon.h > mon.w,
    };
    if kinds.is_empty() || avail.is_empty() {
        return base;
    }
    let max_cols = ((avail.w as f32 / (short * 0.36)).round() as usize)
        .clamp(1, 6)
        .min(kinds.iter().map(|k| k.span(6)).sum());

    // Pick the column count that gives the biggest panels.
    let mut best: Option<(f32, f32, usize)> = None; // (eff col_w, fill, cols)
    for cols in 1..=max_cols {
        let col_w = (avail.w as f32 - gap * (cols - 1) as f32) / cols as f32;
        let Some((_, total)) = pack(kinds, cols, col_w, gap) else {
            continue;
        };
        let fit = (avail.h as f32 / total).min(1.0);
        let eff = (col_w * fit).min(max_col_w);
        let fill = (total * fit / avail.h as f32).min(1.0);
        let better = match best {
            None => true,
            Some((be, bf, _)) => eff > be + 1.0 || ((eff - be).abs() <= 1.0 && fill > bf),
        };
        if better {
            best = Some((eff, fill, cols));
        }
    }
    let Some((_, _, cols)) = best else {
        return base;
    };

    // Final pass at the chosen width; gaps scale with the panels.
    let mut col_w = (avail.w as f32 - gap * (cols - 1) as f32) / cols as f32;
    let (_, total) = pack(kinds, cols, col_w, gap).unwrap();
    let fit = (avail.h as f32 / total).min(1.0).min(max_col_w / col_w);
    col_w *= fit;
    let g = gap * fit;
    let (placed, total) = pack(kinds, cols, col_w, g).unwrap();
    let grid_w = col_w * cols as f32 + g * (cols - 1) as f32;
    let ox = avail.x as f32 + (avail.w as f32 - grid_w) / 2.0;
    let oy = avail.y as f32 + ((avail.h as f32 - total) / 2.0).max(0.0);
    for p in placed {
        let x = ox + p.col as f32 * (col_w + g);
        let w = col_w * p.span as f32 + g * (p.span - 1) as f32;
        let r = Rect::new(
            x.round() as i32,
            (oy + p.y).round() as i32,
            w.round() as i32,
            p.h.round() as i32,
        );
        base.panels.push((p.kind, r));
    }
    base.scale = (col_w / 440.0).clamp(0.45, 3.0);
    base
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(w: i32, h: i32, primary: bool) -> Monitor {
        Monitor {
            id: String::new(),
            x: 0,
            y: 0,
            w,
            h,
            work: Rect::new(0, 0, w, h - 48),
            primary,
        }
    }

    #[test]
    fn spreads_without_duplicates() {
        let ms = vec![mon(1920, 1080, true), mon(1080, 1920, false)];
        let a = assign(&ms, &LayoutCfg::default());
        let total: usize = a.iter().map(|v| v.len()).sum();
        assert_eq!(total, ALL_PANELS.len());
        assert!(a[0].contains(&PanelKind::Clock));
        assert!(!a[1].is_empty());
    }

    #[test]
    fn panels_fit_inside_screen() {
        for (w, h) in [
            (1920, 1080),
            (1080, 1920),
            (2560, 1440),
            (3440, 1440),
            (1280, 800),
        ] {
            let m = mon(w, h, true);
            let l = layout(&m, &ALL_PANELS, &LayoutCfg::default(), 0, 1);
            assert_eq!(l.panels.len(), ALL_PANELS.len());
            for (_, r) in &l.panels {
                assert!(
                    r.x >= 0 && r.y >= 0 && r.right() <= w && r.bottom() <= h,
                    "{w}x{h}: {r:?}"
                );
            }
        }
    }
}

//! Which widgets go on which monitor, and where they sit.
//!
//! Widgets are small and fixed-size (scaled with the screen), stacked into a
//! compact cluster anchored to one side of the screen so the artwork stays
//! the main thing. With several monitors the widgets are spread between them:
//! the clock stays on the primary display and the art card prefers another.

use crate::canvas::Rect;
use crate::config::LayoutCfg;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Widget {
    Clock,
    Cpu,
    Gpu,
    System,
    Activity,
    Peaks,
    Card,
}

pub const ALL_WIDGETS: [Widget; 7] = [Widget::Clock, Widget::Cpu, Widget::Gpu, Widget::System, Widget::Activity, Widget::Peaks, Widget::Card];

impl Widget {
    pub fn from_name(s: &str) -> Option<Widget> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "clock" | "time" => Widget::Clock,
            "cpu" | "processor" => Widget::Cpu,
            "gpu" | "graphics" => Widget::Gpu,
            "system" | "memory" | "mem" | "network" | "net" | "disk" => Widget::System,
            "activity" | "graph" | "graphs" | "power" => Widget::Activity,
            "peaks" | "peak" => Widget::Peaks,
            "card" | "art" | "image" => Widget::Card,
            _ => return None,
        })
    }

    /// Size at 1080p, in pixels.
    fn size(self) -> (f32, f32) {
        match self {
            Widget::Clock => (560.0, 196.0),
            Widget::Cpu => (440.0, 160.0),
            Widget::Gpu => (440.0, 160.0),
            Widget::System => (440.0, 144.0),
            Widget::Activity => (440.0, 150.0),
            Widget::Peaks => (440.0, 150.0),
            Widget::Card => (300.0, 410.0),
        }
    }

    fn weight(self) -> f32 {
        let (w, h) = self.size();
        w * h
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    TopLeft,
    Left,
    BottomLeft,
    TopRight,
    Right,
    BottomRight,
}

impl Anchor {
    /// The same height on the left or the right side of the screen.
    pub fn on_side(self, right: bool) -> Anchor {
        match (self, right) {
            (Anchor::TopLeft | Anchor::TopRight, false) => Anchor::TopLeft,
            (Anchor::TopLeft | Anchor::TopRight, true) => Anchor::TopRight,
            (Anchor::Left | Anchor::Right, false) => Anchor::Left,
            (Anchor::Left | Anchor::Right, true) => Anchor::Right,
            (Anchor::BottomLeft | Anchor::BottomRight, false) => Anchor::BottomLeft,
            (Anchor::BottomLeft | Anchor::BottomRight, true) => Anchor::BottomRight,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub id: String,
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
    pub widgets: Vec<(Widget, Rect)>,
    /// Pixel scale relative to a 1080p screen.
    pub u: f32,
    pub index: usize,
    pub count: usize,
    pub portrait: bool,
    /// True when the theme's own arrangement was used (not the stack).
    pub arranged: bool,
}

pub fn sort_monitors(m: &mut [Monitor]) {
    m.sort_by_key(|x| (!x.primary, x.x, x.y));
}

pub fn assign(monitors: &[Monitor], cfg: &LayoutCfg, with_card: bool) -> Vec<Vec<Widget>> {
    let n = monitors.len();
    if n == 0 {
        return vec![];
    }
    let all: Vec<Widget> = ALL_WIDGETS.iter().copied().filter(|w| with_card || *w != Widget::Card).collect();
    if !cfg.monitors.is_empty() {
        return (0..n)
            .map(|i| cfg.monitors.get(i).map(|l| l.iter().filter_map(|s| Widget::from_name(s)).collect()).unwrap_or_default())
            .collect();
    }
    if !cfg.spread || n == 1 {
        return vec![all; n];
    }
    let mut out = vec![Vec::new(); n];
    let cap: Vec<f32> = monitors.iter().map(|m| (m.w as f32 * m.h as f32) / (1920.0 * 1080.0)).collect();
    let mut load = vec![0.0f32; n];
    out[0].push(Widget::Clock);
    load[0] += Widget::Clock.weight();
    if all.contains(&Widget::Card) {
        out[1].push(Widget::Card);
        load[1] += Widget::Card.weight();
    }
    for w in all.iter().filter(|w| !matches!(w, Widget::Clock | Widget::Card)) {
        let best = (0..n)
            .min_by(|&a, &b| ((load[a] + w.weight()) / cap[a]).partial_cmp(&((load[b] + w.weight()) / cap[b])).unwrap())
            .unwrap();
        out[best].push(*w);
        load[best] += w.weight();
    }
    out
}

/// Where a widget goes across the screen, relative to the usable area or to
/// another widget placed earlier.
#[derive(Clone, Copy, Debug)]
pub enum X {
    /// The point `f` of the way across; the widget's `a` point sits on it.
    At(f32, f32),
    /// Just left / right of another widget.
    Left(Widget),
    Right(Widget),
    /// Lined up with another widget: 0 left edges, 0.5 centres, 1 right edges.
    Under(Widget, f32),
}

#[derive(Clone, Copy, Debug)]
pub enum Y {
    At(f32, f32),
    Below(Widget),
    Above(Widget),
    /// Lined up with another widget: 0 tops, 1 bottoms.
    With(Widget, f32),
}

/// One candidate position. A theme lists these in order; each widget takes
/// the first one whose references are already placed. Offsets are in 1080p
/// pixels.
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub w: Widget,
    pub x: X,
    pub y: Y,
    pub width: Option<f32>,
    pub dx: f32,
    pub dy: f32,
}

pub const fn at(w: Widget, x: X, y: Y) -> Place {
    Place { w, x, y, width: None, dx: 0.0, dy: 0.0 }
}

pub const fn nudge(w: Widget, x: X, y: Y, dx: f32, dy: f32) -> Place {
    Place { w, x, y, width: None, dx, dy }
}

/// Try a theme's arrangement; None if it doesn't fit cleanly.
fn arrange(widgets: &[Widget], places: &[Place], avail: Rect, u: f32, mirror: bool) -> Option<Vec<(Widget, Rect)>> {
    let gap = 24.0 * u;
    let mut out: Vec<(Widget, Rect)> = Vec::new();
    let get = |out: &Vec<(Widget, Rect)>, w: Widget| out.iter().find(|p| p.0 == w).map(|p| p.1);
    let (ax, aw) = (avail.x as f32, avail.w as f32);
    // mirroring flips every horizontal rule
    let fx = |v: f32| if mirror { 1.0 - v } else { v };
    for p in places {
        if !widgets.contains(&p.w) || get(&out, p.w).is_some() {
            continue;
        }
        let (sw, sh) = p.w.size();
        let (ww, hh) = (p.width.unwrap_or(sw) * u, sh * u);
        let x = match p.x {
            X::At(f, a) => Some(ax + fx(f) * aw - fx(a) * ww),
            X::Left(o) | X::Right(o) => get(&out, o).map(|r| {
                let left = matches!(p.x, X::Left(_)) != mirror;
                if left { r.x as f32 - gap - ww } else { r.right() as f32 + gap }
            }),
            X::Under(o, a) => get(&out, o).map(|r| r.x as f32 + fx(a) * (r.w as f32 - ww)),
        };
        let y = match p.y {
            Y::At(f, a) => Some(avail.y as f32 + f * avail.h as f32 - a * hh),
            Y::Below(o) => get(&out, o).map(|r| r.bottom() as f32 + gap),
            Y::Above(o) => get(&out, o).map(|r| r.y as f32 - gap - hh),
            Y::With(o, a) => get(&out, o).map(|r| r.y as f32 + a * (r.h as f32 - hh)),
        };
        if let (Some(x), Some(y)) = (x, y) {
            let x = x + if mirror { -p.dx } else { p.dx } * u;
            let y = y + p.dy * u;
            // keep it on the screen
            let x = x.min(avail.right() as f32 - ww).max(ax);
            let y = y.min(avail.bottom() as f32 - hh).max(avail.y as f32);
            out.push((p.w, Rect::new(x.round() as i32, y.round() as i32, ww.round() as i32, hh.round() as i32)));
        }
    }
    if out.len() != widgets.len() {
        #[cfg(test)]
        eprintln!("unplaced: {:?}", widgets.iter().filter(|w| !out.iter().any(|o| o.0 == **w)).collect::<Vec<_>>());
        return None;
    }
    let pad = (6.0 * u) as i32;
    for (i, (_, a)) in out.iter().enumerate() {
        if a.x < avail.x || a.y < avail.y || a.right() > avail.right() || a.bottom() > avail.bottom() {
            return None;
        }
        for (_, b) in &out[i + 1..] {
            if !a.inset(-pad).intersect(b).is_empty() {
                #[cfg(test)]
                eprintln!("overlap {a:?} {b:?}");
                return None;
            }
        }
    }
    Some(out)
}

/// On a tall screen keep the upper portion free for the artwork. Pack
/// the clock and one short panel beside the card, then pair the rest.
fn portrait_rows(widgets: &[Widget], avail: Rect, scale: f32, mirror: bool) -> (Vec<(Widget, Rect)>, f32) {
    let mut items = Vec::new();
    let mut rest: Vec<_> = widgets.iter().copied().filter(|w| !matches!(w, Widget::Card | Widget::Clock)).collect();
    let clock = widgets.contains(&Widget::Clock);
    let card = widgets.contains(&Widget::Card);
    let mut height = 0.;
    if clock {
        items.push((Widget::Clock, 0., height));
        height = 196.;
    }
    if card {
        items.push((Widget::Card, 604., 0.));
        if !clock && !rest.is_empty() {
            items.push((rest.remove(0), 0., 0.));
            height = 160.;
        }
        if rest.len() % 2 == 1 {
            items.push((rest.pop().unwrap(), 0., height + 24.));
        }
        height = 410.;
    }
    for row in rest.chunks(2) {
        if height > 0. {
            height += 24.;
        }
        for (i, &w) in row.iter().enumerate() {
            items.push((w, 464. * i as f32, height));
        }
        height += row.iter().map(|w| w.size().1).fold(0., f32::max);
    }
    let u = scale.min(avail.w as f32 / 904.).min(avail.h as f32 * 0.63 / height);
    let left = avail.x as f32 + (avail.w as f32 - 904. * u) * 0.5;
    let top = avail.bottom() as f32 - height * u;
    let placed = items
        .into_iter()
        .map(|(widget, x, y)| {
            let (w, h) = widget.size();
            let x = if mirror { 904. - w - x } else { x };
            (
                widget,
                Rect::new(
                    (left + x * u).round() as i32,
                    (top + y * u).round() as i32,
                    (w * u).round() as i32,
                    (h * u).round() as i32,
                ),
            )
        })
        .collect();
    (placed, u)
}

impl MonitorLayout {
    pub fn space_above(&self) -> f32 {
        self.widgets.iter().map(|(_, r)| r.y).min().unwrap_or(self.h) as f32
    }
}

pub fn layout(mon: &Monitor, widgets: &[Widget], cfg: &LayoutCfg, anchor: Anchor, places: &[Place], mirror: bool, index: usize, count: usize) -> MonitorLayout {
    let short = mon.w.min(mon.h) as f32;
    let work = if mon.work.is_empty() { Rect::new(0, 0, mon.w, mon.h) } else { mon.work };
    let margin = (short * cfg.margin.clamp(0.0, 0.25)).round() as i32;
    let avail = work.inset(margin);
    let mut u = short / 1080.0 * cfg.scale.clamp(0.4, 3.0);
    let mut out = MonitorLayout { w: mon.w, h: mon.h, work, widgets: vec![], u, index, count, portrait: mon.h > mon.w, arranged: false };
    if widgets.is_empty() || avail.is_empty() {
        return out;
    }
    if out.portrait && !places.is_empty() {
        (out.widgets, out.u) = portrait_rows(widgets,avail,u,mirror);
        out.arranged = true;
        return out;
    }
    // A theme's own arrangement on wide screens, shrinking a little if needed.
    if !places.is_empty() && !out.portrait {
        let mut k = u;
        for _ in 0..5 {
            if let Some(ws) = arrange(widgets, places, avail, k, mirror) {
                out.widgets = ws;
                out.u = k;
                out.arranged = true;
                return out;
            }
            k *= 0.92;
        }
    }
    let stack: Vec<Widget> = widgets.iter().copied().filter(|w| *w != Widget::Card).collect();
    let card = widgets.contains(&Widget::Card);

    // Rather than wrap into a second column over the art, shrink a little.
    let need: f32 = stack.iter().map(|w| w.size().1 * u).sum::<f32>() + 16.0 * u * stack.len().saturating_sub(1) as f32;
    if need > avail.h as f32 && avail.h as f32 / need >= 0.78 {
        u *= avail.h as f32 / need * 0.995;
    }

    for _ in 0..6 {
        let gap = 16.0 * u;
        // split the stack into columns that fit the available height
        let mut cols: Vec<Vec<(Widget, f32, f32)>> = vec![vec![]];
        let mut col_h = 0.0;
        for w in &stack {
            let (sw, sh) = w.size();
            let (sw, sh) = (sw * u, sh * u);
            if col_h > 0.0 && col_h + gap + sh > avail.h as f32 {
                cols.push(vec![]);
                col_h = 0.0;
            }
            col_h += if col_h > 0.0 { gap + sh } else { sh };
            cols.last_mut().unwrap().push((*w, sw, sh));
        }
        cols.retain(|c| !c.is_empty());
        let col_w: Vec<f32> = cols.iter().map(|c| c.iter().map(|x| x.1).fold(0.0, f32::max)).collect();
        let col_h: Vec<f32> = cols.iter().map(|c| c.iter().map(|x| x.2).sum::<f32>() + gap * (c.len().max(1) - 1) as f32).collect();
        let (cw, ch) = Widget::Card.size();
        let (cw, ch) = (cw * u, ch * u);
        let stack_w = col_w.iter().sum::<f32>() + gap * 1.5 * (cols.len().max(1) - 1) as f32;
        let stack_h = col_h.iter().cloned().fold(0.0, f32::max);
        // card beside the stack, or above it on narrow screens
        let side = !card || stack_w + gap * 2.0 + cw <= avail.w as f32;
        let (total_w, total_h) = if !card {
            (stack_w, stack_h)
        } else if side {
            (stack_w + if stack.is_empty() { 0.0 } else { gap * 2.0 } + cw, stack_h.max(ch))
        } else {
            (stack_w.max(cw), stack_h + gap * 2.0 + ch)
        };
        if (total_w > avail.w as f32 || total_h > avail.h as f32) && u > 0.3 {
            u *= ((avail.w as f32 / total_w).min(avail.h as f32 / total_h) * 0.98).min(0.95);
            continue;
        }
        let right = matches!(anchor, Anchor::Right | Anchor::TopRight | Anchor::BottomRight);
        let ox = if right { avail.right() as f32 - total_w } else { avail.x as f32 };
        let oy = match anchor {
            Anchor::TopLeft | Anchor::TopRight => avail.y as f32,
            Anchor::Left | Anchor::Right => avail.y as f32 + (avail.h as f32 - total_h) / 2.0,
            Anchor::BottomLeft | Anchor::BottomRight => avail.bottom() as f32 - total_h,
        };
        let out_portrait = out.portrait;
        let mut place = |w: Widget, x: f32, y: f32, ww: f32, hh: f32| {
            out.widgets.push((w, Rect::new(x.round() as i32, y.round() as i32, ww.round() as i32, hh.round() as i32)));
        };
        let (mut sx, sy) = (ox, oy);
        if card {
            // With room to spare the card takes the opposite bottom corner,
            // leaving the middle of the screen to the art.
            let lone = !stack.is_empty() && !out_portrait && avail.w as f32 > total_w + cw * 1.5;
            if lone {
                let card_x = if right { avail.x as f32 } else { avail.right() as f32 - cw };
                if right {
                    sx = ox + cw + gap * 2.0;
                }
                place(Widget::Card, card_x, avail.bottom() as f32 - ch, cw, ch);
            } else if side {
                // card on the outer side when anchored right, inner side otherwise
                let card_x = if right { ox } else { ox + stack_w + if stack.is_empty() { 0.0 } else { gap * 2.0 } };
                if right {
                    sx = ox + cw + gap * 2.0;
                }
                place(Widget::Card, card_x, oy, cw, ch);
            } else {
                place(Widget::Card, ox, oy, cw, ch);
            }
        }
        let sy = if card && !side { sy + ch + gap * 2.0 } else { sy };
        let mut x = sx;
        for (ci, c) in cols.iter().enumerate() {
            let mut y = sy;
            for (w, ww, hh) in c {
                place(*w, x, y, *ww, *hh);
                y += hh + gap;
            }
            x += col_w[ci] + gap * 1.5;
        }
        break;
    }
    out.u = u;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mon(w: i32, h: i32, primary: bool) -> Monitor {
        Monitor { id: String::new(), x: 0, y: 0, w, h, work: Rect::new(0, 0, w, h - 48), primary }
    }

    #[test]
    fn spreads_without_duplicates() {
        let ms = vec![mon(1920, 1080, true), mon(1080, 1920, false)];
        let a = assign(&ms, &LayoutCfg::default(), true);
        let total: usize = a.iter().map(|v| v.len()).sum();
        assert_eq!(total, ALL_WIDGETS.len());
        assert!(a[0].contains(&Widget::Clock));
        assert!(a[1].contains(&Widget::Card));
    }

    #[test]
    fn widgets_fit_inside_screen() {
        for (w, h) in [(1920, 1080), (1080, 1920), (2560, 1440), (3440, 1440), (1280, 800), (800, 1280)] {
            for anchor in [Anchor::TopLeft, Anchor::Left, Anchor::BottomLeft, Anchor::Right, Anchor::BottomRight] {
                let m = mon(w, h, true);
                let l = layout(&m, &ALL_WIDGETS, &LayoutCfg::default(), anchor, &[], false, 0, 1);
                assert_eq!(l.widgets.len(), ALL_WIDGETS.len());
                check(&l, &format!("{w}x{h} {anchor:?}"));
            }
        }
    }

    fn check(l: &MonitorLayout, what: &str) {
        for (_, r) in &l.widgets {
            assert!(r.x >= 0 && r.y >= 0 && r.right() <= l.w && r.bottom() <= l.h, "{what}: {r:?}");
        }
        for (i, (a, r)) in l.widgets.iter().enumerate() {
            for (b, o) in &l.widgets[i + 1..] {
                assert!(r.intersect(o).is_empty(), "{what}: {a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn portrait_keeps_art_clear_for_every_widget_subset() {
        let m = mon(1080, 1920, true);
        let cfg = LayoutCfg { scale: 1.2, ..Default::default() };
        let theme = crate::theme::get("lunar");
        for mask in 1..128 {
            let ws: Vec<_> = ALL_WIDGETS.iter().copied().filter(|w| mask & (1 << (*w as usize)) != 0).collect();
            for mirror in [false, true] {
                let l = layout(&m, &ws, &cfg, theme.anchor_portrait, theme.places, mirror, 0, 1);
                check(&l, "portrait");
                assert_eq!(ws.len(), l.widgets.len());
                let (_, cy, r) = crate::theme::lunar_moon(&l);
                assert!(cy + 1.56 * r < l.space_above());
            }
        }
    }

    #[test]
    fn theme_arrangements_fit() {
        let subsets: [&[Widget]; 3] = [&ALL_WIDGETS, &[Widget::Clock, Widget::Cpu, Widget::Gpu, Widget::System, Widget::Peaks], &[Widget::Card, Widget::Activity]];
        for entry in crate::theme::THEMES {
            let name = entry.name;
            let t = crate::theme::get(name);
            for (w, h) in [(3840, 2160), (1920, 1080), (2560, 1440), (3440, 1440), (1280, 800), (1366, 768), (1080, 1920)] {
                for ws in subsets {
                    for mirror in [false, true] {
                        let m = mon(w, h, true);
                        let l = layout(&m, ws, &LayoutCfg::default(), t.anchor, t.places, mirror, 0, 1);
                        assert_eq!(l.widgets.len(), ws.len(), "{name} {w}x{h}");
                        check(&l, &format!("{name} {w}x{h} mirror={mirror}"));
                        if w > h && w >= 1920 {
                            assert!(l.arranged, "{name} {w}x{h} {ws:?} fell back to the stack");
                        }
                    }
                }
            }
        }
    }
}

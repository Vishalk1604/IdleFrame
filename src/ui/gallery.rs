use super::*;
use crate::theme::{Category, THEMES};

const TOP: f32 = 128.;
const HEIGHT: f32 = 308.;
const STEP: f32 = 160.;
const COLS: usize = 3;
const FILTERS: [(Category, &str, f32); 5] = [
    (Category::All, "ALL", 51.),
    (Category::Silver, "LIQUID METAL", 115.),
    (Category::Sky, "NIGHT SKY", 95.),
    (Category::Minimal, "MINIMAL", 83.),
    (Category::Cyber, "CYBERSIGILISM", 122.),
];

pub(crate) struct Gallery {
    category: Category,
    offset: f32,
    drag: Option<f32>,
    thumbs: Vec<Canvas>,
    current: Option<&'static str>,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            category: Category::All,
            offset: 0.,
            drag: None,
            thumbs: Vec::new(),
            current: None,
        }
    }
}

fn thumbnail(data: &[u8], w: i32, h: i32) -> Canvas {
    let mut out = Canvas::new(w, h);
    if let Ok(img) = image::load_from_memory(data) {
        let small = img
            .resize_exact(w as u32, h as u32, image::imageops::FilterType::Lanczos3)
            .into_rgb8();
        for (d, p) in out.px.iter_mut().zip(small.pixels()) {
            *d = u32::from_be_bytes([0, p[0], p[1], p[2]]);
        }
    }
    out
}

impl Gallery {
    #[cfg(test)]
    pub(crate) fn refresh_proofs(&mut self, scale: f32) {
        // The proof generator has just written fresh thumbnails after compilation.
        self.thumbs = THEMES
            .iter()
            .map(|e| {
                let data = std::fs::read(format!("assets/thumbs/{}.jpg", e.name)).unwrap();
                thumbnail(&data, (224. * scale) as i32, (126. * scale) as i32)
            })
            .collect();
    }

    pub(crate) fn select(&mut self, category: Category) {
        self.category = category;
        self.offset = 0.;
        self.drag = None;
    }

    pub(crate) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub(crate) fn wheel(&mut self, delta: i32, mouse: Option<(i32, i32)>, s: f32) {
        if mouse.is_some_and(|(x, y)| {
            (24. * s..736. * s).contains(&(x as f32))
                && (TOP * s..(TOP + HEIGHT) * s).contains(&(y as f32))
        }) {
            self.offset -= delta as f32 * STEP / 120.;
        }
    }

    pub(super) fn draw(
        &mut self,
        cv: &mut Canvas,
        f: &mut Fonts,
        s: f32,
        current: &'static str,
        accent: u32,
        mouse: Option<(i32, i32)>,
        pressed: bool,
        hits: &mut Vec<(Rect, Action)>,
    ) {
        let px = |n: f32| (n * s).round() as i32;
        let rect = |x, y, w, h| Rect::new(px(x), px(y), px(w), px(h));
        let hot = |r: Rect| {
            mouse.is_some_and(|(x, y)| x >= r.x && x < r.right() && y >= r.y && y < r.bottom())
        };
        let mut x = 24.;
        for (category, text, w) in FILTERS {
            let r = rect(x, 89., w, 28.);
            let on = category == self.category;
            if on || hot(r) {
                cv.fill(r, if on { TRACK } else { CARD });
            }
            if on {
                cv.fill(rect(x, 115., w, 2.), accent);
            }
            f.draw_center(
                cv,
                Face::Mono,
                10.5 * s,
                (x + w / 2.) * s,
                107. * s,
                text,
                if on { TEXT } else { DIM },
                0.8 * s,
            );
            hits.push((r, Action::Category(category)));
            x += w + 6.;
        }
        let filtered: Vec<_> = THEMES
            .iter()
            .enumerate()
            .filter(|(_, e)| self.category == Category::All || self.category == e.category)
            .collect();
        let count = filtered.len();
        f.draw_right(
            cv,
            Face::Mono,
            10.5 * s,
            736. * s,
            107. * s,
            &format!("{count:02} SHOWN    /    {} ACTIVE", current.to_uppercase()),
            accent,
            0.8 * s,
        );
        let content = count.div_ceil(COLS) as f32 * STEP - 12.;
        let limit = (content - HEIGHT).max(0.);
        if self.current != Some(current) {
            if let Some(index) = filtered.iter().position(|(_, e)| e.name == current) {
                let y = (index / COLS) as f32 * STEP;
                self.offset = self.offset.clamp(y + 148. - HEIGHT, y);
            }
            self.current = Some(current);
        }
        self.offset = self.offset.clamp(0., limit);
        if limit > 0. {
            let track = rect(721., TOP, 15., HEIGHT);
            let h = HEIGHT * HEIGHT / content;
            let y = TOP + self.offset * HEIGHT / content;
            if pressed {
                if let Some((_, my)) = mouse {
                    let mouse_y = my as f32 / s;
                    if self.drag.is_none() && hot(track) {
                        self.drag = Some(if (y..y + h).contains(&mouse_y) {
                            mouse_y - y
                        } else {
                            h / 2.
                        });
                    }
                    if let Some(grab) = self.drag {
                        self.offset = ((mouse_y - TOP - grab) * content / HEIGHT).clamp(0., limit);
                    }
                }
            } else {
                self.drag = None;
            }
            cv.fill(rect(728., TOP, 5., HEIGHT), TRACK);
            cv.fill(
                rect(728., TOP + self.offset * HEIGHT / content, 5., h),
                if hot(track) || self.dragging() {
                    accent
                } else {
                    DIM
                },
            );
        }
        let size = rect(0., 0., 224., 126.);
        if self
            .thumbs
            .first()
            .is_none_or(|t| t.w != size.w || t.h != size.h)
        {
            // a few at a time on separate threads, so the window opens at once
            self.thumbs = std::thread::scope(|s| {
                let jobs: Vec<_> = THEMES
                    .chunks(THEMES.len().div_ceil(5))
                    .map(|c| s.spawn(move || c.iter().map(|e| thumbnail(e.thumb, size.w, size.h)).collect::<Vec<_>>()))
                    .collect();
                jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
            });
        }
        let viewport = rect(24., TOP, 696., HEIGHT).intersect(&cv.bounds());
        cv.set_clip(viewport);
        for (index, (id, entry)) in filtered.into_iter().enumerate() {
            let x = 24. + (index % COLS) as f32 * 236.;
            let y = TOP + (index / COLS) as f32 * STEP - self.offset;
            let r = rect(x, y, 224., 148.);
            let hit = r.intersect(&viewport);
            if hit.is_empty() {
                continue;
            }
            let selected = entry.name == current;
            cv.fill(
                r,
                if selected {
                    accent
                } else if hot(hit) {
                    TRACK
                } else {
                    CARD
                },
            );
            let thumb = &self.thumbs[id];
            let image = Rect::new(r.x, r.y, thumb.w, thumb.h).intersect(&viewport);
            for line in image.y..image.bottom() {
                let src = ((line - r.y) * thumb.w + image.x - r.x) as usize;
                let dst = (line * cv.w + image.x) as usize;
                cv.px[dst..dst + image.w as usize]
                    .copy_from_slice(&thumb.px[src..src + image.w as usize]);
            }
            cv.frame(
                r,
                if selected { px(2.) } else { 1 },
                if selected {
                    accent
                } else if hot(hit) {
                    DIM
                } else {
                    TRACK
                },
                255,
                255,
            );
            let col = if selected { BG } else { TEXT };
            f.draw(
                cv,
                Face::Mono,
                11. * s,
                (x + 9.) * s,
                (y + 141.) * s,
                &entry.name.to_uppercase(),
                col,
                1.35 * s,
            );
            if selected {
                f.draw_right(
                    cv,
                    Face::Mono,
                    9. * s,
                    (x + 215.) * s,
                    (y + 140.) * s,
                    "ACTIVE",
                    BG,
                    s,
                );
            } else if let Some((_, desc)) = entry.title.split_once(" — ") {
                f.draw_right(
                    cv,
                    Face::Mono,
                    10. * s,
                    (x + 215.) * s,
                    (y + 141.) * s,
                    desc,
                    DIM,
                    0.25 * s,
                );
            }
            hits.push((hit, Action::Set("theme", Value::String(entry.name.into()))));
        }
        cv.reset_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_filters_and_clips_hits() {
        let mut f = Fonts::load("", "").unwrap();
        let mut gallery = Gallery::default();
        let s = 1.25;
        let mut cv = Canvas::new(
            (WIDTH as f32 * s) as i32,
            (super::super::HEIGHT as f32 * s) as i32,
        );
        let mut visible = |g: &mut Gallery, mouse, pressed| {
            let mut hits = vec![];
            g.draw(
                &mut cv, &mut f, s, "liquid", TEXT, mouse, pressed, &mut hits,
            );
            assert_eq!(cv.clip(), cv.bounds());
            hits.into_iter()
                .filter_map(|(r, a)| {
                    if let Action::Set("theme", Value::String(name)) = a {
                        assert!(
                            r.y >= (TOP * s) as i32 && r.bottom() <= ((TOP + HEIGHT) * s) as i32
                        );
                        Some(name)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(visible(&mut gallery, None, false).len(), 6);
        gallery.wheel(-120, Some((100, 700)), s);
        assert_eq!(gallery.offset, 0.);
        gallery.wheel(-45, Some((100, 220)), s);
        assert_eq!(visible(&mut gallery, None, false).len(), 9);
        gallery.wheel(-720, Some((100, 220)), s);
        let last = visible(&mut gallery, None, false);
        assert_eq!(last.len(), 6);
        assert_eq!(last.last().unwrap(), "starfield");
        visible(&mut gallery, Some((912, 400)), true);
        assert!(gallery.dragging());
        assert_eq!(visible(&mut gallery, Some((912, 144)), true)[0], "liquid");
        visible(&mut gallery, None, false);
        assert!(!gallery.dragging());
        gallery.select(Category::Silver);
        assert_eq!(
            visible(&mut gallery, None, false),
            ["liquid", "liquid2", "tide", "veil", "mercury"]
        );
        gallery.select(Category::Cyber);
        assert_eq!(
            visible(&mut gallery, None, false),
            ["reliquary", "nocturne", "vesper"]
        );
        gallery.select(Category::Minimal);
        assert_eq!(visible(&mut gallery, None, false), ["axis", "fold", "mono"]);
        for key in ["sigil", "thorn", "seraph", "nova"] {
            assert_eq!(theme::get(key).name, "vesper");
        }
    }
}

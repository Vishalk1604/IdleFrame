//! Regenerate gallery art and documentation from real widget layouts with
//! reproducible sample data. Run cargo test --release render_gallery -- --ignored.
use super::*;
use crate::{layout, sensors, theme, ui};
use chrono::TimeZone;
use image::imageops::{resize, FilterType};
use std::fs::{create_dir_all, File};

fn rgb(cv: &Canvas) -> image::RgbImage {
    image::RgbImage::from_fn(cv.w as u32, cv.h as u32, |x, y| {
        let p = cv.px[y as usize * cv.w as usize + x as usize];
        image::Rgb([(p >> 16) as u8, (p >> 8) as u8, p as u8])
    })
}

#[test]
#[ignore]
fn render_gallery() {
    let mut fonts = Fonts::load("", "").unwrap();
    let now = Local.with_ymd_and_hms(2026, 12, 20, 21, 38, 42).unwrap();
    let mut cfg = Config::default();
    let mut snap = Snapshot {
        cpu_name: "Ryzen 7 7800X3D".into(),
        cpu_freq_mhz: Some(4620.),
        cpu_power: Some(61.4),
        cpu_temp: Some(54.),
        cpu_cores: vec![
            7., 31., 13., 26., 39., 75., 68., 54., 25., 15., 22., 61., 54., 18., 5., 22.,
        ],
        gpu: Some(sensors::GpuStats {
            name: "GeForce RTX 4070".into(),
            awake: true,
            temp: Some(61.),
            power: Some(123.7),
            clock_core: Some(2490),
            clock_mem: Some(10501),
            vram_total: Some(12 << 30),
            vram_used: Some(7 << 30),
            power_limit: Some(200.),
            pstate: Some(2),
            ..Default::default()
        }),
        mem_total: 32 << 30,
        mem_used: 14 << 30,
        net_rx: Some(2450085.),
        net_tx: Some(310005.),
        disk_read: Some(13200000.),
        disk_write: Some(750000.),
        uptime_secs: 31245,
        ..Default::default()
    };
    let mut hist = History::new();
    let mut peaks = Peaks::new((13, 2));
    let mut rng = art::Rng::new(18);
    for i in 0..sensors::HISTORY {
        let t = i as f32;
        snap.cpu_usage = Some(12. + (t * 0.23).sin().abs() * rng.range(9., 48.));
        snap.gpu.as_mut().unwrap().usage = Some(54. + (t * 0.13).sin() * 18. + rng.range(-9., 9.));
        snap.gpu.as_mut().unwrap().power =
            Some(105. + (t * 0.13).sin() * 25. + rng.range(-16., 16.));
        hist.push(&snap);
        peaks.update(&snap, (21, 35 + i as u32 / 60));
    }
    create_dir_all("target/proofs").unwrap();
    create_dir_all("assets/thumbs").unwrap();
    for entry in theme::THEMES {
        let name = entry.name;
        cfg.theme = name.into();
        let t = crate::pick_theme(&cfg);
        let mon = layout::Monitor {
            id: String::new(),
            x: 0,
            y: 0,
            w: 3840,
            h: 2160,
            work: Rect::new(0, 0, 3840, 2160),
            primary: true,
        };
        let l = layout::layout(
            &mon,
            &layout::ALL_WIDGETS,
            &cfg.layout,
            t.anchor,
            t.places,
            false,
            0,
            1,
        );
        let mut screen = Screen::new(l);
        screen.draw_static(&mut fonts, &t, &CardSource::Art(t.card), now);
        let frame = Frame {
            cfg: &cfg,
            now,
            snap: &snap,
            hist: &hist,
            peaks: &peaks,
            own_w: Some(0.18),
            own_wh: 2.46,
        };
        screen.draw_dynamic(&mut fonts, &t, &frame, &|_| true);
        let img = rgb(&screen.canvas);
        img.save(format!("target/proofs/{name}.png")).unwrap();
        resize(&img, 1280, 720, FilterType::Lanczos3)
            .save(format!("docs/theme-{name}.png"))
            .unwrap();
        let mut thumb = resize(&img, 560, 315, FilterType::Lanczos3);
        for v in thumb.as_mut() {
            *v = ((*v as f32 / 255.).powf(0.77) * 255.).round() as u8;
        }
        let file = File::create(format!("assets/thumbs/{name}.jpg")).unwrap();
        image::codecs::jpeg::JpegEncoder::new_with_quality(file, 94)
            .encode_image(&thumb)
            .unwrap();
    }
    cfg.theme = "liquid2".into();
    let mut cv = Canvas::new(ui::WIDTH * 2, ui::HEIGHT * 2);
    let mut state = ui::State::new();
    state.gallery.refresh_proofs(2.);
    state.draw(&mut cv, &mut fonts, &cfg, false, None, false, 2.);
    rgb(&cv).save("docs/settings.png").unwrap();
}

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod art;
mod canvas;
mod config;
#[cfg_attr(not(windows), allow(dead_code))]
mod display;
mod font;
mod layout;
mod liquid;
mod metal;
mod rt;
mod plates;
mod platform;
mod render;
mod selfpower;
mod sensors;
mod sigil;
mod theme;
mod ui;
#[cfg_attr(not(windows), allow(dead_code))]
mod ui_display;

use canvas::Rect;
use chrono::{Datelike, Timelike};
use config::Config;
use font::Fonts;
use layout::Monitor;
use render::{CardSource, Frame, Screen};
use sensors::{History, Peaks, Sensors, Snapshot};
use theme::Theme;

pub fn log(msg: &str) {
    let line = format!("[{}] {msg}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    eprint!("{line}");
    let dir = config::config_dir();
    let p = dir.join("idleframe.log");
    // keep the log tiny
    if std::fs::metadata(&p).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::remove_file(&p);
    }
    if std::fs::create_dir_all(&dir).is_ok() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = f.write_all(line.as_bytes());
        }
    }
}

pub struct App {
    pub cfg: Config,
    cfg_path: Option<String>,
    pub fonts: Fonts,
    pub theme: Theme,
    /// None until opened (cold, that can take seconds).
    sensors: Option<Sensors>,
    opening: Option<std::sync::mpsc::Receiver<Opened>>,
    pub hist: History,
    pub peaks: Peaks,
    pub snap: Snapshot,
    /// What is on screen: `snap`, or on the way to it while animating.
    view: Snapshot,
    from: Snapshot,
    anim_start: Option<std::time::Instant>,
    day: u32,
    rebuild: bool,
    /// IdleFrame's own (estimated) power use.
    pub meter: selfpower::Meter,
}

fn hm() -> (u32, u32) {
    let n = chrono::Local::now();
    (n.hour(), n.minute())
}

fn pick_theme(cfg: &Config) -> Theme {
    let mut t = theme::get(&cfg.theme);
    t.pal.accent = theme::accent_color(&cfg.accent);
    t
}

const ANIM_SECS: f32 = 0.4;

/// Whether easing between two samples would be noticeable; if not, the frames
/// aren't worth drawing.
fn visibly_different(a: &Snapshot, b: &Snapshot) -> bool {
    let d = |x: Option<f32>, y: Option<f32>| (x.unwrap_or(0.0) - y.unwrap_or(0.0)).abs();
    let gpu = |s: &Snapshot| s.gpu.as_ref().and_then(|g| g.usage);
    d(a.cpu_usage, b.cpu_usage) >= 4.0 || d(gpu(a), gpu(b)) >= 4.0 || a.cpu_cores.iter().zip(&b.cpu_cores).any(|(x, y)| (x - y).abs() >= 25.0)
}

/// Blend the numbers of two samples; everything else comes from `to`.
fn lerp(from: &Snapshot, to: &Snapshot, t: f32) -> Snapshot {
    let f = |a: Option<f32>, b: Option<f32>| match (a, b) {
        (Some(a), Some(b)) => Some(a + (b - a) * t),
        _ => b,
    };
    let mut v = to.clone();
    v.cpu_usage = f(from.cpu_usage, to.cpu_usage);
    v.cpu_temp = f(from.cpu_temp, to.cpu_temp);
    v.cpu_power = f(from.cpu_power, to.cpu_power);
    v.cpu_freq_mhz = f(from.cpu_freq_mhz, to.cpu_freq_mhz);
    for (c, a) in v.cpu_cores.iter_mut().zip(&from.cpu_cores) {
        *c = a + (*c - a) * t;
    }
    if let (Some(g), Some(a)) = (v.gpu.as_mut(), from.gpu.as_ref()) {
        g.usage = f(a.usage, g.usage);
        g.temp = f(a.temp, g.temp);
        g.power = f(a.power, g.power);
    }
    v
}

/// Sensors opened on another thread, with their first sample.
struct Opened(Sensors, Snapshot);
// SAFETY: the handles inside (PDH query, NVML device, a read-only file
// mapping) aren't tied to the thread that opened them, and only one thread
// has them at a time.
unsafe impl Send for Opened {}

impl App {
    pub fn new(cfg_path: Option<String>) -> Result<App, String> {
        let cfg = config::load(cfg_path.as_deref());
        let fonts = Fonts::load(&cfg.fonts.display, &cfg.fonts.mono)?;
        Ok(App {
            theme: pick_theme(&cfg),
            sensors: None,
            opening: None,
            fonts,
            cfg,
            cfg_path,
            hist: History::new(),
            peaks: Peaks::new(hm()),
            snap: Snapshot::default(),
            view: Snapshot::default(),
            from: Snapshot::default(),
            anim_start: None,
            day: chrono::Local::now().ordinal(),
            rebuild: false,
            meter: selfpower::Meter::new(),
        })
    }

    pub fn reload_config(&mut self) {
        let cfg = config::load(self.cfg_path.as_deref());
        if cfg.fonts.display != self.cfg.fonts.display || cfg.fonts.mono != self.cfg.fonts.mono {
            match Fonts::load(&cfg.fonts.display, &cfg.fonts.mono) {
                Ok(f) => self.fonts = f,
                Err(e) => log(&e),
            }
        }
        self.theme = pick_theme(&cfg);
        if format!("{:?}", cfg.sensors) != format!("{:?}", self.cfg.sensors) {
            self.sensors = Some(Sensors::new(&cfg.sensors));
            self.opening = None;
        }
        self.cfg = cfg;
    }

    /// Change one setting from the tray or settings window, and remember it.
    pub fn set(&mut self, key: &str, value: toml::Value) {
        log(&format!("setting {key} = {value}"));
        config::save_setting(key, value);
        self.reload_config();
    }

    pub fn animating(&self) -> bool {
        self.anim_start.is_some()
    }

    /// Advance the value animation.
    pub fn animate(&mut self) {
        let Some(start) = self.anim_start else { return };
        let t = start.elapsed().as_secs_f32() / ANIM_SECS;
        if t >= 1.0 {
            self.view = self.snap.clone();
            self.anim_start = None;
        } else {
            let eased = 1.0 - (1.0 - t).powi(3);
            self.view = lerp(&self.from, &self.snap, eased);
        }
    }

    /// Stop animating and show the latest sample.
    pub fn settle(&mut self) {
        self.view = self.snap.clone();
        self.anim_start = None;
    }

    /// True once after midnight (the moon card and date art change daily).
    pub fn take_rebuild(&mut self) -> bool {
        std::mem::replace(&mut self.rebuild, false)
    }

    /// Open the sensors on another thread, so the wallpaper needn't wait for
    /// them. Until they are ready, ticks leave the readings blank.
    pub fn open_sensors(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        let cfg = self.cfg.sensors.clone();
        let spawned = std::thread::Builder::new().name("sensors".into()).spawn(move || {
            let mut s = Sensors::new(&cfg);
            let first = s.sample();
            let _ = tx.send(Opened(s, first));
        });
        self.opening = spawned.is_ok().then_some(rx);
    }

    /// True while the sensors are still being opened.
    pub fn opening(&self) -> bool {
        self.opening.is_some()
    }

    /// Take the sensors once they are open; true when that just happened.
    pub fn sensors_arrived(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        match self.opening.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(Opened(s, first))) => {
                self.sensors = Some(s);
                self.opening = None;
                self.take_sample(first);
                true
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.opening = None; // the next tick opens them itself
                false
            }
            _ => false,
        }
    }

    /// Sample all sensors once and update history and peaks.
    pub fn tick(&mut self) {
        if self.opening.is_none() {
            let cfg = &self.cfg.sensors;
            let s = self.sensors.get_or_insert_with(|| Sensors::new(cfg)).sample();
            self.take_sample(s);
        }
        let d = chrono::Local::now().ordinal();
        if d != self.day {
            self.day = d;
            self.rebuild = true;
        }
    }

    fn take_sample(&mut self, s: Snapshot) {
        self.from = self.view.clone();
        self.snap = s;
        self.meter.update(&self.snap);
        self.settle();
        self.hist.push(&self.snap);
        self.peaks.update(&self.snap, hm());
    }

    /// Ease from the previous sample to the one just taken.
    pub fn start_animation(&mut self) {
        if !self.from.cpu_cores.is_empty() && visibly_different(&self.from, &self.snap) {
            self.view = self.from.clone();
            self.anim_start = Some(std::time::Instant::now());
        }
    }

    fn card_source(&self) -> CardSource {
        let dir = config::cards_dir(&self.cfg);
        let mut imgs: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .map(|d| {
                d.flatten()
                    .map(|e| e.path())
                    .filter(|p| matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("png" | "jpg" | "jpeg")))
                    .collect()
            })
            .unwrap_or_default();
        imgs.sort();
        if imgs.is_empty() {
            CardSource::Art(self.theme.card)
        } else {
            let i = chrono::Local::now().ordinal() as usize % imgs.len();
            CardSource::Image(imgs[i].clone())
        }
    }

    /// Lay out widgets for the given monitors and draw their static layer.
    /// Where everything goes on each monitor, for the current settings.
    pub fn layouts(&self, mons: &[Monitor]) -> Vec<layout::MonitorLayout> {
        let assign = layout::assign(mons, &self.cfg.layout, self.cfg.card);
        mons.iter()
            .enumerate()
            .map(|(i, m)| {
                let mut anchor = if m.h > m.w { self.theme.anchor_portrait } else { self.theme.anchor };
                match self.cfg.position.as_str() {
                    "left" => anchor = anchor.on_side(false),
                    "right" => anchor = anchor.on_side(true),
                    _ => {}
                }
                let mirror = self.cfg.position == "right";
                layout::layout(m, &assign[i], &self.cfg.layout, anchor, self.theme.places, mirror, i, mons.len())
            })
            .collect()
    }

    /// False while some screen's art still has to be ray traced.
    pub fn art_ready(&self, mons: &[Monitor]) -> bool {
        self.layouts(mons).iter().all(|l| theme::ready(&self.theme, l))
    }

    /// Ray trace (and cache) the art for these monitors on a background
    /// thread at idle priority. The returned flag turns true when done.
    pub fn prewarm(&self, mons: &[Monitor]) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
        use std::sync::Arc;
        static GEN: AtomicU64 = AtomicU64::new(0);
        let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let layouts = self.layouts(mons);
        let name = self.theme.name;
        std::thread::Builder::new()
            .name("art".into())
            .spawn(move || {
                let t = theme::get(name);
                // a newer request supersedes this one
                theme::prewarm(&t, &layouts, &|| GEN.load(Ordering::SeqCst) != gen);
                flag.store(true, Ordering::SeqCst);
            })
            .ok();
        done
    }

    pub fn build_screens(&mut self, mons: &[Monitor]) -> Vec<Screen> {
        self.fonts.clear_cache();
        let card = self.card_source();
        let now = chrono::Local::now();
        self.layouts(mons)
            .into_iter()
            .map(|l| {
                let mut s = Screen::new(l);
                s.draw_static(&mut self.fonts, &self.theme, &card, now);
                s
            })
            .collect()
    }

    pub fn render(&mut self, screen: &mut Screen) -> Vec<Rect> {
        self.render_some(screen, &|_| true)
    }

    pub fn render_some(&mut self, screen: &mut Screen, which: &dyn Fn(layout::Widget) -> bool) -> Vec<Rect> {
        let fr = Frame { snap: &self.view, hist: &self.hist, peaks: &self.peaks, now: chrono::Local::now(), cfg: &self.cfg, own_w: self.meter.watts, own_wh: self.meter.lifetime_wh };
        screen.draw_dynamic(&mut self.fonts, &self.theme, &fr, which)
    }
}

fn bench(cfg_path: Option<String>) {
    let time = |name: &str, n: u32, f: &mut dyn FnMut()| {
        let t = std::time::Instant::now();
        for _ in 0..n {
            f();
        }
        println!("{name:<34} {:>9.2} ms", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
    };
    let cfg = config::load(cfg_path.as_deref());
    time("fonts", 1, &mut || drop(Fonts::load(&cfg.fonts.display, &cfg.fonts.mono)));
    let mut sensors = None;
    time("sensors: open", 1, &mut || sensors = Some(Sensors::new(&cfg.sensors)));
    let mut sensors = sensors.unwrap();
    time("sensors: first sample", 1, &mut || drop(sensors.sample()));
    std::thread::sleep(std::time::Duration::from_millis(1000));
    time("sensors: sample", 5, &mut || drop(sensors.sample()));
    let Ok(mut app) = App::new(cfg_path) else { return };
    app.tick();
    let mons = parse_monitors("1920x1080,1080x1920");
    for name in ["liquid2", "vesper", "ridge"] {
        app.theme = theme::get(name);
        time(&format!("{name}: build 2 screens (first)"), 1, &mut || drop(app.build_screens(&mons)));
        time(&format!("{name}: build 2 screens (again)"), 3, &mut || drop(app.build_screens(&mons)));
        let mut sc = app.build_screens(&mons);
        time(&format!("{name}: full redraw"), 1, &mut || sc.iter_mut().for_each(|s| drop(app.render(s))));
        time(&format!("{name}: each second"), 20, &mut || sc.iter_mut().for_each(|s| drop(app.render(s))));
        time(&format!("{name}: animation frame"), 20, &mut || {
            sc.iter_mut().for_each(|s| drop(app.render_some(s, &|k| matches!(k, layout::Widget::Cpu | layout::Widget::Gpu))))
        });
    }
    let mut cv = canvas::Canvas::new(ui::WIDTH, ui::HEIGHT);
    let mut st = ui::State::new();
    time("settings window: first frame", 1, &mut || drop(st.draw(&mut cv, &mut app.fonts, &app.cfg, false, None, false, 1.0)));
    time("settings window: next frames", 10, &mut || drop(st.draw(&mut cv, &mut app.fonts, &app.cfg, false, None, false, 1.0)));
}

/// "1920x1080,1080x1920@1920,0" -> monitors laid out left to right.
fn parse_monitors(spec: &str) -> Vec<Monitor> {
    let mut x = 0;
    let mut out = Vec::new();
    for (i, part) in spec.split(',').enumerate() {
        let (w, h) = part.split_once('x').unwrap_or(("1920", "1080"));
        let w: i32 = w.trim().parse().unwrap_or(1920);
        let h: i32 = h.trim().parse().unwrap_or(1080);
        let bar = if i == 0 { (h as f32 * 0.045) as i32 } else { 0 };
        out.push(Monitor {
            id: format!("virtual{i}"),
            x,
            y: 0,
            w,
            h,
            work: Rect::new(0, 0, w, h - bar),
            primary: i == 0,
        });
        x += w;
    }
    out
}

fn system_monitors() -> Option<Vec<Monitor>> {
    #[cfg(windows)]
    {
        Some(platform::windows::monitors())
    }
    #[cfg(target_os = "linux")]
    {
        platform::x11::monitors()
    }
}

const HELP: &str = "IdleFrame - a minimal live system-stats wallpaper

USAGE: idleframe [options]

  (no options)            run as the live wallpaper
  --config <file>         use this config file instead of the default
  --theme <name>          liquid, liquid2, tide, veil, mercury, lunar, aurora, ridge,
                          starfield, mono, axis, fold, reliquary, nocturne or vesper
  --settings              open the settings window (Windows)
  --snapshot <dir>        render each monitor once to <dir>/idleframe-N.bmp and exit
  --monitors <spec>       with --snapshot/--export: fake monitors, e.g. 2560x1440,1080x1920
  --seconds <n>           with --snapshot: sample for n seconds first (default 3)
  --export <dir>          keep re-rendering BMPs into <dir> (for Wayland wallpaper tools)
  --every <secs>          with --export: interval (default 30)
  --exec <cmd>            with --export: run after each frame; {file} {index} {output} are replaced
  --autostart on|off      start with your session (Windows: HKCU Run key, Linux: ~/.config/autostart)
  --version
";

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn render_to_dir(
    app: &mut App,
    mons: &[Monitor],
    dir: &std::path::Path,
) -> Vec<std::path::PathBuf> {
    let _ = std::fs::create_dir_all(dir);
    let mut screens = app.build_screens(mons);
    let mut files = Vec::new();
    for (i, s) in screens.iter_mut().enumerate() {
        app.render(s);
        let p = dir.join(format!("idleframe-{}.bmp", i + 1));
        if let Err(e) = s.canvas.save_bmp(&p) {
            log(&format!("writing {}: {e}", p.display()));
        }
        files.push(p);
    }
    files
}

#[cfg(target_os = "linux")]
fn set_autostart(on: bool) -> Result<(), String> {
    let dir = std::path::PathBuf::from(
        std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_default())),
    )
    .join("autostart");
    let f = dir.join("idleframe.desktop");
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let body = format!("[Desktop Entry]\nType=Application\nName=IdleFrame\nComment=Live system-stats wallpaper\nExec={}\nX-GNOME-Autostart-enabled=true\nNoDisplay=true\n", exe.display());
        std::fs::write(&f, body).map_err(|e| e.to_string())
    } else {
        let _ = std::fs::remove_file(f);
        Ok(())
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return;
    }
    if args.iter().any(|a| a == "--version") {
        println!("idleframe {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(v) = arg_value(&args, "--autostart") {
        let on = v == "on";
        #[cfg(windows)]
        let r = platform::windows::set_autostart(on);
        #[cfg(target_os = "linux")]
        let r = set_autostart(on);
        match r {
            Ok(()) => println!("autostart {}", if on { "enabled" } else { "disabled" }),
            Err(e) => eprintln!("autostart: {e}"),
        }
        return;
    }

    let mut app = match App::new(arg_value(&args, "--config")) {
        Ok(a) => a,
        Err(e) => {
            log(&e);
            std::process::exit(1);
        }
    };

    if let Some(t) = arg_value(&args, "--theme") {
        if arg_value(&args, "--snapshot").is_some() || arg_value(&args, "--export").is_some() {
            // previews don't change the saved choice
            app.cfg.theme = t;
            app.theme = pick_theme(&app.cfg);
        } else {
            app.set("theme", toml::Value::String(theme::get(&t).name.to_string()));
        }
    }
    let fake = arg_value(&args, "--monitors").map(|s| parse_monitors(&s));

    if let Some(dir) = arg_value(&args, "--snapshot") {
        let secs: u64 = arg_value(&args, "--seconds")
            .and_then(|s| s.parse().ok())
            .unwrap_or(3);
        for i in 0..secs.max(2) {
            app.tick();
            if i + 1 < secs.max(2) {
                std::thread::sleep(std::time::Duration::from_millis(1000));
            }
        }
        let mons = fake
            .or_else(system_monitors)
            .unwrap_or_else(|| parse_monitors("1920x1080"));
        for f in render_to_dir(&mut app, &mons, std::path::Path::new(&dir)) {
            println!("{}", f.display());
        }
        if args.iter().any(|a| a == "--settings") {
            // a picture of the settings window, at 150 %
            let s = 1.5;
            let mut cv = canvas::Canvas::new((ui::WIDTH as f32 * s) as i32, (ui::HEIGHT as f32 * s) as i32);
            ui::State::new().draw(&mut cv, &mut app.fonts, &app.cfg, false, None, false, s);
            let p = std::path::Path::new(&dir).join("settings.bmp");
            if let Err(e) = cv.save_bmp(&p) {
                log(&format!("writing {}: {e}", p.display()));
            }
            println!("{}", p.display());
            // and the Display tab, with the screens as they are and two
            // example modes made from them
            #[cfg(windows)]
            if let Some((now, known)) = platform::display::current() {
                let mut st = ui::State::new();
                st.tab = 1;
                let mut a = now.clone();
                a.name = "Desk: portrait left".into();
                let mut b = now.clone();
                b.name = "Games: second screen only".into();
                for o in &mut b.outputs {
                    o.enabled = !o.name.starts_with("Built-in");
                    o.primary = o.enabled;
                    o.rotation = 0;
                    o.hdr = o.enabled;
                }
                b.tint = Some(display::Tint { color: display::TINTS[0].1, strength: 0.4 });
                st.disp.preview(now, known, vec![b, a]);
                let mut cv = canvas::Canvas::new((ui::WIDTH as f32 * s) as i32, (ui::HEIGHT as f32 * s) as i32);
                st.draw(&mut cv, &mut app.fonts, &app.cfg, false, None, false, s);
                let p = std::path::Path::new(&dir).join("settings-display.bmp");
                let _ = cv.save_bmp(&p);
                println!("{}", p.display());
            }
        }
        return;
    }

    #[cfg(windows)]
    if args.iter().any(|a| a == "--displays") {
        // show the display layout as IdleFrame reads it
        match platform::display::current() {
            Some((p, _)) if args.iter().any(|a| a == "--tint-test") => {
                // developer check: an amber tint for a few seconds, then the mode's own
                let mut q = p.clone();
                q.tint = Some(display::Tint { color: display::TINTS[0].1, strength: 0.5 });
                println!("tint on: {}", platform::tint::set(q.tint));
                std::thread::sleep(std::time::Duration::from_secs(4));
                println!("tint off: {}", platform::tint::set(None));
            }
            Some((p, _)) if args.iter().any(|a| a == "--flip-test") => {
                // developer check: turn the side screen landscape and back
                let orig = p.clone();
                let mut q = p.clone();
                for o in q.outputs.iter_mut().filter(|o| o.enabled && !o.primary) {
                    o.rotation = if o.rotation == 0 { 90 } else { 0 };
                    o.y = 0;
                }
                display::normalize(&mut q);
                let t = std::time::Instant::now();
                println!("flip: {:?} in {} ms", platform::display::apply(&q), t.elapsed().as_millis());
                std::thread::sleep(std::time::Duration::from_secs(4));
                let now = platform::display::current().map(|c| c.0);
                println!("now matches: {}", now.as_ref().is_some_and(|n| display::same_layout(n, &q)));
                if let Some(n) = &now {
                    for o in &n.outputs {
                        println!("  {} on {} at {},{} {}x{} rot {} {} Hz", o.name, o.enabled, o.x, o.y, o.width, o.height, o.rotation, o.hz);
                    }
                }
                let t = std::time::Instant::now();
                println!("back: {:?} in {} ms", platform::display::apply(&orig), t.elapsed().as_millis());
                std::thread::sleep(std::time::Duration::from_secs(2));
                let now = platform::display::current().map(|c| c.0);
                println!("back matches: {}", now.as_ref().is_some_and(|n| display::same_layout(n, &orig)));
            }
            Some((p, _)) if args.iter().any(|a| a == "--reapply") => {
                // developer check: set the layout it's already in
                // developer check: would Windows take some other layouts?
                let mut q = p.clone();
                println!("same: {:?}", platform::display::check(&q));
                q.outputs[0].rotation = 0;
                q.outputs[0].x = 1920;
                q.outputs[0].y = 0;
                println!("arzopa landscape right: {:?}", platform::display::check(&q));
                q.outputs[1].enabled = false;
                q.outputs[0].hz = 120.0;
                println!("arzopa only 120 Hz: {:?}", platform::display::check(&q));
                let mut r = p.clone();
                r.outputs[0].enabled = false;
                println!("built-in only: {:?}", platform::display::check(&r));
                let _ = &p;
            }
            Some((p, known)) => {
                println!("{}", toml::to_string_pretty(&p).unwrap_or_default());
                for k in known {
                    println!("{}: hdr {} modes {:?}", k.name, k.hdr, &k.modes[..k.modes.len().min(12)]);
                }
            }
            None => println!("couldn't read the display layout"),
        }
        return;
    }

    // developer tool: how long each part of starting and running takes
    if args.iter().any(|a| a == "--bench") {
        bench(arg_value(&args, "--config"));
        return;
    }

    // developer tool: the chrome pieces' strokes, for the offline renders
    if let Some(dir) = arg_value(&args, "--dump-art") {
        let dir = std::path::Path::new(&dir);
        let _ = std::fs::create_dir_all(dir);
        let seed = 1920u32.wrapping_mul(31) ^ 1080u32.wrapping_mul(17);
        let [tl, tr] = sigil::thorns(3840.0, 2160.0, seed as u64);
        let pieces = if args.iter().any(|a| a == "--height-only") { vec![] } else { vec![("sigil", sigil::crest(seed as u64)), ("seraph", sigil::wings(seed as u64)), ("nova", sigil::nova(seed as u64)), ("thorn-left", tl), ("thorn-right", tr)] };
        for (name, m) in pieces {
            let p = dir.join(format!("{name}.json"));
            if let Err(e) = std::fs::write(&p, m.to_json()) {
                eprintln!("{}: {e}", p.display());
            }
            let t0 = std::time::Instant::now();
            let long: f32 = arg_value(&args, "--long").and_then(|v| v.parse().ok()).unwrap_or(2400.0);
            let (ply, (_, _, w, h)) = m.mesh_ply(long, 1.0);
            let _ = std::fs::write(dir.join(format!("{name}.ply")), &ply);
            println!("{} {}x{} mesh {} MB in {} ms", p.display(), w, h, ply.len() / 1_000_000, t0.elapsed().as_millis());
        }
        if let Some(kinds) = arg_value(&args, "--spread") {
            // full-screen chrome spreads, 3840 px square
            let n = 3840.0;
            for (kind, name) in [(0, "sigil"), (1, "seraph"), (2, "nova")] {
                if !kinds.split(',').any(|k| k == name) {
                    continue;
                }
                let t0 = std::time::Instant::now();
                let m = sigil::spread(kind, n, seed as u64);
                let ply = m.mesh_frame(n, n, 900.0, 1.0);
                let _ = std::fs::write(dir.join(format!("{name}-spread.ply")), &ply);
                println!("{name}-spread {} MB in {} ms", ply.len() / 1_000_000, t0.elapsed().as_millis());
            }
            return;
        }
        for (name, sheet) in [("liquid", true), ("mercury", false)] {
            let n = 4096;
            let (hm, amp) = liquid::heightmap(sheet, n, 1920u32.wrapping_mul(31) ^ 1080u32.wrapping_mul(17));
            let img: image::ImageBuffer<image::Luma<u16>, Vec<u16>> = image::ImageBuffer::from_raw(n as u32, n as u32, hm).unwrap();
            let p = dir.join(format!("{name}-height.png"));
            let _ = img.save(&p);
            println!("{} height {amp}", p.display());
        }
        return;
    }

    if let Some(dir) = arg_value(&args, "--export") {
        let every: u64 = arg_value(&args, "--every")
            .and_then(|s| s.parse().ok())
            .unwrap_or(30)
            .max(1);
        let exec = arg_value(&args, "--exec");
        let dir = std::path::PathBuf::from(dir);
        let mut last = std::time::Instant::now() - std::time::Duration::from_secs(every);
        loop {
            app.tick();
            if last.elapsed().as_secs() >= every {
                last = std::time::Instant::now();
                let mons = fake
                    .clone()
                    .or_else(system_monitors)
                    .unwrap_or_else(|| parse_monitors("1920x1080"));
                let files = render_to_dir(&mut app, &mons, &dir);
                if let Some(cmd) = &exec {
                    for (i, f) in files.iter().enumerate() {
                        let c = cmd
                            .replace("{file}", &f.display().to_string())
                            .replace("{index}", &(i + 1).to_string())
                            .replace("{output}", &mons[i].id);
                        #[cfg(windows)]
                        let _ = std::process::Command::new("cmd").args(["/C", &c]).status();
                        #[cfg(not(windows))]
                        let _ = std::process::Command::new("sh").args(["-c", &c]).status();
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }

    #[cfg(windows)]
    platform::windows::run(app, args.iter().any(|a| a == "--settings"));
    #[cfg(target_os = "linux")]
    if let Err(e) = platform::x11::run(app) {
        log(&format!("X11 backend failed: {e}. On Wayland without XWayland desktop windows, use --export (see README)."));
        std::process::exit(1);
    }
}

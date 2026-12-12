#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod art;
mod canvas;
mod config;
mod font;
mod layout;
mod platform;
mod render;
mod sensors;
mod theme;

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
    sensors: Sensors,
    pub hist: History,
    pub peaks: Peaks,
    pub snap: Snapshot,
    day: u32,
    rebuild: bool,
}

fn hm() -> (u32, u32) {
    let n = chrono::Local::now();
    (n.hour(), n.minute())
}

fn pick_theme(cfg: &Config) -> Theme {
    if !cfg.theme.is_empty() {
        return theme::get(&cfg.theme);
    }
    theme::get(&config::saved_theme().unwrap_or_else(|| "ridge".into()))
}

impl App {
    pub fn new(cfg_path: Option<String>) -> Result<App, String> {
        let cfg = config::load(cfg_path.as_deref());
        let fonts = Fonts::load(&cfg.fonts.display, &cfg.fonts.mono)?;
        Ok(App {
            theme: pick_theme(&cfg),
            sensors: Sensors::new(&cfg.sensors),
            fonts,
            cfg,
            cfg_path,
            hist: History::new(),
            peaks: Peaks::new(hm()),
            snap: Snapshot::default(),
            day: chrono::Local::now().ordinal(),
            rebuild: false,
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
        self.sensors = Sensors::new(&cfg.sensors);
        self.cfg = cfg;
        log("config reloaded");
    }

    /// Switch theme and remember the choice.
    pub fn set_theme(&mut self, name: &str) {
        self.theme = theme::get(name);
        config::save_theme(self.theme.name);
        log(&format!("theme: {}", self.theme.name));
    }

    /// True once after midnight (the moon card and date art change daily).
    pub fn take_rebuild(&mut self) -> bool {
        std::mem::replace(&mut self.rebuild, false)
    }

    /// Sample all sensors once and update history and peaks.
    pub fn tick(&mut self) {
        self.snap = self.sensors.sample();
        self.hist.push(&self.snap);
        self.peaks.update(&self.snap, hm());
        let d = chrono::Local::now().ordinal();
        if d != self.day {
            self.day = d;
            self.rebuild = true;
        }
    }

    fn card_source(&self) -> CardSource {
        let dir = if self.cfg.cards_dir.is_empty() { config::config_dir().join("cards") } else { std::path::PathBuf::from(&self.cfg.cards_dir) };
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
    pub fn build_screens(&mut self, mons: &[Monitor]) -> Vec<Screen> {
        self.fonts.clear_cache();
        let assign = layout::assign(mons, &self.cfg.layout, self.cfg.card);
        let card = self.card_source();
        let now = chrono::Local::now();
        mons.iter()
            .enumerate()
            .map(|(i, m)| {
                let anchor = if m.h > m.w { self.theme.anchor_portrait } else { self.theme.anchor };
                let l = layout::layout(m, &assign[i], &self.cfg.layout, anchor, i, mons.len());
                let mut s = Screen::new(l);
                s.draw_static(&mut self.fonts, &self.theme, &card, now);
                s
            })
            .collect()
    }

    pub fn render(&mut self, screen: &mut Screen) -> Vec<Rect> {
        let fr = Frame { snap: &self.snap, hist: &self.hist, peaks: &self.peaks, now: chrono::Local::now(), cfg: &self.cfg };
        screen.draw_dynamic(&mut self.fonts, &self.theme, &fr)
    }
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
  --theme <name>          ridge, lunar, starfield or mono (remembered)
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
            app.theme = theme::get(&t); // previews don't change the saved choice
        } else {
            app.set_theme(&t);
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
    platform::windows::run(app);
    #[cfg(target_os = "linux")]
    if let Err(e) = platform::x11::run(app) {
        log(&format!("X11 backend failed: {e}. On Wayland without XWayland desktop windows, use --export (see README)."));
        std::process::exit(1);
    }
}

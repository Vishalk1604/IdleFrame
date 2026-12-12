#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod canvas;
mod config;
mod font;
mod layout;
mod platform;
mod render;
mod sensors;

use canvas::Rect;
use chrono::Timelike;
use config::Config;
use font::Fonts;
use layout::Monitor;
use render::{Colors, Frame, Screen};
use sensors::{History, Peaks, Sensors, Snapshot};

pub fn log(msg: &str) {
    let line = format!(
        "[{}] {msg}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
    );
    eprint!("{line}");
    if let Some(dir) = config::default_path().parent() {
        let p = dir.join("idleframe.log");
        // keep the log tiny
        if std::fs::metadata(&p)
            .map(|m| m.len() > 256 * 1024)
            .unwrap_or(false)
        {
            let _ = std::fs::remove_file(&p);
        }
        if std::fs::create_dir_all(dir).is_ok() {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
            {
                let _ = f.write_all(line.as_bytes());
            }
        }
    }
}

pub struct App {
    pub cfg: Config,
    cfg_path: Option<String>,
    pub fonts: Fonts,
    pub colors: Colors,
    sensors: Sensors,
    pub hist: History,
    pub peaks: Peaks,
    pub snap: Snapshot,
}

fn hm() -> (u32, u32) {
    let n = chrono::Local::now();
    (n.hour(), n.minute())
}

impl App {
    pub fn new(cfg_path: Option<String>) -> Result<App, String> {
        let cfg = config::load(cfg_path.as_deref());
        let fonts = Fonts::load(&cfg.fonts.display, &cfg.fonts.mono)?;
        Ok(App {
            colors: Colors::from(&cfg.theme),
            sensors: Sensors::new(&cfg.sensors),
            fonts,
            cfg,
            cfg_path,
            hist: History::new(),
            peaks: Peaks::new(hm()),
            snap: Snapshot::default(),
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
        self.colors = Colors::from(&cfg.theme);
        self.sensors = Sensors::new(&cfg.sensors);
        self.cfg = cfg;
        log("config reloaded");
    }

    /// Sample all sensors once and update history and peaks.
    pub fn tick(&mut self) {
        self.snap = self.sensors.sample();
        self.hist.push(&self.snap);
        self.peaks.update(&self.snap, hm());
    }

    /// Lay out panels for the given monitors and draw their static layer.
    pub fn build_screens(&mut self, mons: &[Monitor]) -> Vec<Screen> {
        self.fonts.clear_cache();
        let assign = layout::assign(mons, &self.cfg.layout);
        mons.iter()
            .enumerate()
            .map(|(i, m)| {
                let l = layout::layout(m, &assign[i], &self.cfg.layout, i, mons.len());
                let mut s = Screen::new(l);
                s.draw_static(&mut self.fonts, &self.colors);
                s
            })
            .collect()
    }

    pub fn render(&mut self, screen: &mut Screen) -> Vec<Rect> {
        let fr = Frame {
            snap: &self.snap,
            hist: &self.hist,
            peaks: &self.peaks,
            now: chrono::Local::now(),
            cfg: &self.cfg,
        };
        screen.draw_dynamic(&mut self.fonts, &self.colors, &fr)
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

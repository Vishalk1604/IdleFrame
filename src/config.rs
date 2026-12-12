use serde::Deserialize;
use std::path::PathBuf;
use toml::{Table, Value};

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// Theme: ridge, lunar, starfield, mono. Empty = last one picked from
    /// the tray menu (or ridge).
    pub theme: String,
    /// How often stats are sampled and redrawn, in milliseconds.
    pub interval_ms: u64,
    pub clock_24h: bool,
    pub show_seconds: bool,
    /// Stop drawing on a monitor while a fullscreen or maximised window covers it.
    pub pause_when_covered: bool,
    /// Show the art card (moon / planet, or your own images).
    pub card: bool,
    /// Folder with your own .png/.jpg images for the card. Empty = the
    /// "cards" folder next to the config file.
    pub cards_dir: String,
    /// Show card images in grayscale so they sit in the black theme.
    pub card_grayscale: bool,
    /// Highlight colour: mono, ice, mint, amber or rose.
    pub accent: String,
    /// Smooth value animation, hover highlight and theme cross-fade.
    pub motion: bool,
    /// Skip the animation while running on battery.
    pub battery_saver: bool,
    /// Show temperatures in Fahrenheit.
    pub fahrenheit: bool,
    /// Where the widgets sit: auto (per theme), left or right.
    pub position: String,
    pub layout: LayoutCfg,
    pub fonts: FontCfg,
    pub sensors: SensorCfg,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct LayoutCfg {
    /// Spread widgets across monitors instead of showing everything on each one.
    pub spread: bool,
    /// Optional manual assignment: one list of widget names per monitor,
    /// primary first. Names: clock, cpu, gpu, system, activity, peaks, card.
    pub monitors: Vec<Vec<String>>,
    /// Fraction of the shorter screen side used as outer margin.
    pub margin: f32,
    /// Size of the widgets (1.0 = default).
    pub scale: f32,
}

#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FontCfg {
    pub display: String,
    pub mono: String,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct SensorCfg {
    pub nvidia: bool,
    /// Windows: prefer HWiNFO's shared memory for CPU temperature/power.
    pub hwinfo: bool,
    /// Windows: LibreHardwareMonitor's web server ("" to disable).
    pub lhm_address: String,
    /// Don't wake a sleeping laptop dGPU just to read its stats.
    pub respect_gpu_sleep: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: String::new(),
            interval_ms: 1000,
            clock_24h: true,
            show_seconds: true,
            pause_when_covered: true,
            card: true,
            cards_dir: String::new(),
            card_grayscale: true,
            accent: "mono".into(),
            motion: true,
            battery_saver: true,
            fahrenheit: false,
            position: "auto".into(),
            layout: LayoutCfg::default(),
            fonts: FontCfg::default(),
            sensors: SensorCfg::default(),
        }
    }
}

impl Default for LayoutCfg {
    fn default() -> Self {
        LayoutCfg { spread: true, monitors: vec![], margin: 0.05, scale: 1.0 }
    }
}

impl Default for SensorCfg {
    fn default() -> Self {
        SensorCfg { nvidia: true, hwinfo: true, lhm_address: "127.0.0.1:8085".into(), respect_gpu_sleep: true }
    }
}

pub fn config_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
        PathBuf::from(base).join("IdleFrame")
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{}/.config", std::env::var("HOME").unwrap_or_else(|_| ".".into())));
        PathBuf::from(base).join("idleframe")
    }
}

pub fn default_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Choices made in the settings window or tray are stored here and override
/// config.toml, so a hand-written config (and its comments) is never rewritten.
pub fn settings_path() -> PathBuf {
    config_dir().join("settings.toml")
}

fn read_table(p: &std::path::Path) -> Table {
    let Ok(s) = std::fs::read_to_string(p) else { return Table::new() };
    s.parse::<Table>().unwrap_or_else(|e| {
        crate::log(&format!("config error in {}: {e}; ignoring it", p.display()));
        Table::new()
    })
}

fn merge(base: &mut Table, over: Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(Value::Table(b)), Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

pub fn load(path: Option<&str>) -> Config {
    let p = path.map(PathBuf::from).unwrap_or_else(default_path);
    let mut t = read_table(&p);
    // 0.1 remembered the tray's theme pick in a file of its own
    if let Ok(old) = std::fs::read_to_string(config_dir().join("theme")) {
        if t.get("theme").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
            t.insert("theme".into(), Value::String(old.trim().to_string()));
        }
    }
    merge(&mut t, read_table(&settings_path()));
    Value::Table(t).try_into::<Config>().unwrap_or_else(|e| {
        crate::log(&format!("config error: {e}; using defaults"));
        Config::default()
    })
}

/// Remember one setting. `key` may be dotted ("layout.scale").
pub fn save_setting(key: &str, value: Value) {
    let p = settings_path();
    let mut t = read_table(&p);
    match key.split_once('.') {
        Some((a, b)) => {
            let e = t.entry(a.to_string()).or_insert_with(|| Value::Table(Table::new()));
            if let Value::Table(sub) = e {
                sub.insert(b.to_string(), value);
            }
        }
        None => {
            t.insert(key.to_string(), value);
        }
    }
    let _ = std::fs::create_dir_all(config_dir());
    if let Err(e) = std::fs::write(&p, t.to_string()) {
        crate::log(&format!("couldn't save settings: {e}"));
    }
}

pub fn cards_dir(cfg: &Config) -> PathBuf {
    if cfg.cards_dir.is_empty() {
        config_dir().join("cards")
    } else {
        PathBuf::from(&cfg.cards_dir)
    }
}

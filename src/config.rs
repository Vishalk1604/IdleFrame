use serde::Deserialize;
use std::path::PathBuf;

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

pub fn load(path: Option<&str>) -> Config {
    let p = path.map(PathBuf::from).unwrap_or_else(default_path);
    match std::fs::read_to_string(&p) {
        Ok(s) => match toml::from_str::<Config>(&s) {
            Ok(c) => c,
            Err(e) => {
                crate::log(&format!("config error in {}: {e}; using defaults", p.display()));
                Config::default()
            }
        },
        Err(_) => Config::default(),
    }
}

/// The theme picked from the tray menu is remembered here.
pub fn saved_theme() -> Option<String> {
    std::fs::read_to_string(config_dir().join("theme")).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub fn save_theme(name: &str) {
    let d = config_dir();
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(d.join("theme"), name);
}

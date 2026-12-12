use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// How often stats are sampled and the wallpaper redrawn, in milliseconds.
    pub interval_ms: u64,
    pub clock_24h: bool,
    pub show_seconds: bool,
    /// Stop drawing on a monitor while a fullscreen or maximised window covers it.
    pub pause_when_covered: bool,
    pub layout: LayoutCfg,
    pub fonts: FontCfg,
    pub sensors: SensorCfg,
    pub theme: Theme,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct LayoutCfg {
    /// Spread panels across monitors instead of showing everything on each one.
    pub spread: bool,
    /// Optional manual assignment: one list of panel names per monitor, primary
    /// first. Panel names: clock, cpu, gpu, memory, power, peaks, network.
    pub monitors: Vec<Vec<String>>,
    /// Fraction of the shorter screen side used as outer margin.
    pub margin: f32,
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
    /// Windows: read CPU temperature/power from HWiNFO's shared memory.
    pub hwinfo: bool,
    /// Windows: read CPU temperature/power from LibreHardwareMonitor's web server.
    pub lhm_address: String,
    /// Don't wake a sleeping laptop dGPU just to read its stats.
    pub respect_gpu_sleep: bool,
}

#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Theme {
    pub background: String,
    pub grid: String,
    pub lines: String,
    pub panel: String,
    pub border: String,
    pub tick: String,
    pub label: String,
    pub text: String,
    pub dim: String,
    pub accent: String,
    pub warm: String,
    pub hot: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            interval_ms: 1000,
            clock_24h: true,
            show_seconds: true,
            pause_when_covered: true,
            layout: LayoutCfg::default(),
            fonts: FontCfg::default(),
            sensors: SensorCfg::default(),
            theme: Theme::default(),
        }
    }
}

impl Default for LayoutCfg {
    fn default() -> Self {
        LayoutCfg {
            spread: true,
            monitors: vec![],
            margin: 0.045,
        }
    }
}

impl Default for SensorCfg {
    fn default() -> Self {
        SensorCfg {
            nvidia: true,
            hwinfo: true,
            lhm_address: "127.0.0.1:8085".into(),
            respect_gpu_sleep: true,
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            background: "#070707".into(),
            grid: "#161616".into(),
            lines: "#141414".into(),
            panel: "#0b0b0b".into(),
            border: "#232323".into(),
            tick: "#6a6a6a".into(),
            label: "#5c5c5c".into(),
            text: "#e6e6e6".into(),
            dim: "#8a8a8a".into(),
            accent: "#cfcfcf".into(),
            warm: "#d6a24a".into(),
            hot: "#d9604c".into(),
        }
    }
}

pub fn parse_color(s: &str, fallback: u32) -> u32 {
    let t = s.trim().trim_start_matches('#');
    if t.len() == 6 {
        if let Ok(v) = u32::from_str_radix(t, 16) {
            return v;
        }
    }
    fallback
}

pub fn default_path() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
        PathBuf::from(base).join("IdleFrame").join("config.toml")
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                format!(
                    "{}/.config",
                    std::env::var("HOME").unwrap_or_else(|_| ".".into())
                )
            });
        PathBuf::from(base).join("idleframe").join("config.toml")
    }
}

pub fn load(path: Option<&str>) -> Config {
    let p = path.map(PathBuf::from).unwrap_or_else(default_path);
    match std::fs::read_to_string(&p) {
        Ok(s) => match toml::from_str::<Config>(&s) {
            Ok(c) => c,
            Err(e) => {
                crate::log(&format!(
                    "config error in {}: {e}; using defaults",
                    p.display()
                ));
                Config::default()
            }
        },
        Err(_) => Config::default(),
    }
}

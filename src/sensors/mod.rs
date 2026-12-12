//! Hardware readings. Every source is optional: a value we can't read is
//! `None` and is drawn as a dash instead of breaking the wallpaper.

#[cfg(target_os = "linux")]
pub mod linux;
pub mod nvml;
#[cfg(windows)]
pub mod win;

use crate::config::SensorCfg;

#[derive(Clone, Default, Debug)]
pub struct GpuStats {
    pub name: String,
    /// False when the GPU is asleep (laptop dGPU in D3) and was left alone.
    pub awake: bool,
    pub usage: Option<f32>,
    pub temp: Option<f32>,
    pub power: Option<f32>,
    pub power_limit: Option<f32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
    pub clock_core: Option<u32>,
    pub clock_mem: Option<u32>,
    pub fan: Option<u32>,
    pub pstate: Option<i32>,
}

#[derive(Clone, Default, Debug)]
pub struct Snapshot {
    pub cpu_name: String,
    pub host: String,
    pub cpu_usage: Option<f32>,
    pub cpu_cores: Vec<f32>,
    pub cpu_freq_mhz: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub cpu_power: Option<f32>,
    pub mem_used: u64,
    pub mem_total: u64,
    /// Commit charge on Windows, swap on Linux.
    pub swap_used: u64,
    pub swap_total: u64,
    pub swap_label: &'static str,
    pub gpu: Option<GpuStats>,
    /// Integrated GPU name and load, when the OS reports it cheaply.
    pub igpu: Option<(String, f32)>,
    pub net_rx: Option<f64>,
    pub net_tx: Option<f64>,
    pub disk_read: Option<f64>,
    pub disk_write: Option<f64>,
    pub uptime_secs: u64,
    /// Where CPU temperature/power came from ("HWiNFO", "LHM", "hwmon", "").
    pub cpu_sensor_source: String,
}

impl Snapshot {
    pub fn total_power(&self) -> Option<f32> {
        let c = self.cpu_power;
        let g = self.gpu.as_ref().and_then(|g| g.power);
        match (c, g) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
        }
    }
}

/// Fixed-size ring of recent samples, for the graphs.
#[derive(Clone)]
pub struct Series {
    buf: Vec<f32>,
    head: usize,
    len: usize,
}

impl Series {
    pub fn new(cap: usize) -> Self {
        Series {
            buf: vec![0.0; cap],
            head: 0,
            len: 0,
        }
    }
    pub fn push(&mut self, v: f32) {
        self.buf[self.head] = v;
        self.head = (self.head + 1) % self.buf.len();
        self.len = (self.len + 1).min(self.buf.len());
    }
    pub fn cap(&self) -> usize {
        self.buf.len()
    }
    pub fn len(&self) -> usize {
        self.len
    }
    /// Samples oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = f32> + '_ {
        let cap = self.buf.len();
        let start = (self.head + cap - self.len) % cap;
        (0..self.len).map(move |i| self.buf[(start + i) % cap])
    }
    pub fn max(&self) -> f32 {
        self.iter().fold(0.0, f32::max)
    }
}

pub const HISTORY: usize = 180;

pub struct History {
    pub cpu: Series,
    pub gpu: Series,
    pub power: Series,
    pub cpu_power: Series,
    pub gpu_power: Series,
    pub mem: Series,
    pub rx: Series,
    pub tx: Series,
}

impl History {
    pub fn new() -> Self {
        History {
            cpu: Series::new(HISTORY),
            gpu: Series::new(HISTORY),
            power: Series::new(HISTORY),
            cpu_power: Series::new(HISTORY),
            gpu_power: Series::new(HISTORY),
            mem: Series::new(HISTORY),
            rx: Series::new(HISTORY),
            tx: Series::new(HISTORY),
        }
    }
    pub fn push(&mut self, s: &Snapshot) {
        self.cpu.push(s.cpu_usage.unwrap_or(0.0));
        let g = s.gpu.as_ref();
        self.gpu.push(g.and_then(|g| g.usage).unwrap_or(0.0));
        self.power.push(s.total_power().unwrap_or(0.0));
        self.cpu_power.push(s.cpu_power.unwrap_or(0.0));
        self.gpu_power.push(g.and_then(|g| g.power).unwrap_or(0.0));
        self.mem.push(if s.mem_total > 0 {
            s.mem_used as f32 / s.mem_total as f32 * 100.0
        } else {
            0.0
        });
        self.rx.push(s.net_rx.unwrap_or(0.0) as f32);
        self.tx.push(s.net_tx.unwrap_or(0.0) as f32);
    }
}

#[derive(Clone, Copy, Default)]
pub struct Peak {
    pub value: f32,
    pub at: Option<(u32, u32)>, // hour, minute
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PeakKind {
    CpuLoad,
    CpuTemp,
    CpuPower,
    GpuLoad,
    GpuTemp,
    GpuPower,
    TotalPower,
    MemUsed,
    NetDown,
}

pub const PEAK_KINDS: [PeakKind; 9] = [
    PeakKind::CpuLoad,
    PeakKind::CpuTemp,
    PeakKind::CpuPower,
    PeakKind::GpuLoad,
    PeakKind::GpuTemp,
    PeakKind::GpuPower,
    PeakKind::TotalPower,
    PeakKind::MemUsed,
    PeakKind::NetDown,
];

pub struct Peaks {
    pub since: (u32, u32),
    pub vals: [Peak; 9],
}

impl Peaks {
    pub fn new(now: (u32, u32)) -> Self {
        Peaks {
            since: now,
            vals: [Peak::default(); 9],
        }
    }

    pub fn current(s: &Snapshot, k: PeakKind) -> Option<f32> {
        let g = s.gpu.as_ref();
        match k {
            PeakKind::CpuLoad => s.cpu_usage,
            PeakKind::CpuTemp => s.cpu_temp,
            PeakKind::CpuPower => s.cpu_power,
            PeakKind::GpuLoad => g.and_then(|g| g.usage),
            PeakKind::GpuTemp => g.and_then(|g| g.temp),
            PeakKind::GpuPower => g.and_then(|g| g.power),
            PeakKind::TotalPower => s.total_power(),
            PeakKind::MemUsed => {
                if s.mem_total > 0 {
                    Some(s.mem_used as f32 / s.mem_total as f32 * 100.0)
                } else {
                    None
                }
            }
            PeakKind::NetDown => s.net_rx.map(|v| v as f32),
        }
    }

    pub fn update(&mut self, s: &Snapshot, now: (u32, u32)) {
        for (i, k) in PEAK_KINDS.iter().enumerate() {
            if let Some(v) = Self::current(s, *k) {
                if v > self.vals[i].value || self.vals[i].at.is_none() {
                    self.vals[i] = Peak {
                        value: v,
                        at: Some(now),
                    };
                }
            }
        }
    }

    pub fn get(&self, k: PeakKind) -> Peak {
        let i = PEAK_KINDS.iter().position(|x| *x == k).unwrap();
        self.vals[i]
    }
}

/// The platform sampler. One instance lives for the whole run.
pub struct Sensors {
    #[cfg(windows)]
    inner: win::WinSensors,
    #[cfg(target_os = "linux")]
    inner: linux::LinuxSensors,
}

impl Sensors {
    pub fn new(cfg: &SensorCfg) -> Self {
        Sensors {
            #[cfg(windows)]
            inner: win::WinSensors::new(cfg),
            #[cfg(target_os = "linux")]
            inner: linux::LinuxSensors::new(cfg),
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        self.inner.sample()
    }
}

pub fn fmt_rate(bps: f64) -> (String, &'static str) {
    let kb = bps / 1024.0;
    if kb < 1000.0 {
        (format!("{:.0}", kb), "KB/S")
    } else if kb < 1000.0 * 1024.0 {
        let m = kb / 1024.0;
        (
            if m < 10.0 {
                format!("{:.1}", m)
            } else {
                format!("{:.0}", m)
            },
            "MB/S",
        )
    } else {
        (format!("{:.2}", kb / 1024.0 / 1024.0), "GB/S")
    }
}

pub fn fmt_gb(bytes: u64) -> String {
    let g = bytes as f64 / 1024.0 / 1024.0 / 1024.0;
    if g < 10.0 {
        format!("{:.1}", g)
    } else {
        format!("{:.0}", g)
    }
}

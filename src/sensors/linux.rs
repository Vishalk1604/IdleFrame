//! Linux sampling from /proc and /sys, plus NVML for NVIDIA GPUs.
//!
//! * CPU temperature: hwmon (k10temp / zenpower for AMD, coretemp for Intel).
//! * CPU package power: RAPL energy counters in /sys/class/powercap. Recent
//!   kernels make these readable by root only; see the README for a udev rule.
//! * A runtime-suspended NVIDIA dGPU is detected through sysfs and left asleep.

use super::{nvml::Nvml, GpuStats, Snapshot};
use crate::config::SensorCfg;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn read(p: &str) -> Option<String> {
    fs::read_to_string(p).ok()
}

fn read_num(p: &std::path::Path) -> Option<f64> {
    fs::read_to_string(p).ok()?.trim().parse().ok()
}

#[derive(Default, Clone)]
struct CpuTimes {
    busy: u64,
    total: u64,
}

fn cpu_times() -> Vec<CpuTimes> {
    let Some(s) = read("/proc/stat") else {
        return vec![];
    };
    s.lines()
        .take_while(|l| l.starts_with("cpu"))
        .map(|l| {
            let v: Vec<u64> = l
                .split_whitespace()
                .skip(1)
                .filter_map(|x| x.parse().ok())
                .collect();
            let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
            // user nice system idle iowait irq softirq steal (guest is already in user)
            let total: u64 = v.iter().take(8).sum();
            CpuTimes {
                busy: total - idle,
                total,
            }
        })
        .collect()
}

fn net_bytes() -> (u64, u64) {
    let Some(s) = read("/proc/net/dev") else {
        return (0, 0);
    };
    let mut rx = 0;
    let mut tx = 0;
    for l in s.lines().skip(2) {
        let Some((name, rest)) = l.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if name == "lo"
            || name.starts_with("veth")
            || name.starts_with("docker")
            || name.starts_with("br-")
            || name.starts_with("virbr")
        {
            continue;
        }
        let v: Vec<u64> = rest
            .split_whitespace()
            .filter_map(|x| x.parse().ok())
            .collect();
        rx += v.first().copied().unwrap_or(0);
        tx += v.get(8).copied().unwrap_or(0);
    }
    (rx, tx)
}

fn disk_devices() -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(d) = fs::read_dir("/sys/block") {
        for e in d.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("loop")
                || n.starts_with("ram")
                || n.starts_with("zram")
                || n.starts_with("dm-")
                || n.starts_with("md")
            {
                continue;
            }
            if e.path().join("device").exists() {
                v.push(n);
            }
        }
    }
    v
}

fn disk_bytes(devs: &[String]) -> (u64, u64) {
    let Some(s) = read("/proc/diskstats") else {
        return (0, 0);
    };
    let mut r = 0;
    let mut w = 0;
    for l in s.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 10 || !devs.iter().any(|d| d == f[2]) {
            continue;
        }
        r += f[5].parse::<u64>().unwrap_or(0) * 512;
        w += f[9].parse::<u64>().unwrap_or(0) * 512;
    }
    (r, w)
}

fn find_cpu_temp() -> Option<PathBuf> {
    let mut best: Option<(u32, PathBuf)> = None;
    for e in fs::read_dir("/sys/class/hwmon").ok()?.flatten() {
        let dir = e.path();
        let name = fs::read_to_string(dir.join("name"))
            .unwrap_or_default()
            .trim()
            .to_string();
        let rank = match name.as_str() {
            "zenpower" => 0,
            "k10temp" => 1,
            "coretemp" => 2,
            "cpu_thermal" | "soc_thermal" => 3,
            "acpitz" => 9,
            _ => continue,
        };
        // Prefer the labelled package/die sensor, else temp1.
        let mut chosen = dir.join("temp1_input");
        for i in 1..16 {
            let label = fs::read_to_string(dir.join(format!("temp{i}_label"))).unwrap_or_default();
            let l = label.trim();
            if l == "Tctl" || l == "Tdie" || l.starts_with("Package id") {
                chosen = dir.join(format!("temp{i}_input"));
                if l != "Tctl" {
                    break;
                }
            }
        }
        if chosen.exists() && best.as_ref().map_or(true, |b| rank < b.0) {
            best = Some((rank, chosen));
        }
    }
    best.map(|b| b.1)
}

fn find_rapl() -> Option<PathBuf> {
    for e in fs::read_dir("/sys/class/powercap").ok()?.flatten() {
        let p = e.path();
        let name = fs::read_to_string(p.join("name")).unwrap_or_default();
        if name.trim().starts_with("package") {
            let f = p.join("energy_uj");
            if fs::read_to_string(&f).is_ok() {
                return Some(f);
            }
        }
    }
    None
}

/// sysfs dir of the first NVIDIA display controller, for its power state.
fn nvidia_pci() -> Option<PathBuf> {
    for e in fs::read_dir("/sys/bus/pci/devices").ok()?.flatten() {
        let p = e.path();
        let vendor = fs::read_to_string(p.join("vendor")).unwrap_or_default();
        let class = fs::read_to_string(p.join("class")).unwrap_or_default();
        if vendor.trim() == "0x10de" && class.trim().starts_with("0x03") {
            return Some(p);
        }
    }
    None
}

pub struct LinuxSensors {
    cfg: SensorCfg,
    cpu_name: String,
    host: String,
    prev_cpu: Vec<CpuTimes>,
    prev_net: (u64, u64),
    prev_disk: (u64, u64),
    prev_energy: Option<(u64, Instant)>,
    prev_t: Instant,
    disks: Vec<String>,
    temp_path: Option<PathBuf>,
    rapl_path: Option<PathBuf>,
    nv_pci: Option<PathBuf>,
    nvml: Option<Nvml>,
    nvml_failed_at: Option<Instant>,
    gpu_name: String,
}

impl LinuxSensors {
    pub fn new(cfg: &SensorCfg) -> Self {
        let cpu_name = read("/proc/cpuinfo")
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split_once(':'))
                    .map(|x| x.1.trim().to_string())
            })
            .unwrap_or_else(|| "CPU".into());
        let disks = disk_devices();
        LinuxSensors {
            cfg: cfg.clone(),
            cpu_name,
            host: read("/proc/sys/kernel/hostname")
                .unwrap_or_default()
                .trim()
                .to_string(),
            prev_cpu: cpu_times(),
            prev_net: net_bytes(),
            prev_disk: disk_bytes(&disks),
            prev_energy: None,
            prev_t: Instant::now(),
            disks,
            temp_path: find_cpu_temp(),
            rapl_path: find_rapl(),
            nv_pci: nvidia_pci(),
            nvml: None,
            nvml_failed_at: None,
            gpu_name: String::new(),
        }
    }

    fn gpu(&mut self) -> Option<GpuStats> {
        if !self.cfg.nvidia {
            return None;
        }
        if self.cfg.respect_gpu_sleep {
            if let Some(p) = &self.nv_pci {
                let st = fs::read_to_string(p.join("power/runtime_status")).unwrap_or_default();
                if st.trim() == "suspended" {
                    self.nvml = None;
                    if self.gpu_name.is_empty() {
                        self.gpu_name = "NVIDIA GPU".into();
                    }
                    return Some(GpuStats {
                        name: self.gpu_name.clone(),
                        awake: false,
                        usage: Some(0.0),
                        power: Some(0.0),
                        ..Default::default()
                    });
                }
            }
        }
        if self.nvml.is_none() {
            if self
                .nvml_failed_at
                .map_or(false, |t| t.elapsed() < Duration::from_secs(60))
            {
                return None;
            }
            self.nvml = Nvml::open();
            match &self.nvml {
                Some(n) => self.gpu_name = n.name().to_string(),
                None => {
                    self.nvml_failed_at = Some(Instant::now());
                    return None;
                }
            }
        }
        self.nvml.as_ref().map(|n| n.sample())
    }

    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let dt = now.duration_since(self.prev_t).as_secs_f64().max(0.001);
        self.prev_t = now;
        let mut s = Snapshot {
            cpu_name: self.cpu_name.clone(),
            host: self.host.clone(),
            swap_label: "SWAP",
            ..Default::default()
        };

        let cur = cpu_times();
        let pct = |a: &CpuTimes, b: &CpuTimes| -> f32 {
            let dt = b.total.saturating_sub(a.total);
            if dt == 0 {
                0.0
            } else {
                (b.busy.saturating_sub(a.busy) as f32 / dt as f32 * 100.0).clamp(0.0, 100.0)
            }
        };
        if cur.len() == self.prev_cpu.len() && !cur.is_empty() {
            s.cpu_usage = Some(pct(&self.prev_cpu[0], &cur[0]));
            s.cpu_cores = self.prev_cpu[1..]
                .iter()
                .zip(&cur[1..])
                .map(|(a, b)| pct(a, b))
                .collect();
        }
        self.prev_cpu = cur;

        // Average current frequency over all cores.
        let mut fsum = 0.0;
        let mut fn_ = 0;
        for i in 0..s.cpu_cores.len().max(1) {
            if let Some(v) = read_num(std::path::Path::new(&format!(
                "/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_cur_freq"
            ))) {
                fsum += v;
                fn_ += 1;
            }
        }
        if fn_ > 0 {
            s.cpu_freq_mhz = Some((fsum / fn_ as f64 / 1000.0) as f32);
        }

        if let Some(p) = &self.temp_path {
            s.cpu_temp = read_num(p).map(|v| (v / 1000.0) as f32);
            s.cpu_sensor_source = "hwmon".into();
        }
        if let Some(p) = &self.rapl_path {
            if let Some(e) = read_num(p) {
                let e = e as u64;
                if let Some((pe, pt)) = self.prev_energy {
                    let secs = now.duration_since(pt).as_secs_f64();
                    if e >= pe && secs > 0.0 {
                        s.cpu_power = Some(((e - pe) as f64 / 1e6 / secs) as f32);
                    }
                }
                self.prev_energy = Some((e, now));
            }
        }

        if let Some(m) = read("/proc/meminfo") {
            let get = |k: &str| -> u64 {
                m.lines()
                    .find(|l| l.starts_with(k))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0)
                    * 1024
            };
            s.mem_total = get("MemTotal:");
            s.mem_used = s.mem_total.saturating_sub(get("MemAvailable:"));
            s.swap_total = get("SwapTotal:");
            s.swap_used = s.swap_total.saturating_sub(get("SwapFree:"));
        }

        let (rx, tx) = net_bytes();
        s.net_rx = Some(rx.saturating_sub(self.prev_net.0) as f64 / dt);
        s.net_tx = Some(tx.saturating_sub(self.prev_net.1) as f64 / dt);
        self.prev_net = (rx, tx);
        let (dr, dw) = disk_bytes(&self.disks);
        s.disk_read = Some(dr.saturating_sub(self.prev_disk.0) as f64 / dt);
        s.disk_write = Some(dw.saturating_sub(self.prev_disk.1) as f64 / dt);
        self.prev_disk = (dr, dw);

        s.uptime_secs = read("/proc/uptime")
            .and_then(|u| {
                u.split_whitespace()
                    .next()
                    .and_then(|x| x.parse::<f64>().ok())
            })
            .unwrap_or(0.0) as u64;
        s.gpu = self.gpu();
        s
    }
}

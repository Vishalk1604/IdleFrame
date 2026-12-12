//! Windows sampling.
//!
//! * CPU load / clock, network, disk: Performance Data Helper (the same
//!   counters Task Manager shows), one query collected per tick.
//! * Memory: GlobalMemoryStatusEx.
//! * NVIDIA GPU: NVML. On laptops the dGPU is left alone while it sleeps:
//!   whether it is in use is read from the "GPU Adapter Memory" counter, which
//!   comes from the Windows graphics kernel and does not wake the GPU.
//! * CPU temperature and package power: Windows has no API for these on AMD,
//!   so they are read from HWiNFO's shared memory or LibreHardwareMonitor's
//!   local web server when either is running. Nothing is installed by us.

use super::{nvml::Nvml, GpuStats, Snapshot};
use crate::config::SensorCfg;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::SystemInformation::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

// ---------------------------------------------------------------- PDH

struct Pdh {
    query: isize,
    cpu_total: Option<isize>,
    cpu_cores: Option<isize>,
    cpu_perf: Option<isize>,
    net_rx: Option<isize>,
    net_tx: Option<isize>,
    disk_r: Option<isize>,
    disk_w: Option<isize>,
    gpu_mem: Option<isize>,
    pkg_power: Option<isize>,
    thermal: Option<isize>,
    buf: Vec<u8>,
}

impl Pdh {
    fn new() -> Option<Pdh> {
        unsafe {
            let mut q: isize = std::mem::zeroed();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut q) != 0 {
                return None;
            }
            let add = |path: &str| -> Option<isize> {
                let mut c: isize = std::mem::zeroed();
                let w = wide(path);
                if PdhAddEnglishCounterW(q, w.as_ptr(), 0, &mut c) == 0 {
                    Some(c)
                } else {
                    None
                }
            };
            let p = Pdh {
                cpu_total: add("\\Processor Information(_Total)\\% Processor Utility")
                    .or_else(|| add("\\Processor(_Total)\\% Processor Time")),
                cpu_cores: add("\\Processor Information(*)\\% Processor Utility")
                    .or_else(|| add("\\Processor(*)\\% Processor Time")),
                cpu_perf: add("\\Processor Information(_Total)\\% Processor Performance"),
                net_rx: add("\\Network Interface(*)\\Bytes Received/sec"),
                net_tx: add("\\Network Interface(*)\\Bytes Sent/sec"),
                disk_r: add("\\PhysicalDisk(_Total)\\Disk Read Bytes/sec"),
                disk_w: add("\\PhysicalDisk(_Total)\\Disk Write Bytes/sec"),
                gpu_mem: add("\\GPU Adapter Memory(*)\\Dedicated Usage"),
                // Built into Windows, no driver needed: RAPL package power
                // (milliwatts) through the Energy Meter Interface, and ACPI
                // thermal zones (tenths of a kelvin).
                pkg_power: add("\\Energy Meter(RAPL_Package0_PKG)\\Power"),
                thermal: add("\\Thermal Zone Information(*)\\High Precision Temperature")
                    .or_else(|| add("\\Thermal Zone Information(*)\\Temperature")),
                query: q,
                buf: Vec::new(),
            };
            PdhCollectQueryData(q);
            Some(p)
        }
    }

    fn collect(&mut self) {
        unsafe {
            PdhCollectQueryData(self.query);
        }
    }

    fn value(&self, c: Option<isize>) -> Option<f64> {
        let c = c?;
        unsafe {
            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            if PdhGetFormattedCounterValue(c, PDH_FMT_DOUBLE | 0x8000, std::ptr::null_mut(), &mut v)
                == 0
                && (v.CStatus == 0 || v.CStatus == 1)
            {
                Some(v.Anonymous.doubleValue)
            } else {
                None
            }
        }
    }

    /// All instances of a wildcard counter as (instance name, value).
    fn array(&mut self, c: Option<isize>) -> Option<Vec<(String, f64)>> {
        let c = c?;
        unsafe {
            let mut size: u32 = 0;
            let mut count: u32 = 0;
            let r = PdhGetFormattedCounterArrayW(
                c,
                PDH_FMT_DOUBLE | 0x8000,
                &mut size,
                &mut count,
                std::ptr::null_mut(),
            );
            if r != PDH_MORE_DATA as u32 || size == 0 {
                return None;
            }
            if self.buf.len() < size as usize {
                self.buf.resize(size as usize + 256, 0);
            }
            let items = self.buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(
                c,
                PDH_FMT_DOUBLE | 0x8000,
                &mut size,
                &mut count,
                items,
            ) != 0
            {
                return None;
            }
            let mut out = Vec::with_capacity(count as usize);
            for i in 0..count as usize {
                let it = &*items.add(i);
                if it.FmtValue.CStatus != 0 && it.FmtValue.CStatus != 1 {
                    continue;
                }
                let mut n = 0;
                while *it.szName.add(n) != 0 {
                    n += 1;
                }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(it.szName, n));
                out.push((name, it.FmtValue.Anonymous.doubleValue));
            }
            Some(out)
        }
    }
}

// ---------------------------------------------------------------- registry / misc

fn reg_string(path: &str, name: &str) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 256];
        let mut len = (buf.len() * 2) as u32;
        let p = wide(path);
        let n = wide(name);
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            p.as_ptr(),
            n.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut len,
        );
        if r != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]).trim().to_string())
    }
}

fn reg_dword(path: &str, name: &str) -> Option<u32> {
    unsafe {
        let mut v: u32 = 0;
        let mut len = 4u32;
        let p = wide(path);
        let n = wide(name);
        let r = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            p.as_ptr(),
            n.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut v as *mut u32 as *mut c_void,
            &mut len,
        );
        if r == 0 {
            Some(v)
        } else {
            None
        }
    }
}

/// LUID strings ("0x00000000_0x0000D1B5") of NVIDIA adapters, via DXGI.
/// Enumerating adapters does not create a device, so it doesn't wake a GPU.
fn nvidia_luids() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let Ok(lib) = libloading::Library::new("dxgi.dll") else {
            return out;
        };
        type Create =
            unsafe extern "system" fn(*const windows_sys::core::GUID, *mut *mut c_void) -> i32;
        let Ok(create) = lib.get::<Create>(b"CreateDXGIFactory1\0") else {
            return out;
        };
        let iid = windows_sys::core::GUID::from_u128(0x770aae78_f26f_4dba_a829_253c83d1b387);
        let mut fac: *mut c_void = std::ptr::null_mut();
        if create(&iid, &mut fac) < 0 || fac.is_null() {
            return out;
        }
        let vt = *(fac as *const *const usize);
        type Enum1 = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
        type Release = unsafe extern "system" fn(*mut c_void) -> u32;
        type Desc1 = unsafe extern "system" fn(*mut c_void, *mut u8) -> i32;
        let enum1: Enum1 = std::mem::transmute(*vt.add(12));
        let fac_release: Release = std::mem::transmute(*vt.add(2));
        let mut i = 0;
        loop {
            let mut ad: *mut c_void = std::ptr::null_mut();
            if enum1(fac, i, &mut ad) < 0 || ad.is_null() {
                break;
            }
            let avt = *(ad as *const *const usize);
            let desc1: Desc1 = std::mem::transmute(*avt.add(10));
            let rel: Release = std::mem::transmute(*avt.add(2));
            let mut d = [0u8; 320];
            if desc1(ad, d.as_mut_ptr()) >= 0 {
                let vendor = u32::from_le_bytes(d[256..260].try_into().unwrap());
                let low = u32::from_le_bytes(d[296..300].try_into().unwrap());
                let high = u32::from_le_bytes(d[300..304].try_into().unwrap());
                if vendor == 0x10DE {
                    out.push(format!("0x{:08x}_0x{:08x}", high, low));
                }
            }
            rel(ad);
            i += 1;
        }
        fac_release(fac);
    }
    out
}

// ---------------------------------------------------------------- HWiNFO shared memory

struct HwInfo {
    handle: HANDLE,
    view: *const u8,
    last_poll: i64,
    last_change: Instant,
}

struct CpuExtra {
    temp: Option<f32>,
    power: Option<f32>,
    clock: Option<f32>,
}

unsafe fn rd_u32(p: *const u8, off: usize) -> u32 {
    std::ptr::read_unaligned(p.add(off) as *const u32)
}

unsafe fn cstr_at(p: *const u8, off: usize, max: usize) -> &'static [u8] {
    let s = std::slice::from_raw_parts(p.add(off), max);
    let end = s.iter().position(|&b| b == 0).unwrap_or(max);
    &s[..end]
}

impl HwInfo {
    fn open() -> Option<HwInfo> {
        unsafe {
            let name = wide("Global\\HWiNFO_SENS_SM2");
            let h = OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr());
            if h.is_null() {
                return None;
            }
            let v = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
            if v.Value.is_null() {
                CloseHandle(h);
                return None;
            }
            let p = v.Value as *const u8;
            if rd_u32(p, 0) != 0x5369_5748 {
                // "HWiS"
                UnmapViewOfFile(v);
                CloseHandle(h);
                return None;
            }
            Some(HwInfo {
                handle: h,
                view: p,
                last_poll: 0,
                last_change: Instant::now(),
            })
        }
    }

    /// Returns None when HWiNFO stopped updating (it exited or shared memory
    /// support was switched off), so the caller can drop the mapping.
    fn read(&mut self) -> Option<CpuExtra> {
        unsafe {
            let p = self.view;
            let poll = std::ptr::read_unaligned(p.add(12) as *const i64);
            if poll != self.last_poll {
                self.last_poll = poll;
                self.last_change = Instant::now();
            } else if self.last_change.elapsed() > Duration::from_secs(15) {
                return None;
            }
            let off = rd_u32(p, 32) as usize;
            let size = rd_u32(p, 36) as usize;
            let n = rd_u32(p, 40) as usize;
            if size < 316 || n > 4096 {
                return None;
            }
            const TEMPS: &[&[u8]] = &[
                b"CPU (Tctl/Tdie)",
                b"CPU Tctl/Tdie",
                b"CPU Die (average)",
                b"CPU (Tctl)",
                b"CPU Package",
                b"CPU (Tdie)",
                b"Core Max",
            ];
            const POWERS: &[&[u8]] = &[b"CPU Package Power", b"CPU PPT", b"CPU Power"];
            const CLOCKS: &[&[u8]] = &[b"Average Effective Clock", b"Core Clocks (avg)"];
            let mut best_t = (usize::MAX, None);
            let mut best_p = (usize::MAX, None);
            let mut best_c = (usize::MAX, None);
            for i in 0..n {
                let r = p.add(off + i * size);
                let kind = rd_u32(r, 0);
                let label = cstr_at(r, 12, 128);
                let value = std::ptr::read_unaligned(r.add(284) as *const f64) as f32;
                let (list, best) = match kind {
                    1 => (TEMPS, &mut best_t),
                    5 => (POWERS, &mut best_p),
                    6 => (CLOCKS, &mut best_c),
                    _ => continue,
                };
                if let Some(rank) = list.iter().position(|l| *l == label) {
                    if rank < best.0 {
                        *best = (rank, Some(value));
                    }
                }
            }
            Some(CpuExtra {
                temp: best_t.1,
                power: best_p.1,
                clock: best_c.1,
            })
        }
    }
}

impl Drop for HwInfo {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.view as *mut c_void,
            });
            CloseHandle(self.handle);
        }
    }
}

// ---------------------------------------------------------------- LibreHardwareMonitor

fn lhm_fetch(addr: &str) -> Option<CpuExtra> {
    let sa: std::net::SocketAddr = addr.parse().ok()?;
    let mut s = std::net::TcpStream::connect_timeout(&sa, Duration::from_millis(150)).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(700))).ok()?;
    s.write_all(b"GET /data.json HTTP/1.0\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .ok()?;
    let mut body = Vec::with_capacity(64 * 1024);
    s.read_to_end(&mut body).ok()?;
    let start = body.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let root: serde_json::Value = serde_json::from_slice(&body[start..]).ok()?;
    let mut temps: Vec<(usize, f32)> = Vec::new();
    let mut powers: Vec<(usize, f32)> = Vec::new();
    fn num(v: &serde_json::Value) -> Option<f32> {
        let s = v.as_str()?.replace(',', ".");
        let t: String = s
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
            .collect();
        t.parse().ok()
    }
    fn walk(n: &serde_json::Value, temps: &mut Vec<(usize, f32)>, powers: &mut Vec<(usize, f32)>) {
        let id = n.get("SensorId").and_then(|v| v.as_str()).unwrap_or("");
        if id.starts_with("/amdcpu") || id.starts_with("/intelcpu") {
            let text = n.get("Text").and_then(|v| v.as_str()).unwrap_or("");
            let ty = n.get("Type").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(v) = n.get("Value").and_then(num) {
                if ty == "Temperature" {
                    let order = [
                        "Core (Tctl/Tdie)",
                        "Core (Tctl)",
                        "Tctl",
                        "CPU Package",
                        "Core Average",
                        "Core (Tdie)",
                    ];
                    if let Some(r) = order.iter().position(|o| *o == text) {
                        temps.push((r, v));
                    }
                } else if ty == "Power" {
                    let order = ["Package", "CPU Package"];
                    if let Some(r) = order.iter().position(|o| *o == text) {
                        powers.push((r, v));
                    }
                }
            }
        }
        if let Some(ch) = n.get("Children").and_then(|c| c.as_array()) {
            for c in ch {
                walk(c, temps, powers);
            }
        }
    }
    walk(&root, &mut temps, &mut powers);
    temps.sort_by_key(|t| t.0);
    powers.sort_by_key(|t| t.0);
    if temps.is_empty() && powers.is_empty() {
        return None;
    }
    Some(CpuExtra {
        temp: temps.first().map(|t| t.1),
        power: powers.first().map(|t| t.1),
        clock: None,
    })
}

// ---------------------------------------------------------------- sampler

enum CpuSource {
    None { next_probe: Instant },
    HwInfo(HwInfo),
    Lhm { next_fetch: Instant },
}

pub struct WinSensors {
    cfg: SensorCfg,
    pdh: Option<Pdh>,
    cpu_name: String,
    host: String,
    base_mhz: f32,
    nvml: Option<Nvml>,
    nvml_failed_at: Option<Instant>,
    nvidia_luids: Vec<String>,
    gpu_name: String,
    gpu_idle_since: Option<Instant>,
    cpu_src: CpuSource,
    lhm_cache: Option<CpuExtra>,
}

const CPU_KEY: &str = "HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0";

impl WinSensors {
    pub fn new(cfg: &SensorCfg) -> Self {
        let luids = if cfg.nvidia { nvidia_luids() } else { vec![] };
        WinSensors {
            cfg: cfg.clone(),
            pdh: Pdh::new(),
            cpu_name: reg_string(CPU_KEY, "ProcessorNameString").unwrap_or_else(|| "CPU".into()),
            host: std::env::var("COMPUTERNAME").unwrap_or_default(),
            base_mhz: reg_dword(CPU_KEY, "~MHz").unwrap_or(0) as f32,
            nvml: None,
            nvml_failed_at: None,
            gpu_name: String::new(),
            nvidia_luids: luids,
            gpu_idle_since: None,
            cpu_src: CpuSource::None {
                next_probe: Instant::now(),
            },
            lhm_cache: None,
        }
    }

    fn cpu_extra(&mut self) -> (Option<CpuExtra>, &'static str) {
        let now = Instant::now();
        match &mut self.cpu_src {
            CpuSource::None { next_probe } => {
                if now < *next_probe {
                    return (None, "");
                }
                if self.cfg.hwinfo {
                    if let Some(h) = HwInfo::open() {
                        self.cpu_src = CpuSource::HwInfo(h);
                        return self.cpu_extra();
                    }
                }
                if !self.cfg.lhm_address.is_empty() {
                    if let Some(x) = lhm_fetch(&self.cfg.lhm_address) {
                        self.cpu_src = CpuSource::Lhm {
                            next_fetch: now + Duration::from_secs(2),
                        };
                        self.lhm_cache = Some(x);
                        return (
                            self.lhm_cache.as_ref().map(|c| CpuExtra {
                                temp: c.temp,
                                power: c.power,
                                clock: None,
                            }),
                            "LHM",
                        );
                    }
                }
                self.cpu_src = CpuSource::None {
                    next_probe: now + Duration::from_secs(10),
                };
                (None, "")
            }
            CpuSource::HwInfo(h) => match h.read() {
                Some(x) => (Some(x), "HWiNFO"),
                None => {
                    self.cpu_src = CpuSource::None {
                        next_probe: now + Duration::from_secs(5),
                    };
                    (None, "")
                }
            },
            CpuSource::Lhm { next_fetch, .. } => {
                if now >= *next_fetch {
                    *next_fetch = now + Duration::from_secs(2);
                    match lhm_fetch(&self.cfg.lhm_address) {
                        Some(x) => self.lhm_cache = Some(x),
                        None => {
                            self.lhm_cache = None;
                            self.cpu_src = CpuSource::None {
                                next_probe: now + Duration::from_secs(10),
                            };
                            return (None, "");
                        }
                    }
                }
                (
                    self.lhm_cache.as_ref().map(|c| CpuExtra {
                        temp: c.temp,
                        power: c.power,
                        clock: None,
                    }),
                    "LHM",
                )
            }
        }
    }

    fn gpu(&mut self, gpu_mem: &Option<Vec<(String, f64)>>) -> Option<GpuStats> {
        if !self.cfg.nvidia {
            return None;
        }
        // Is the NVIDIA adapter in use? (dedicated VRAM allocated by anyone)
        let mut awake = true;
        if self.cfg.respect_gpu_sleep && !self.nvidia_luids.is_empty() {
            if let Some(list) = gpu_mem {
                let used: f64 = list
                    .iter()
                    .filter(|(n, _)| {
                        let n = n.to_ascii_lowercase();
                        self.nvidia_luids.iter().any(|l| n.contains(l.as_str()))
                    })
                    .map(|(_, v)| *v)
                    .sum();
                awake = used > 1.0 * 1024.0 * 1024.0;
            }
        }
        if !awake {
            let since = *self.gpu_idle_since.get_or_insert_with(Instant::now);
            // Release NVML after a while so it can't hold the GPU awake.
            if since.elapsed() > Duration::from_secs(30) {
                self.nvml = None;
            }
            if self.gpu_name.is_empty() {
                return None;
            }
            return Some(GpuStats {
                name: self.gpu_name.clone(),
                awake: false,
                usage: Some(0.0),
                power: Some(0.0),
                ..Default::default()
            });
        }
        self.gpu_idle_since = None;
        if self.nvml.is_none() {
            if let Some(t) = self.nvml_failed_at {
                if t.elapsed() < Duration::from_secs(60) {
                    return None;
                }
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
        let mut s = Snapshot {
            cpu_name: self.cpu_name.clone(),
            host: self.host.clone(),
            swap_label: "COMMIT",
            ..Default::default()
        };
        let mut gpu_mem = None;
        if let Some(p) = &mut self.pdh {
            p.collect();
            s.cpu_usage = p.value(p.cpu_total).map(|v| v.clamp(0.0, 100.0) as f32);
            if let Some(list) = p.array(p.cpu_cores) {
                let mut cores: Vec<((u32, u32), f32)> = list
                    .into_iter()
                    .filter(|(n, _)| !n.contains("_Total"))
                    .map(|(n, v)| {
                        let mut it = n.split(',');
                        let a = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                        let b = it.next().and_then(|x| x.parse().ok()).unwrap_or(a);
                        ((a, b), v.clamp(0.0, 100.0) as f32)
                    })
                    .collect();
                cores.sort_by_key(|c| c.0);
                s.cpu_cores = cores.into_iter().map(|c| c.1).collect();
            }
            if let Some(perf) = p.value(p.cpu_perf) {
                if self.base_mhz > 0.0 {
                    s.cpu_freq_mhz = Some(self.base_mhz * perf as f32 / 100.0);
                }
            }
            let sum = |v: Option<Vec<(String, f64)>>| v.map(|l| l.iter().map(|x| x.1).sum::<f64>());
            let rx = p.array(p.net_rx);
            s.net_rx = sum(rx);
            let tx = p.array(p.net_tx);
            s.net_tx = sum(tx);
            s.disk_read = p.value(p.disk_r);
            s.disk_write = p.value(p.disk_w);
            gpu_mem = p.array(p.gpu_mem);
        }
        unsafe {
            let mut m: MEMORYSTATUSEX = std::mem::zeroed();
            m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut m) != 0 {
                s.mem_total = m.ullTotalPhys;
                s.mem_used = m.ullTotalPhys - m.ullAvailPhys;
                s.swap_total = m.ullTotalPageFile;
                s.swap_used = m.ullTotalPageFile - m.ullAvailPageFile;
            }
            s.uptime_secs = GetTickCount64() / 1000;
        }
        // Driver-free fallbacks from Windows' own counters.
        let mut win_power = None;
        let mut win_temp = None;
        if let Some(p) = &mut self.pdh {
            win_power = p.value(p.pkg_power).filter(|v| *v > 0.0).map(|mw| (mw / 1000.0) as f32);
            win_temp = p.array(p.thermal).and_then(|l| {
                l.iter()
                    .map(|(_, v)| if *v > 1000.0 { (*v / 10.0 - 273.15) as f32 } else { (*v - 273.15) as f32 })
                    .filter(|t| *t > 0.0 && *t < 125.0)
                    .reduce(f32::max)
            });
        }
        let (extra, src) = self.cpu_extra();
        if let Some(x) = extra {
            s.cpu_temp = x.temp;
            s.cpu_power = x.power;
            if let Some(c) = x.clock {
                s.cpu_freq_mhz = Some(c);
            }
        }
        let mut src = src.to_string();
        if s.cpu_power.is_none() && win_power.is_some() {
            s.cpu_power = win_power;
            src = if src.is_empty() { "WINDOWS".into() } else { src };
        }
        if s.cpu_temp.is_none() && win_temp.is_some() {
            s.cpu_temp = win_temp;
            src = if src.is_empty() { "WINDOWS".into() } else { src };
        }
        s.cpu_sensor_source = src;
        s.gpu = self.gpu(&gpu_mem);
        s
    }
}

impl Drop for Pdh {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}

//! IdleFrame's own power use, estimated.
//!
//! No consumer PC can meter one program's power, so this does what Windows
//! Task Manager and powertop do: it gives the process its share of the CPU
//! package power, in proportion to the CPU time it used against the CPU time
//! everything used. IdleFrame draws in software and doesn't touch the GPU,
//! so the GPU adds nothing. The running total is kept in `energy.txt` next to
//! the settings and survives restarts.

use crate::sensors::Snapshot;
use std::path::PathBuf;
use std::time::Instant;

pub struct Meter {
    last_cpu: f64,
    last_at: Instant,
    ncpu: f32,
    /// Estimated draw right now, in watts.
    pub watts: Option<f32>,
    /// Energy used since IdleFrame was first run, in watt-hours.
    pub lifetime_wh: f64,
    last_save: Instant,
    path: PathBuf,
}

/// CPU time this process has used, in seconds.
#[cfg(windows)]
fn cpu_secs() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let z = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    let ok = unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    if ok == 0 {
        return 0.0;
    }
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
    t(k) + t(u)
}

#[cfg(not(windows))]
fn cpu_secs() -> f64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    if unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut ts) } != 0 {
        return 0.0;
    }
    ts.tv_sec as f64 + ts.tv_nsec as f64 / 1e9
}

impl Meter {
    pub fn new() -> Meter {
        let path = crate::config::config_dir().join("energy.txt");
        let lifetime_wh = std::fs::read_to_string(&path).ok().and_then(|s| s.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v >= 0.0).unwrap_or(0.0);
        Meter {
            last_cpu: cpu_secs(),
            last_at: Instant::now(),
            ncpu: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f32,
            watts: None,
            lifetime_wh,
            last_save: Instant::now(),
            path,
        }
    }

    /// Call once per sample.
    pub fn update(&mut self, s: &Snapshot) {
        let (cpu, now) = (cpu_secs(), Instant::now());
        let dt = now.duration_since(self.last_at).as_secs_f64();
        if dt < 0.2 {
            return;
        }
        // our share of the whole machine's CPU time, and everyone's
        let own = ((cpu - self.last_cpu) / dt) as f32 / self.ncpu;
        self.last_cpu = cpu;
        self.last_at = now;
        let all = s.cpu_usage.map(|u| u / 100.0).unwrap_or(own);
        let w = s.cpu_power.map(|p| p * own / all.max(own).max(0.01));
        self.watts = match (self.watts, w) {
            (Some(a), Some(b)) => Some(a + (b - a) * 0.3),
            (_, b) => b,
        };
        if let Some(w) = self.watts {
            // a long gap (sleep) shouldn't count
            self.lifetime_wh += w as f64 * dt.min(10.0) / 3600.0;
        }
        if self.last_save.elapsed().as_secs() >= 300 {
            self.save();
        }
    }

    pub fn save(&mut self) {
        self.last_save = Instant::now();
        let _ = std::fs::create_dir_all(self.path.parent().unwrap_or(&self.path));
        let _ = std::fs::write(&self.path, format!("{:.6}\n", self.lifetime_wh));
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.save();
    }
}

/// "0.04 W", "120 mW".
pub fn fmt_watts(w: f32) -> String {
    if w < 0.1 {
        format!("{:.0} mW", w * 1000.0)
    } else {
        format!("{:.2} W", w)
    }
}

/// "350 mWh", "2.41 Wh", "1.20 kWh".
pub fn fmt_energy(wh: f64) -> String {
    if wh < 1.0 {
        format!("{:.0} mWh", wh * 1000.0)
    } else if wh < 1000.0 {
        format!("{:.2} Wh", wh)
    } else {
        format!("{:.2} kWh", wh / 1000.0)
    }
}

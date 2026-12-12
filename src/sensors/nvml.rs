//! NVIDIA GPU stats through NVML, loaded at runtime (nvml.dll ships with the
//! Windows driver, libnvidia-ml.so.1 with the Linux one), so the binary still
//! runs on machines without an NVIDIA GPU.

use super::GpuStats;
use libloading::Library;
use std::ffi::{c_char, c_int, c_uint, c_void, CStr};

type Dev = *mut c_void;
type Ret = c_int;

#[repr(C)]
#[derive(Default)]
struct Util {
    gpu: c_uint,
    memory: c_uint,
}

#[repr(C)]
#[derive(Default)]
struct Mem {
    total: u64,
    free: u64,
    used: u64,
}

pub struct Nvml {
    _lib: Library,
    shutdown: unsafe extern "C" fn() -> Ret,
    dev: Dev,
    name: String,
    util: unsafe extern "C" fn(Dev, *mut Util) -> Ret,
    mem: unsafe extern "C" fn(Dev, *mut Mem) -> Ret,
    temp: unsafe extern "C" fn(Dev, c_int, *mut c_uint) -> Ret,
    power: unsafe extern "C" fn(Dev, *mut c_uint) -> Ret,
    limit: unsafe extern "C" fn(Dev, *mut c_uint) -> Ret,
    clock: unsafe extern "C" fn(Dev, c_int, *mut c_uint) -> Ret,
    fan: unsafe extern "C" fn(Dev, *mut c_uint) -> Ret,
    pstate: unsafe extern "C" fn(Dev, *mut c_int) -> Ret,
}

fn open_lib() -> Option<Library> {
    #[cfg(windows)]
    let names: &[&str] = &[
        "nvml.dll",
        "C:\\Windows\\System32\\nvml.dll",
        "C:\\Program Files\\NVIDIA Corporation\\NVSMI\\nvml.dll",
    ];
    #[cfg(not(windows))]
    let names: &[&str] = &["libnvidia-ml.so.1", "libnvidia-ml.so"];
    for n in names {
        if let Ok(l) = unsafe { Library::new(n) } {
            return Some(l);
        }
    }
    None
}

unsafe fn get<T: Copy>(lib: &Library, name: &[u8]) -> Option<T> {
    lib.get::<T>(name).ok().map(|s| *s)
}

macro_rules! sym {
    ($lib:expr, $name:literal) => {
        get(&$lib, $name)?
    };
}

impl Nvml {
    pub fn open() -> Option<Nvml> {
        let lib = open_lib()?;
        unsafe {
            let init: unsafe extern "C" fn() -> Ret = sym!(lib, b"nvmlInit_v2\0");
            if init() != 0 {
                return None;
            }
            let count_fn: unsafe extern "C" fn(*mut c_uint) -> Ret =
                sym!(lib, b"nvmlDeviceGetCount_v2\0");
            let by_index: unsafe extern "C" fn(c_uint, *mut Dev) -> Ret =
                sym!(lib, b"nvmlDeviceGetHandleByIndex_v2\0");
            let name_fn: unsafe extern "C" fn(Dev, *mut c_char, c_uint) -> Ret =
                sym!(lib, b"nvmlDeviceGetName\0");
            let shutdown: unsafe extern "C" fn() -> Ret = sym!(lib, b"nvmlShutdown\0");
            let mut n: c_uint = 0;
            if count_fn(&mut n) != 0 || n == 0 {
                shutdown();
                return None;
            }
            let mut dev: Dev = std::ptr::null_mut();
            if by_index(0, &mut dev) != 0 {
                shutdown();
                return None;
            }
            let mut buf = [0 as c_char; 96];
            let name = if name_fn(dev, buf.as_mut_ptr(), buf.len() as c_uint) == 0 {
                CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned()
            } else {
                "NVIDIA GPU".into()
            };
            Some(Nvml {
                shutdown,
                dev,
                name,
                util: sym!(lib, b"nvmlDeviceGetUtilizationRates\0"),
                mem: sym!(lib, b"nvmlDeviceGetMemoryInfo\0"),
                temp: sym!(lib, b"nvmlDeviceGetTemperature\0"),
                power: sym!(lib, b"nvmlDeviceGetPowerUsage\0"),
                limit: sym!(lib, b"nvmlDeviceGetEnforcedPowerLimit\0"),
                clock: sym!(lib, b"nvmlDeviceGetClockInfo\0"),
                fan: sym!(lib, b"nvmlDeviceGetFanSpeed\0"),
                pstate: sym!(lib, b"nvmlDeviceGetPerformanceState\0"),
                _lib: lib,
            })
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn sample(&self) -> GpuStats {
        let d = self.dev;
        let mut g = GpuStats {
            name: self.name.clone(),
            awake: true,
            ..Default::default()
        };
        unsafe {
            let mut u = Util::default();
            if (self.util)(d, &mut u) == 0 {
                g.usage = Some(u.gpu as f32);
            }
            let mut m = Mem::default();
            if (self.mem)(d, &mut m) == 0 {
                g.vram_used = Some(m.used);
                g.vram_total = Some(m.total);
            }
            let mut v: c_uint = 0;
            if (self.temp)(d, 0, &mut v) == 0 {
                g.temp = Some(v as f32);
            }
            if (self.power)(d, &mut v) == 0 {
                g.power = Some(v as f32 / 1000.0);
            }
            if (self.limit)(d, &mut v) == 0 {
                g.power_limit = Some(v as f32 / 1000.0);
            }
            if (self.clock)(d, 0, &mut v) == 0 {
                g.clock_core = Some(v);
            }
            if (self.clock)(d, 2, &mut v) == 0 {
                g.clock_mem = Some(v);
            }
            if (self.fan)(d, &mut v) == 0 {
                g.fan = Some(v);
            }
            let mut p: c_int = 0;
            if (self.pstate)(d, &mut p) == 0 {
                g.pstate = Some(p);
            }
        }
        g
    }
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe {
            (self.shutdown)();
        }
    }
}

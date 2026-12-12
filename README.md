# IdleFrame

A minimal live wallpaper that shows the time and what your PC is doing (CPU, GPU, memory,
power, temperatures, network/disk and session peaks) in a dark, boxes-and-lines layout.
It sits in the real wallpaper layer, behind your desktop icons.

![Single display](docs/preview-single.png)

With a second display attached, the panels are **spread** across the screens instead of being
repeated, and each screen is laid out for its own size and orientation (portrait included):

![Two displays, landscape + portrait](docs/preview-dual.png)

## Why it's light

* Native Rust binary (~0.9 MB), no browser engine, no GPU, no game loop.
* Redraws once a second, only the panels, and sends only those rectangles to the screen.
  The background is drawn once per layout.
* Stops drawing a monitor while a maximised or fullscreen window covers it (games, video).
* Runs at below-normal priority in Windows *efficiency mode* (EcoQoS).
* Leaves a sleeping laptop dGPU asleep: it checks whether the NVIDIA GPU is in use from the
  Windows graphics kernel counters (or sysfs on Linux) before touching NVML.

Measured on a Ryzen 7 250 / RTX 5060 Laptop at 2560×1440: about **0.03 % total CPU**,
**~22 MB** working set, **0 %** GPU.

## Multi-monitor

* The clock lives on the primary display; the other panels are balanced across all displays
  by area.
* Plugging in or removing a display, rotating one, changing resolution/scaling or moving the
  taskbar re-lays everything out automatically within about a second.
* You can pin panels to displays yourself with `layout.monitors` in the config.

## Sensors

| Reading | Windows | Linux |
|---|---|---|
| CPU load, per-thread load, clock | Performance counters (same as Task Manager) | `/proc/stat`, cpufreq |
| Memory, commit / swap | `GlobalMemoryStatusEx` | `/proc/meminfo` |
| Network, disk throughput | Performance counters | `/proc/net/dev`, `/proc/diskstats` |
| NVIDIA load, temp, power, VRAM, clocks, fan | NVML (ships with the driver) | NVML |
| CPU temperature | **HWiNFO** or **LibreHardwareMonitor** (see below) | hwmon (`k10temp`, `zenpower`, `coretemp`) |
| CPU package power | **HWiNFO** or **LibreHardwareMonitor** | RAPL (`/sys/class/powercap`) |

**CPU temperature and power on Windows.** Windows has no API for these on AMD CPUs; reading
them needs a kernel driver. IdleFrame doesn't install one. Instead it reads them from either of
these if they're running, and picks them up automatically:

* **HWiNFO** – open *Settings → General/User Interface → Shared Memory Support* and tick it,
  and keep HWiNFO running (it can start minimised to the tray). Note: in the free version,
  shared memory switches itself off after 12 hours and needs re-enabling.
* **LibreHardwareMonitor** (free, open source) – *Options → Remote Web Server → Run*
  (default port 8085). It installs the PawnIO driver on first run.

Until one of them is running, those two values show `—`.

**CPU power on Linux.** Recent kernels make RAPL counters root-only. To allow your user to read
them (fine on a personal machine; it re-exposes the PLATYPUS power side channel), add a udev rule, e.g. `/etc/udev/rules.d/90-rapl.rules`:

```
SUBSYSTEM=="powercap", ACTION=="add", RUN+="/bin/chmod a+r /sys%p/energy_uj"
```

## Build and run

Requires [Rust](https://rustup.rs).

```
cargo build --release
```

**Windows:** run `target\release\idleframe.exe`. A tray icon offers *Reload config* and *Quit*.
To start with Windows: `idleframe.exe --autostart on` (`off` to undo).

**Linux (X11):** needs an X server (Xorg, or XWayland where the compositor honours desktop
windows). Run `target/release/idleframe`. To start with your session:
`idleframe --autostart on`.

**Linux (Wayland without desktop-window support):** use export mode, which re-renders an image
per monitor and hands it to your wallpaper tool:

```
idleframe --export /tmp/idleframe --every 30 --exec 'swww img {file} --outputs {output}'
```

Other options:

```
idleframe --snapshot <dir> [--monitors 2560x1440,1080x1920] [--seconds 10]
idleframe --config <file>
idleframe --help
```

`--snapshot` renders once to BMP files, handy for previewing layouts for monitor setups you
don't have plugged in.

## Configuration

Copy [`config.example.toml`](config.example.toml) to `%APPDATA%\IdleFrame\config.toml`
(Windows) or `~/.config/idleframe/config.toml` (Linux). Everything is optional: colours,
12/24-hour clock, seconds, margins, fonts, which panels go on which display, and which sensor
sources to use. A small log is written next to the config file.

## How it attaches to the desktop

* **Windows 10 / 11 up to 23H2:** child windows of the `WorkerW` that Explorer creates behind the
  icon layer.
* **Windows 11 24H2 and later:** layered child windows of `Progman`, ordered between the icon
  view and the wallpaper `WorkerW` (this needs the embedded Windows 8+ manifest).
* If Explorer restarts, IdleFrame re-attaches. On exit, the normal wallpaper is restored.

## License

MIT

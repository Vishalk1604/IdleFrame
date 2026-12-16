# <img src="assets/icon.png" width="36" align="top"> IdleFrame

A live wallpaper in black and dark grays with sharp edges. It shows the time and what your PC is
doing (CPU, GPU, memory, power, temperatures, network/disk and session peaks) over generated
artwork. It sits in the real wallpaper layer, behind your desktop icons.

## Download

Get it from **[Releases](https://github.com/Vishalk1604/IdleFrame/releases/latest)**.

* **Windows 10/11:** download `IdleFrame.exe` and run it. There is no installer. The exe isn't
  code-signed, so Windows SmartScreen may warn the first time: choose *More info*, then
  *Run anyway*. Keep the file somewhere permanent if you turn on *Start with Windows*.
* **Linux (X11):** download `idleframe-linux-x86_64.tar.gz`, unpack and run `./idleframe`.
  This build is compiled and render-tested in CI, but hasn't been tried on a real desktop yet.

## Settings

Click the tray icon, or run the exe again while it's running. Changes apply immediately.

![Settings window](docs/settings.png)

Theme, accent colour, widget size, left/right position, 12/24-hour clock, °C/°F, seconds, art
card, start with Windows, smooth animation (value easing, hover highlight, theme cross-fade;
paused on battery unless you turn *Calm on battery* off) and pausing while covered.
Right-clicking the tray icon gives quick access to themes, display modes, *Pause updates* and
*Quit*.

### Display modes (Windows)

The *Display* tab saves the ways you set up your screens and switches between them in one
click, from the tab or from *Display mode* in the tray menu.

![Display tab](docs/settings-display.png)

Set your screens up in Windows (or start from how they are now) and press *Save current
layout*. Then, per mode, you can:

* drag the screens to arrange them, as in Windows Settings: they snap edge to edge, and keep
  the offset you give them (a portrait screen sitting higher than the main one, say);
* turn each screen on or off (a mode with only the second screen, for games);
* pick the main screen, the orientation (landscape, portrait, or either flipped), the resolution
  and refresh rate from what that screen offers, and HDR where the screen has it.

A switch stays as it is, with no "keep these settings?" question. Some GPU drivers (through
Windows Settings too) leave the mouse on a screen that was just turned portrait or landscape as
if it still had its old shape: the pointer drawn sideways and clicks landing in the wrong place.
IdleFrame turns such a screen off and back on as part of the switch, which brings it back fresh,
and reloads the pointer. If it ever happens anyway (after switching in Windows Settings, say),
*Display mode › Reset screens* in the tray menu does the same in place. Modes are kept in `displays.toml` next to the settings,
and screens are recognised by their device, so a mode still finds them after a reboot.

## Themes

Use the category filters in **Wallpaper** to narrow the gallery. Scroll over the
previews or drag the scrollbar to see the remaining themes. The gallery uses sample
readings. Choosing a theme applies your own settings and live readings immediately.

| Liquid metal | Cybersigilism |
|---|---|
| **Liquid2** · Polished folds with broad silver reflections<br>![Liquid2](docs/theme-liquid2.png) | **Reliquary** · Rose window, pointed arches and petal gauges<br>![Reliquary](docs/theme-reliquary.png) |
| **Liquid** · Molten silver and chrome gauges<br>![Liquid](docs/theme-liquid.png) | **Nocturne** · Winged crescent and suspended jewels<br>![Nocturne](docs/theme-nocturne.png) |
| **Tide** · A suspended droplet and water-level meters<br>![Tide](docs/theme-tide.png) | **Vesper** · Mirrored cybersigil and tapered gauges<br>![Vesper](docs/theme-vesper.png) |

| Liquid metal | |
|---|---|
| **Veil** · Sweeping waves and separate load traces<br>![Veil](docs/theme-veil.png) | **Mercury** · Silver ribbons over a black pool<br>![Mercury](docs/theme-mercury.png) |

| Minimal | Night sky |
|---|---|
| **Axis** · Graphite eclipse, load scales and a year in dots<br>![Axis](docs/theme-axis.png) | **Aurora** · Northern lights over a mountain lake<br>![Aurora](docs/theme-aurora.png) |
| **Fold** · Pleated paper and angled thread indicators<br>![Fold](docs/theme-fold.png) | **Lunar** · Shaded terrain, seven-day phase chart and orbital gauges<br>![Lunar](docs/theme-lunar.png) |
| **Mono** · A ribbed sculpture, segmented meters and a monthly calendar<br>![Mono](docs/theme-mono.png) | **Starfield** · Stats joined into constellations<br>![Starfield](docs/theme-starfield.png) |

**Ridge** pairs mountains at night with fine survey lines.

![Ridge](docs/theme-ridge.png)

Older settings for Sigil, Thorn, Seraph and Nova now select Vesper.

The live canvas matches each monitor. The eight silver and chrome backgrounds use
3840 × 3840 originals, with a native 3840 × 2160 crop on a landscape 4K display.
Open **Theme art** to find clean copies in `Pictures\IdleFrame`. The stats and their
shading are applied separately. Lunar uses procedural terrain and an approximate
moon phase for the local date.

To regenerate the original artwork, run `art-src/render-all.sh` from the project root.
Liquid, Liquid2 and Mercury use Blender Cycles. For Tide, Veil and the three cybersigils, run
`cargo run --release --example silver`. Their renderer averages nine samples per pixel.
Run `cargo test --release render_gallery -- --ignored` to generate the 4K sample
wallpapers in `target/proofs` and refresh the screenshots and gallery thumbnails.

**Its own power.** The *SELF* row shows IdleFrame's own estimated draw right now and the
energy it has used in total since it was first run (kept in `energy.txt` next to the settings).
No PC can meter one program directly, so it is an estimate: IdleFrame's share of the CPU time
used on the machine, times the CPU package power. It draws in software, so it adds no GPU load.

**Art card.** Depending on the theme, the art card shows a lunar week, a calendar, a year in dots,
a decorative star compass, a daily wave pattern or sigil, the moon or a ringed planet. To show your own pictures instead, drop `.png`/`.jpg` files into the `cards` folder
(*Card pictures* in the settings window). One is picked per day, shown in grayscale by default
(`card_grayscale = false` in the config keeps colour).

With a second display attached, the widgets are **spread** across the screens instead of
repeated, and each screen is arranged for its own size and orientation:

![Two displays, landscape + portrait](docs/preview-dual.png)

## Why it's light

* Native Rust binary with embedded art, no browser engine, no GPU, no game loop.
* Redraws once a second (plus a few frames when a value jumps, if animation is on), only the
  small widget rectangles, and sends only those to the screen. The scene and card are drawn once per layout (and once a day for the moon phase).
* Stops drawing a monitor while a maximised or fullscreen window covers it (games, video).
* Runs at below-normal priority in Windows *efficiency mode* (EcoQoS).
* Leaves a sleeping laptop dGPU asleep: it checks whether the NVIDIA GPU is in use from the
  Windows graphics kernel counters (or sysfs on Linux) before touching NVML.

Measured on a Ryzen 7 250 / RTX 5060 Laptop with two displays: about **0.02-0.08 % total CPU**,
**~50-60 MB** working set, **0 %** GPU.

## Multi-monitor

* The clock lives on the primary display and the art card on another one; the other widgets
  are balanced across all displays by area.
* Plugging in or removing a display, rotating one, changing resolution/scaling or moving the
  taskbar re-lays everything out automatically within about a second.
* You can pin widgets to displays yourself with `layout.monitors` in the config.

## Sensors

| Reading | Windows | Linux |
|---|---|---|
| CPU load, per-thread load, clock | Performance counters (same as Task Manager) | `/proc/stat`, cpufreq |
| Memory, commit / swap | `GlobalMemoryStatusEx` | `/proc/meminfo` |
| Network, disk throughput | Performance counters | `/proc/net/dev`, `/proc/diskstats` |
| NVIDIA load, temp, power, VRAM, clocks, fan | NVML (ships with the driver) | NVML |
| CPU temperature | ACPI thermal zone, or HWiNFO / LibreHardwareMonitor if running | hwmon (`k10temp`, `zenpower`, `coretemp`) |
| CPU package power | Energy Meter (RAPL) counters, or HWiNFO / LibreHardwareMonitor | RAPL (`/sys/class/powercap`) |

**CPU temperature and power on Windows.** These come from counters built into Windows, with
no driver or extra tool needed: package power from the *Energy Meter* (RAPL) counters and
temperature from the ACPI thermal zone (on most laptops that's the CPU/APU sensor). If
**HWiNFO** (with *Shared Memory Support* on) or **LibreHardwareMonitor** (with its web server on,
port 8085) is running, IdleFrame prefers their readings, which use the exact Tctl/Tdie sensor.
The CPU tile shows which source is in use.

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

**Windows:** run `target\release\idleframe.exe`.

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
idleframe --theme liquid|liquid2|tide|veil|mercury|vesper|reliquary|nocturne|lunar|aurora|ridge|starfield|mono|axis|fold
idleframe --settings
idleframe --autostart on|off
idleframe --help
```

`--snapshot` renders once to BMP files, handy for previewing layouts for monitor setups you
don't have plugged in.

## Configuration

The settings window saves to `settings.toml`, which overrides `config.toml`. For the rest,
copy [`config.example.toml`](config.example.toml) to `%APPDATA%\IdleFrame\config.toml`
(Windows) or `~/.config/idleframe/config.toml` (Linux). Everything is optional: theme,
12/24-hour clock, seconds, widget size, margins, fonts, the art card, which widgets go on which
display, and which sensor sources to use. A small log is written next to the config file.

## How it attaches to the desktop

* **Windows 10 / 11 up to 23H2:** child windows of the `WorkerW` that Explorer creates behind the
  icon layer.
* **Windows 11 24H2 and later:** layered child windows of `Progman`, ordered between the icon
  view and the wallpaper `WorkerW` (this needs the embedded Windows 8+ manifest).
* If Explorer restarts, IdleFrame re-attaches. On exit, the normal wallpaper is restored.

## License

MIT

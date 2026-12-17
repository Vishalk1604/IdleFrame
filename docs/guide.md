# IdleFrame setup guide

[Downloads and quick start](../README.md#quick-start) · [Theme gallery](../README.md#theme-gallery) · [Example configuration](../config.example.toml)

## Verify a download

Download `SHA256SUMS.txt` and your platform's file from the [same GitHub release](https://github.com/Vishalk1604/IdleFrame/releases). In the download folder, compare the hash with the line for your filename. Letter case does not matter.

**Windows PowerShell**

```powershell
Get-FileHash .\IdleFrame.exe -Algorithm SHA256
Get-Content .\SHA256SUMS.txt
```

**Linux**

```sh
sha256sum idleframe-linux-x86_64.tar.gz
cat SHA256SUMS.txt
```

If the hashes differ, discard the download and check the release version before trying again.

## Settings and configuration

On Windows, click the tray icon or run IdleFrame again to open [Settings](settings.png). Changes take effect immediately. Choose a theme, accent, widget size, position, 12- or 24-hour clock, seconds and °C or °F. **Smooth animation** eases value changes and fades between themes. **Calm on battery** disables these effects on battery power.

For additional options, copy [config.example.toml](../config.example.toml) to the appropriate location and restart IdleFrame.

| Platform | Configuration file |
| --- | --- |
| Windows | `%APPDATA%\IdleFrame\config.toml` |
| Linux | `~/.config/idleframe/config.toml` or `$XDG_CONFIG_HOME/idleframe/config.toml` |

All fields are optional. The tray, settings window and saved theme choices write to `settings.toml`, which takes priority over matching keys in `config.toml`. This also applies to files passed with `--config`. Check `idleframe.log` in the default configuration folder if a setting fails to load.

## Widget placement

The default layout keeps the clock on your main display, puts the art card on a second display if available and balances the remaining widgets by area. [See a landscape and portrait setup](preview-dual.png).

To repeat the same widgets on every screen, set `spread = false` and leave `monitors = []` under `[layout]`. To specify exactly which widgets each screen gets, edit that section instead.

```toml
[layout]
scale = 1.0
margin = 0.05
monitors = [
  ["clock", "cpu", "system"],
  ["card", "gpu", "activity", "peaks"]
]
```

The first list belongs to the primary monitor. Other monitors follow in order of horizontal position, then vertical position. A manual list overrides automatic placement, so include every display you want to use. The margin is a fraction of the shorter screen edge.

## Windows display modes

Open **Display** and click **Save current layout**. For each saved mode, drag the screens into position and choose which are active. You can select a primary display, orientation, resolution, refresh rate and HDR where supported.

Each mode can also have a **screen tint**: switch it on, pick a colour (amber, soft yellow, red, rose, green or blue) and set the strength. Switching to the mode puts the tint on; switching to a mode without one takes it off, along with the HDR and layout changes. The tint covers every screen and lasts while IdleFrame runs; it comes back when IdleFrame starts. It is IdleFrame's own tint: Windows' **Accessibility › Screen tint** can only be switched by hand (Windows applies changes made any other way only after you sign out), so turn that one off and let your modes handle the tint, or the two add up.

![IdleFrame display settings with saved desktop layouts and monitor controls](settings-display.png)

Switch from the Display tab or **Display mode** in the tray menu. The change persists immediately. If the pointer appears sideways or clicks land in the wrong place after a rotation, choose **Display mode → Reset screens**. This cycles the displays and reloads the pointer. Modes are stored in `displays.toml` next to the settings.

IdleFrame attaches behind Explorer's desktop icons. Older versions of Windows use a `WorkerW` window. Windows 11 24H2 and later use layered children of `Progman`. If Explorer restarts, IdleFrame reconnects.

## Wallpaper art and photos

The five Liquid Metal backgrounds and three Cybersigilism backgrounds use 3840 × 3840 originals. A 4K landscape monitor displays a 3840 × 2160 crop. IdleFrame saves clean JPEGs without widgets in the **IdleFrame** folder under Pictures. On Windows, **Theme art** opens this folder.

The art card varies by theme. Lunar uses an approximate moon phase based on the local date. Other themes include a calendar, a year in dots, a star compass or a decorative pattern.

To show your own photos, place PNG or JPEG files in the `cards` folder next to your settings. **Card pictures** opens it on Windows. IdleFrame picks one photo per day. Set `card_grayscale = false` at the top of your config to keep the original colours.

## Sensor support

Readings depend on your hardware, driver and permissions. Each theme displays a selection of the available data.

| Reading | Windows | Linux |
| --- | --- | --- |
| CPU load, thread activity and frequency | Performance counters | `/proc/stat` and cpufreq |
| Memory and commit or swap | `GlobalMemoryStatusEx` | `/proc/meminfo` |
| Network and disk throughput | Performance counters | `/proc/net/dev` and `/proc/diskstats` |
| NVIDIA load, temperature, power, VRAM and clocks | NVIDIA driver with NVML | NVIDIA driver with NVML |
| CPU temperature | ACPI thermal zone, HWiNFO or LibreHardwareMonitor | hwmon, including k10temp, zenpower and coretemp |
| CPU package power | Energy Meter counters, HWiNFO or LibreHardwareMonitor | RAPL under `/sys/class/powercap` |

**Missing temperature or power on Windows?** The built-in thermal zone can represent a different part of the laptop. For CPU-specific readings, IdleFrame can read HWiNFO with Shared Memory Support enabled or LibreHardwareMonitor with its local web server enabled. The default address is `127.0.0.1:8085`. Set `lhm_address = ""` under `[sensors]` to disable that check.

**Missing CPU power on Linux?** Some kernels restrict access to the RAPL energy counters. IdleFrame can still show the other readings without elevated privileges.

**Missing GPU stats on a laptop?** IdleFrame checks for a sleeping discrete GPU before polling NVML. By default it avoids waking the GPU just to display readings.

## Performance and power

By default, sensors refresh once per second. IdleFrame caches the scene and updates widget regions. Windows uses below-normal priority and EcoQoS. **Pause when covered** skips drawing separately for each covered monitor.

An earlier measurement on a Ryzen 7 250 laptop with an RTX 5060 and two displays showed 0.02–0.08% total CPU and about 50–60 MB of working memory. This was one setup. It is not a memory or CPU limit for v0.8.0.

The **SELF** row estimates IdleFrame's power draw from the process's share of CPU time and CPU package power. The lifetime energy estimate is stored in `energy.txt` next to the settings.

## Linux and Wayland

Use an X11 session or a compositor that honours desktop windows through XWayland. To start IdleFrame automatically, place the binary in a permanent folder and run `./idleframe --autostart on`. Use `--autostart off` to remove the entry.

If your Wayland compositor does not support desktop windows, use export mode with a wallpaper tool such as `swww`. This example refreshes the image every 30 seconds for a single 4K display.

```sh
./idleframe --theme aurora --monitors 3840x2160 \
  --export "$HOME/.cache/idleframe" --every 30 --exec 'swww img "{file}"'
```

For multi-monitor setups, `--exec` can also substitute `{index}` (starting at 1) and `{output}` (the detected monitor ID). Check that the output names match your wallpaper tool.

## Command line

Use the executable path for your platform. Theme names are the names in the [gallery](../README.md#theme-gallery) in lowercase. The older names `sigil`, `thorn`, `seraph` and `nova` select Vesper.

```sh
./idleframe --help
./idleframe --theme nocturne
./idleframe --config ./desk.toml
./idleframe --theme axis --snapshot ./preview --monitors 2560x1440,1080x1920 --seconds 10
```

A normal launch with `--theme` saves your choice. The snapshot example samples for ten seconds and writes one BMP per monitor. Both `--snapshot` and `--export` leave the saved theme unchanged. On Windows, `IdleFrame.exe --settings` opens the settings window.

## Regenerate the artwork

The [standard build](../README.md#build-from-source) includes the finished art. Run these commands from the repository root only when changing the artwork or previews.

- `cargo run --release --example silver` regenerates Tide, Veil and the three cybersigils with nine samples per pixel.
- After building the release executable, run [art-src/render-all.sh](../art-src/render-all.sh) in a POSIX shell to regenerate all eight backgrounds. It also uses Blender Cycles with OptiX for Liquid, Liquid2 and Mercury. The script requires Python with Pillow. Override `BLENDER` and `IDLEFRAME` if the defaults do not match your installation.
- `cargo test --release render_gallery -- --ignored` renders 4K samples to `target/proofs` and refreshes the documentation images and gallery thumbnails. Rebuild to embed updated thumbnails.

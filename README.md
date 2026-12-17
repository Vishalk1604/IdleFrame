# IdleFrame — Live wallpaper and system monitor for Windows and Linux

IdleFrame is a free, open-source desktop wallpaper that shows **CPU, NVIDIA GPU and RAM usage** behind your icons. Check temperatures, power draw, network traffic and disk activity at a glance. The clock and graphs update over dark artwork that fits each screen, including 4K and portrait monitors.

**[Download the Windows installer](https://github.com/Vishalk1604/IdleFrame/releases/latest/download/IdleFrame-Setup.exe)** · [portable exe](https://github.com/Vishalk1604/IdleFrame/releases/latest/download/IdleFrame.exe) · **[Download for Linux x64](https://github.com/Vishalk1604/IdleFrame/releases/latest/download/idleframe-linux-x86_64.tar.gz)** · [Release notes and checksums](https://github.com/Vishalk1604/IdleFrame/releases/latest)

![IdleFrame Liquid2 live wallpaper with a clock, CPU and GPU graphs and memory usage over polished silver](docs/theme-liquid2.png)

[Quick start](#quick-start) · [Theme gallery](#theme-gallery) · [Multiple monitors](#multiple-monitors) · [FAQ](#faq) · [Setup guide](docs/guide.md) · [Build from source](#build-from-source)

## Quick start

### Windows 10 and 11

1. Run `IdleFrame-Setup.exe`. It installs for your account only (no administrator prompt), adds IdleFrame to the Start menu and to **Settings › Apps › Installed apps**, and can start it with Windows. Uninstall it from Installed apps like any other program; your settings are kept. Installing a newer version over it updates it in place. Prefer no installer? Save the portable `IdleFrame.exe` in a permanent folder and run it instead. Both are unsigned, so SmartScreen may show a warning. You can compare the file's [SHA-256 checksum](docs/guide.md#verify-a-download) with the release.
2. Click the IdleFrame tray icon and open **Wallpaper**. Scroll through the previews or choose a category. Select a theme to apply it immediately.
3. Adjust the widgets, clock, accent colour and temperature units. Enable **Start with Windows** if you want IdleFrame at sign-in.

Right-click the tray icon to switch themes, pause updates or quit. Quitting restores your usual wallpaper.

### Linux on X11

Extract the archive, then start IdleFrame with a theme of your choice.

```sh
tar -xzf idleframe-linux-x86_64.tar.gz
./idleframe --theme lunar
```

The Linux build runs against a virtual X server in CI. It still needs testing on a physical Linux desktop. Use the [Linux setup guide](docs/guide.md#linux-and-wayland) for autostart and Wayland wallpaper export.

## Theme gallery

Choose from **15 dark themes** across Liquid Metal, Cybersigilism, Minimal and Night Sky. Select any preview to see the larger layout with sample readings.

| [![Polished silver waves with a chrome clock and load graphs](assets/thumbs/liquid2.jpg)](docs/theme-liquid2.png)<br>**Liquid2** | [![A suspended droplet above concentric ripples and water-level meters](assets/thumbs/tide.jpg)](docs/theme-tide.png)<br>**Tide** | [![Folded silver waves with separate CPU and GPU traces](assets/thumbs/veil.jpg)](docs/theme-veil.png)<br>**Veil** |
|:---:|:---:|:---:|
| [![Gothic rose window surrounded by petal gauges](assets/thumbs/reliquary.jpg)](docs/theme-reliquary.png)<br>**Reliquary** | [![A winged silver crescent with suspended jewels](assets/thumbs/nocturne.jpg)](docs/theme-nocturne.png)<br>**Nocturne** | [![Mirrored chrome cybersigil framed by tapered gauges](assets/thumbs/vesper.jpg)](docs/theme-vesper.png)<br>**Vesper** |
| [![A clock inside a graphite eclipse with a dot calendar](assets/thumbs/axis.jpg)](docs/theme-axis.png)<br>**Axis** | [![Pleated black paper and a split digital clock](assets/thumbs/fold.jpg)](docs/theme-fold.png)<br>**Fold** | [![Ribbed sculpture, segmented meters and a monthly calendar](assets/thumbs/mono.jpg)](docs/theme-mono.png)<br>**Mono** |
| [![Shaded lunar craters, a moon phase chart and orbital gauges](assets/thumbs/lunar.jpg)](docs/theme-lunar.png)<br>**Lunar** | [![Northern lights reflected in a mountain lake](assets/thumbs/aurora.jpg)](docs/theme-aurora.png)<br>**Aurora** | [![System readings connected into constellations](assets/thumbs/starfield.jpg)](docs/theme-starfield.png)<br>**Starfield** |
| [![Dark molten chrome with narrow silver highlights](assets/thumbs/liquid.jpg)](docs/theme-liquid.png)<br>**Liquid** | [![Silver ribbons reflected in a black pool](assets/thumbs/mercury.jpg)](docs/theme-mercury.png)<br>**Mercury** | [![Mountain silhouettes and fine survey lines](assets/thumbs/ridge.jpg)](docs/theme-ridge.png)<br>**Ridge** |

The stats change shape with the artwork. **Lunar** pairs orbital gauges with a seven-day moon phase chart. **Mono** groups segmented meters beside a ribbed sculpture. **Reliquary** repeats its stained-glass geometry in the CPU and GPU dials.

[View the Windows theme picker](docs/settings.png) · [Use your own photos or find clean backgrounds](docs/guide.md#wallpaper-art-and-photos)

## Multiple monitors

IdleFrame keeps the clock on the primary monitor and distributes the other widgets across the available space. Portrait layouts leave room for the artwork above the stats. You can also [repeat widgets or assign them to specific monitors](docs/guide.md#widget-placement).

On Windows, save screen arrangements in the **Display** tab and switch from the tray. For example, keep both screens active for work and use just the high-refresh display for games. [Set up display modes](docs/guide.md#windows-display-modes).

## FAQ

### Is the wallpaper animated?

The clock, sensor values and graphs update live, usually once a second. The background stays still. On Windows you can enable smooth transitions and turn them off automatically on battery.

### How much CPU does IdleFrame use?

An earlier two-display test on a Ryzen 7 250 laptop measured 0.02–0.08% total CPU usage. Your results will vary by hardware, resolution and animation settings. IdleFrame is written in Rust and draws widgets in software. It reuses the background and redraws small regions when readings change. On Windows, **Pause when covered** skips drawing on screens hidden by a maximised app or fullscreen game. [Performance and power estimates](docs/guide.md#performance-and-power).

### Do I need an NVIDIA GPU?

No. The clock, CPU, RAM, disk and network widgets work independently. GPU readings currently require an NVIDIA driver with NVML. A sleeping laptop GPU may show no readings. [Check sensor support](docs/guide.md#sensor-support).

### Can I try a theme without changing my desktop?

Yes. This command saves a 4K BMP preview in the `preview` folder and leaves your saved theme alone. On Linux, replace `.\IdleFrame.exe` with `./idleframe`.

```powershell
.\IdleFrame.exe --theme liquid2 --snapshot preview --monitors 3840x2160
```

## Build from source

Install [Rust and Cargo](https://rustup.rs/), then run the following commands from the repository root.

```sh
cargo test --release --locked
cargo build --release --locked
```

Run `target\release\idleframe.exe` on Windows or `target/release/idleframe` on Linux. The artwork is embedded in the executable. [Regenerate theme artwork and previews](docs/guide.md#regenerate-the-artwork).

## Support and license

[Report a bug or request a feature](https://github.com/Vishalk1604/IdleFrame/issues). For display issues, include your OS, theme, monitor resolutions, scaling and orientation.

IdleFrame is released under the [MIT License](LICENSE).

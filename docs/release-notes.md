## 15 dark wallpapers for Windows and Linux

IdleFrame v0.8.3 starts faster. v0.8.2 added screen tint to display modes, v0.8.1 a Windows installer. v0.8.0 added a scrollable theme gallery, new ways to read your system stats and layouts designed for portrait monitors. On Windows, open **Wallpaper** from the tray and filter by Liquid Metal, Cybersigilism, Minimal or Night Sky.

![Liquid2 with a polished silver background and live CPU, GPU and memory widgets](https://raw.githubusercontent.com/Vishalk1604/IdleFrame/v0.8.0/docs/theme-liquid2.png)

### What changed

- **Liquid Metal** — Liquid2 brings out broad silver reflections while keeping deep black folds. Tide adds concentric ripples and Veil adds sweeping waves. The original Liquid is still available.
- **Cybersigilism** — Reliquary pairs a gothic rose window with petal gauges. Nocturne adds crescent wings and suspended jewels. Vesper frames a mirrored chrome sigil with tapered meters.
- **Minimal** — Axis puts the clock inside an eclipse. Fold splits the time across a diagonal. Mono gains a ribbed sculpture, segmented meters and a monthly calendar.
- **Night Sky** — Aurora reflects the northern lights in a lake. Lunar adds crater shadows, orbital gauges and a seven-day moon phase chart.
- **Display layouts** — Portrait screens reserve space above the stats for the artwork. The eight silver and chrome themes use 3840 × 3840 originals with a native 4K landscape crop.

[Browse all 15 themes](https://github.com/Vishalk1604/IdleFrame/tree/v0.8.0#theme-gallery) · [See the new gallery](https://github.com/Vishalk1604/IdleFrame/blob/v0.8.0/docs/settings.png) · [Compare changes since v0.7.1](https://github.com/Vishalk1604/IdleFrame/compare/v0.7.1...v0.8.0)

### New in v0.8.3: faster and lighter

- **The wallpaper appears first.** IdleFrame used to wait for the CPU and GPU sensors before drawing anything, which could take seconds after sign-in. The wallpaper and clock now go up straight away and the readings fill in when the sensors are ready.
- **Quicker theme changes.** The chrome details and Vesper's daily sigil are prepared once in the background and reused, instead of being ray traced on every redraw.
- **Calmer while gaming.** When a game changes display mode and the screens end up as they were, IdleFrame keeps its windows instead of rebuilding everything. Behind a full-screen window it also stops its animation and hover checks.

### New in v0.8.2: screen tint in display modes

Each display mode can now keep a screen tint: on or off, its colour and its strength. Switching modes changes the tint together with HDR, orientation and the rest. Turn off Windows' own *Screen tint* (Accessibility) and let your modes handle it: Windows can only switch that one by hand. [How display modes work](https://github.com/Vishalk1604/IdleFrame/blob/main/docs/guide.md#windows-display-modes)

### New in v0.8.1: a Windows installer

`IdleFrame-Setup.exe` installs IdleFrame for your account (no administrator prompt), adds it to the Start menu and to **Settings › Apps › Installed apps** with an uninstaller, and can start it with Windows. Running it over an existing copy updates it in place and keeps your settings.

### Download and update

- **Windows 10 and 11** — Download and run `IdleFrame-Setup.exe` from Assets. It closes a running IdleFrame and replaces it. Or use the portable `IdleFrame.exe`: quit the previous version from the tray before replacing it. Both are unsigned and may trigger SmartScreen.
- **Linux x86-64** — Extract `idleframe-linux-x86_64.tar.gz` and run `./idleframe` in X11. This build was tested on a virtual X server. For Wayland, see [wallpaper export](https://github.com/Vishalk1604/IdleFrame/blob/v0.8.0/docs/guide.md#linux-and-wayland).
- **Checksums** — Use `SHA256SUMS.txt` to [verify the download](https://github.com/Vishalk1604/IdleFrame/blob/v0.8.0/docs/guide.md#verify-a-download).

Existing settings are kept. Saved selections for Sigil, Thorn, Seraph and Nova now open Vesper.

[Earlier releases](https://github.com/Vishalk1604/IdleFrame/releases/tag/v0.7.1)

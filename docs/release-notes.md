## Download

* **Windows 10/11:** `IdleFrame.exe`. Run it, no installer. It is not code-signed, so SmartScreen
  may warn: *More info* > *Run anyway*.
* **Linux (X11):** `idleframe-linux-x86_64.tar.gz`. Compiled and render-tested in CI, not yet
  tried on a real desktop.

## What's new in 0.8.0

* Browse 15 themes in a scrollable gallery with category filters and real layout previews.
* **Liquid2** uses broader reflections on polished silver. **Tide** and **Veil** add
  concentric ripples and folded waves to the Liquid Metal collection.
* **Reliquary**, **Nocturne** and **Vesper** bring rose windows, crescent wings and
  mirrored chrome to Cybersigilism. The four retired designs now open Vesper.
* **Axis**, **Fold** and the revised **Mono** offer a graphite eclipse, pleated paper
  and a ribbed sculpture with distinct meters and calendars.
* **Aurora** adds northern lights over a mountain lake. **Lunar** now shades crater
  walls with the moon phase and includes a seven-day chart and orbital gauges.
* Portrait layouts reserve space above the stats for the artwork.

## 0.7.1

* **No more sideways ghost pointer after turning a screen.** Some GPU drivers leave the mouse on a
  screen that was just turned between portrait and landscape as if it still had the old shape.
  A display mode switch now turns that screen off and on again as part of the switch, and reloads
  the pointer. For when it happens anyway (after using Windows Settings, say), the tray menu has
  *Display mode › Reset screens*.
* **Switching stays.** No more 15-second "keep these settings?" countdown.

## 0.7.0

* **Display modes.** The settings window has a new *Display* tab (next to *Wallpaper*) that saves
  the ways you set up your screens and switches between them in one click: which screens are on,
  where they sit (drag to arrange; they snap edge to edge and keep their offset), orientation,
  resolution, refresh rate and HDR, offering only what each screen supports.
* **Tray shortcuts.** *Display mode* in the tray menu lists your saved modes and ticks the one in
  use.

## 0.6.1

* **Liquid is dark again.** Fewer, larger, smoother folds with deep blacks between them, still
  sharp everywhere.

## 0.6.0

* **Sigil, seraph and nova are redrawn for the whole screen.** Instead of one bright piece in the
  middle, each spreads ornate chrome over the full screen: gothic crosses with spines, beads,
  thorned rings and fleur or trefoil ends, small sigils, thorn vines and stars. Each theme has
  its own arrangement, and all of it is darker than before.
* **Script and etched angels.** Behind the chrome is a near-black page of faint handwriting shaped
  like Arabic calligraphy (drawn by IdleFrame, it spells nothing). Seraph and nova also have an
  angel by Gustave Doré etched into the dark: public-domain engravings from Wikimedia Commons.
* All of it is path traced on an RTX GPU and built in, as before; clean 3840 x 3840 copies are in
  `Pictures\IdleFrame`.

## 0.5.1

* **Liquid is sharp everywhere.** The sheet is re-rendered as a true mirror lit by narrow strip
  lights, without the wide flat swells that reflected the lights as soft, out-of-focus patches.

## 0.5.0

* **Path-traced art.** The chrome pieces (sigil, seraph, nova, thorn) and both liquid themes are now
  rendered in Blender Cycles on an RTX GPU with OptiX: hundreds of samples a pixel, denoised, so
  edges are clean and there is no noise. The chrome pieces are exact 3D meshes where branches flow
  into each other with small rounded fillets.
* **New liquid art.** *Liquid* is a dark sheet of molten silver with deep folds; *mercury* is silver
  ribbons and drops standing in still black liquid.
* **No ray tracing on your PC.** The art is built into the program, so a theme only scales its
  pictures to the screen. Switching themes takes a fraction of a second instead of up to 25 seconds.
* **Use the art anywhere.** Clean, full-quality copies, with nothing darkened or blurred, are saved to
  `Pictures\IdleFrame` (transparent PNGs for the chrome, 3840 x 3840 JPEGs for the liquid plates).
  *Theme art* in the settings window opens the folder.

## 0.4.2

* Fixed: switching to a chrome or liquid theme could freeze the app (and look like a crash)
  while its art rendered. Rendering now runs in the background at idle priority; the old
  wallpaper stays up until the new one is ready.
* Smoother renders: 16 to 48 samples per pixel on a soft tent filter, so edges are clean and
  highlights don't sparkle.
* The renderer is several times faster, and the settings window's previews open quickly.

## 0.4.1

* The chrome themes are now ray traced: real 3D silver tubes with smooth antialiased edges,
  rounded joins where branches meet, Fresnel reflections, ambient occlusion and studio lighting.
* New **liquid** theme: a full-screen sheet of dark molten silver, deep black in the folds and
  glossy on the crests. The surface goes still and dark behind the stats.
* New **mercury** theme: silver ribbons and droplets on deep black, standing in a rippled black
  pool that mirrors them, with the stats in a row on the pool.
* Ray-traced scenes render once on all CPU cores and are cached, so later starts are instant.
* The settings window shows the ten themes in two rows of five.

## 0.3.0

* The cybersigilism themes are now real chrome: shaded 3D silver with reflections, highlights,
  glints and a soft glow, and bolder mirrored designs.
* Every theme lays out its stats differently: loose text with survey lines (ridge), a rail
  column with bearing rays (lunar), a constellation (starfield), a bento block (mono), and
  mirrored chrome columns with a centred chrome clock (sigil, thorn, seraph, nova).
* New *SELF* row: IdleFrame's own estimated power draw and its lifetime energy use.
* Theme previews in the settings window show each layout.

## 0.2.0

* Settings window: start with Windows, theme previews, accent colour, widget size and position,
  12/24-hour clock, °C/°F, animation and more.
* Eight themes, including four cybersigilism ones: sigil, thorn, seraph and nova.
* Sharp-edged widgets with diamond load gauges, hover highlight and smooth value changes.
* App icon, tray menu, pause, and a single self-contained exe.

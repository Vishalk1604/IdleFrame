//! Reading and switching the Windows display layout (the CCD API, as the
//! Settings app uses): which screens are on, where, which way round, at what
//! resolution and refresh rate, and HDR.

use crate::display::{Known, Output, Profile};
use super::windows::wide;
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;

const MODE_IDX_INVALID: u32 = 0xffff_ffff;
const PATH_ACTIVE: u32 = 1;

fn utf16(s: &[u16]) -> String {
    let n = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..n])
}

unsafe fn query(flags: u32) -> Option<(Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>)> {
    for _ in 0..4 {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(flags, &mut np, &mut nm) != 0 {
            return None;
        }
        let mut paths = vec![std::mem::zeroed::<DISPLAYCONFIG_PATH_INFO>(); np as usize];
        let mut modes = vec![std::mem::zeroed::<DISPLAYCONFIG_MODE_INFO>(); nm as usize];
        let r = QueryDisplayConfig(flags, &mut np, paths.as_mut_ptr(), &mut nm, modes.as_mut_ptr(), std::ptr::null_mut());
        if r == ERROR_INSUFFICIENT_BUFFER {
            continue; // the layout changed between the two calls
        }
        if r != 0 {
            return None;
        }
        paths.truncate(np as usize);
        modes.truncate(nm as usize);
        return Some((paths, modes));
    }
    None
}

fn header(t: i32, size: usize, adapter: LUID, id: u32) -> DISPLAYCONFIG_DEVICE_INFO_HEADER {
    DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: t, size: size as u32, adapterId: adapter, id }
}

/// The monitor on a target: (device path, friendly name).
unsafe fn target_name(adapter: LUID, id: u32) -> Option<(String, String)> {
    let mut n: DISPLAYCONFIG_TARGET_DEVICE_NAME = std::mem::zeroed();
    n.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, std::mem::size_of_val(&n), adapter, id);
    if DisplayConfigGetDeviceInfo(&mut n.header) != 0 {
        return None;
    }
    let key = utf16(&n.monitorDevicePath);
    if key.is_empty() {
        return None;
    }
    let mut name = utf16(&n.monitorFriendlyDeviceName);
    if name.is_empty() {
        name = if n.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL { "Built-in display".into() } else { "Display".into() };
    }
    Some((key, name))
}

/// The GDI name (\\.\DISPLAY1) of a source.
unsafe fn source_name(adapter: LUID, id: u32) -> Option<String> {
    let mut n: DISPLAYCONFIG_SOURCE_DEVICE_NAME = std::mem::zeroed();
    n.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, std::mem::size_of_val(&n), adapter, id);
    if DisplayConfigGetDeviceInfo(&mut n.header) != 0 {
        return None;
    }
    Some(utf16(&n.viewGdiDeviceName))
}

/// (HDR supported, HDR on).
unsafe fn hdr_state(adapter: LUID, id: u32) -> (bool, bool) {
    let mut c: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO = std::mem::zeroed();
    c.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, std::mem::size_of_val(&c), adapter, id);
    if DisplayConfigGetDeviceInfo(&mut c.header) != 0 {
        return (false, false);
    }
    let v = c.Anonymous.value;
    // supported, enabled, wide colour enforced (SDR panels with auto colour
    // management say "supported" with this set: that is not HDR)
    let supported = v & 1 != 0 && v & 4 == 0;
    (supported, supported && v & 2 != 0)
}

unsafe fn set_hdr(adapter: LUID, id: u32, on: bool) -> bool {
    let mut c: DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE = std::mem::zeroed();
    c.header = header(DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, std::mem::size_of_val(&c), adapter, id);
    c.Anonymous.value = on as u32;
    DisplayConfigSetDeviceInfo(&c.header) == 0
}

/// Every resolution and refresh rate a screen offers, as it is driven
/// (before rotation): (width, height, millihertz).
unsafe fn modes_of(gdi: &str, rotated: bool) -> Vec<(u32, u32, u32)> {
    let name = wide(gdi);
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        let mut dm: DEVMODEW = std::mem::zeroed();
        dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(name.as_ptr(), i, &mut dm) == 0 {
            break;
        }
        i += 1;
        if dm.dmBitsPerPel != 32 {
            continue;
        }
        let (mut w, mut h) = (dm.dmPelsWidth, dm.dmPelsHeight);
        if rotated {
            std::mem::swap(&mut w, &mut h);
        }
        let m = (w, h, dm.dmDisplayFrequency * 1000);
        if !out.contains(&m) {
            out.push(m);
        }
    }
    out.sort_by(|a, b| (b.0 * b.1, b.2).cmp(&(a.0 * a.1, a.2)));
    out
}

fn rotation_deg(r: i32) -> u32 {
    match r {
        DISPLAYCONFIG_ROTATION_ROTATE90 => 90,
        DISPLAYCONFIG_ROTATION_ROTATE180 => 180,
        DISPLAYCONFIG_ROTATION_ROTATE270 => 270,
        _ => 0,
    }
}

fn rotation_ccd(deg: u32) -> i32 {
    match deg {
        90 => DISPLAYCONFIG_ROTATION_ROTATE90,
        180 => DISPLAYCONFIG_ROTATION_ROTATE180,
        270 => DISPLAYCONFIG_ROTATION_ROTATE270,
        _ => DISPLAYCONFIG_ROTATION_IDENTITY,
    }
}

/// The layout right now, as a mode (with connected screens that are off
/// listed as disabled), and what each screen that is on can do.
pub fn current() -> Option<(Profile, Vec<Known>)> {
    unsafe {
        let (paths, modes) = query(QDC_ONLY_ACTIVE_PATHS)?;
        let mut outs: Vec<Output> = Vec::new();
        let mut known = Vec::new();
        for p in &paths {
            let t = &p.targetInfo;
            let Some((key, name)) = target_name(t.adapterId, t.id) else { continue };
            if outs.iter().any(|o| o.key == key) {
                continue; // a duplicated (cloned) screen: keep the first
            }
            let si = p.sourceInfo.Anonymous.modeInfoIdx;
            let Some(sm) = modes.get(si as usize).filter(|m| m.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE) else { continue };
            let sm = sm.Anonymous.sourceMode;
            let rotation = rotation_deg(t.rotation);
            let rotated = rotation % 180 == 90;
            // the source mode is the size before rotation
            let (w, h) = (sm.width, sm.height);
            let hz = if t.refreshRate.Denominator > 0 { t.refreshRate.Numerator as f32 / t.refreshRate.Denominator as f32 } else { 60.0 };
            let (hdr_ok, hdr_on) = hdr_state(t.adapterId, t.id);
            let primary = sm.position.x == 0 && sm.position.y == 0;
            outs.push(Output { key: key.clone(), name: name.clone(), enabled: true, primary, x: sm.position.x, y: sm.position.y, width: w, height: h, rotation, hz: (hz * 100.0).round() / 100.0, hdr: hdr_on });
            let ms = source_name(p.sourceInfo.adapterId, p.sourceInfo.id).map(|g| modes_of(&g, rotated)).unwrap_or_default();
            known.push(Known { key, name, modes: ms, hdr: hdr_ok });
        }
        // connected screens that are off
        if let Some((all, _)) = query(QDC_ALL_PATHS) {
            for p in &all {
                let t = &p.targetInfo;
                if t.targetAvailable == 0 {
                    continue;
                }
                let Some((key, name)) = target_name(t.adapterId, t.id) else { continue };
                if outs.iter().any(|o| o.key == key) {
                    continue;
                }
                outs.push(Output { key, name, enabled: false, primary: false, x: 0, y: 0, width: 1920, height: 1080, rotation: 0, hz: 60.0, hdr: false });
            }
        }
        Some((Profile { name: "Current".into(), tint: crate::display::Displays::load().active_tint, outputs: outs }, known))
    }
}

/// Switch to a saved mode. Screens in it that aren't connected are skipped.
pub fn apply(p: &Profile) -> Result<(), String> {
    let r = set(p, false);
    // the mode's tint, or none
    if !super::tint::apply(p.tint) && p.tint.is_some() {
        return r.and(Err("Windows refused the screen tint".into()));
    }
    r
}

/// Whether Windows would accept a mode, without switching to it.
pub fn check(p: &Profile) -> Result<(), String> {
    set(p, true)
}

/// Windows (with some GPU drivers, through Settings too) can leave the mouse
/// on a screen that was just turned from portrait to landscape or back as if
/// it still had the old shape: the pointer drawn sideways and clicks landing
/// where the old screen would be. A screen that is switched off and on again
/// comes back fresh, so a screen whose orientation changes is first taken
/// out of the layout for a moment, then put back the new way round; and the
/// pointer is reloaded at the end.
fn set(p: &Profile, dry: bool) -> Result<(), String> {
    if dry {
        return set_once(p, true);
    }
    if let Some((before, _)) = current() {
        let turned: Vec<&str> = p
            .outputs
            .iter()
            .filter(|o| o.enabled)
            .filter(|o| before.outputs.iter().any(|b| b.enabled && b.key == o.key && b.rotation != o.rotation))
            .map(|o| o.key.as_str())
            .collect();
        if !turned.is_empty() {
            let mut step = before.clone();
            for o in step.outputs.iter_mut() {
                if turned.contains(&o.key.as_str()) {
                    o.enabled = false;
                    o.primary = false;
                }
            }
            if step.outputs.iter().any(|o| o.enabled) {
                let _ = set_once(&step, false);
                std::thread::sleep(std::time::Duration::from_millis(600));
            }
        }
    }
    let r = set_once(p, false);
    unsafe { refresh_pointer() };
    r
}

/// Reload the pointer and put it on the main screen, so it is drawn and
/// placed for the screens as they are now.
unsafe fn refresh_pointer() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ClipCursor, SetCursorPos, SystemParametersInfoW, SPI_SETCURSORS};
    ClipCursor(std::ptr::null());
    SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0);
    let (w, h) = (
        windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSCREEN),
        windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CYSCREEN),
    );
    SetCursorPos(w / 2, h / 2);
}

/// Fix a stuck pointer in place: turn every screen but the main one off and
/// on again in the layout they are in now, then reload the pointer.
pub fn reset() -> Result<(), String> {
    let (now, _) = current().ok_or("couldn't read the display layout")?;
    let mut step = now.clone();
    let mut any = false;
    for o in step.outputs.iter_mut() {
        if o.enabled && !o.primary {
            o.enabled = false;
            any = true;
        }
    }
    if any {
        set_once(&step, false)?;
        std::thread::sleep(std::time::Duration::from_millis(600));
    }
    let r = set_once(&now, false);
    unsafe { refresh_pointer() };
    r
}

fn set_once(p: &Profile, dry: bool) -> Result<(), String> {
    let mut p = p.clone();
    crate::display::normalize(&mut p);
    let on: Vec<&Output> = p.outputs.iter().filter(|o| o.enabled).collect();
    if on.is_empty() {
        return Err("a mode needs at least one screen on".into());
    }
    unsafe {
        let (all, _) = query(QDC_ALL_PATHS).ok_or("couldn't read the display layout")?;
        // where each connected monitor can be driven from
        let named: Vec<(usize, String)> = all
            .iter()
            .enumerate()
            .filter(|(_, p)| p.targetInfo.targetAvailable != 0)
            .filter_map(|(i, p)| target_name(p.targetInfo.adapterId, p.targetInfo.id).map(|(k, _)| (i, k)))
            .collect();
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = Vec::new();
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = Vec::new();
        let mut used_sources: Vec<(i32, u32, u32)> = Vec::new();
        let mut used_targets: Vec<(i32, u32, u32)> = Vec::new();
        let mut skipped = Vec::new();
        for o in &on {
            // a path to this monitor from a source not used yet; prefer the
            // one Windows has active now
            let mut best: Option<usize> = None;
            for (i, k) in &named {
                if *k != o.key {
                    continue;
                }
                let s = &all[*i].sourceInfo;
                let t = &all[*i].targetInfo;
                if used_sources.contains(&(s.adapterId.HighPart, s.adapterId.LowPart, s.id)) || used_targets.contains(&(t.adapterId.HighPart, t.adapterId.LowPart, t.id)) {
                    continue;
                }
                if best.is_none() || all[*i].flags & PATH_ACTIVE != 0 {
                    best = Some(*i);
                }
            }
            let Some(i) = best else {
                skipped.push(o.name.clone());
                continue;
            };
            let mut path = all[i];
            let s = path.sourceInfo;
            let t = path.targetInfo;
            used_sources.push((s.adapterId.HighPart, s.adapterId.LowPart, s.id));
            used_targets.push((t.adapterId.HighPart, t.adapterId.LowPart, t.id));
            let mut m: DISPLAYCONFIG_MODE_INFO = std::mem::zeroed();
            m.infoType = DISPLAYCONFIG_MODE_INFO_TYPE_SOURCE;
            m.id = s.id;
            m.adapterId = s.adapterId;
            m.Anonymous.sourceMode = DISPLAYCONFIG_SOURCE_MODE { width: o.width, height: o.height, pixelFormat: DISPLAYCONFIG_PIXELFORMAT_32BPP, position: POINTL { x: o.x, y: o.y } };
            path.sourceInfo.Anonymous.modeInfoIdx = modes.len() as u32;
            modes.push(m);
            path.targetInfo.Anonymous.modeInfoIdx = MODE_IDX_INVALID;
            path.targetInfo.rotation = rotation_ccd(o.rotation);
            path.targetInfo.scaling = DISPLAYCONFIG_SCALING_PREFERRED;
            path.targetInfo.refreshRate = DISPLAYCONFIG_RATIONAL { Numerator: (o.hz * 1000.0).round() as u32, Denominator: 1000 };
            path.targetInfo.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE;
            path.flags = PATH_ACTIVE;
            paths.push(path);
        }
        if paths.is_empty() {
            return Err(format!("none of its screens are connected ({})", skipped.join(", ")));
        }
        let flags = if dry { SDC_VALIDATE | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES } else { SDC_APPLY | SDC_USE_SUPPLIED_DISPLAY_CONFIG | SDC_ALLOW_CHANGES | SDC_SAVE_TO_DATABASE };
        let r = SetDisplayConfig(paths.len() as u32, paths.as_ptr(), modes.len() as u32, modes.as_ptr(), flags);
        if r != 0 {
            return Err(format!("Windows refused the layout (error {r})"));
        }
        if dry {
            return Ok(());
        }
        // exact resolution and refresh rate, then HDR, on what is now active
        fine_tune(&p);
        if skipped.is_empty() {
            Ok(())
        } else {
            Err(format!("not connected, left out: {}", skipped.join(", ")))
        }
    }
}

/// After the layout is set: make each screen's resolution and refresh rate
/// exactly what the mode asks (Windows picks its own when it has to choose),
/// and switch HDR.
unsafe fn fine_tune(p: &Profile) {
    let Some((paths, modes)) = query(QDC_ONLY_ACTIVE_PATHS) else { return };
    let mut changed = false;
    for path in &paths {
        let t = &path.targetInfo;
        let Some((key, _)) = target_name(t.adapterId, t.id) else { continue };
        let Some(o) = p.outputs.iter().find(|o| o.enabled && o.key == key) else { continue };
        let hz = if t.refreshRate.Denominator > 0 { t.refreshRate.Numerator as f32 / t.refreshRate.Denominator as f32 } else { 0.0 };
        let si = path.sourceInfo.Anonymous.modeInfoIdx as usize;
        let size_ok = modes.get(si).is_some_and(|m| {
            let sm = m.Anonymous.sourceMode;
            sm.width == o.width && sm.height == o.height
        });
        if !size_ok || (hz - o.hz).abs() >= 0.6 {
            if let Some(gdi) = source_name(path.sourceInfo.adapterId, path.sourceInfo.id) {
                let name = wide(&gdi);
                let mut dm: DEVMODEW = std::mem::zeroed();
                dm.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
                let (dw, dh) = o.size();
                dm.dmPelsWidth = dw as u32;
                dm.dmPelsHeight = dh as u32;
                dm.dmDisplayFrequency = o.hz.round() as u32;
                dm.dmBitsPerPel = 32;
                dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_BITSPERPEL;
                if ChangeDisplaySettingsExW(name.as_ptr(), &dm, std::ptr::null_mut(), CDS_UPDATEREGISTRY | CDS_NORESET, std::ptr::null()) == DISP_CHANGE_SUCCESSFUL {
                    changed = true;
                }
            }
        }
    }
    if changed {
        ChangeDisplaySettingsExW(std::ptr::null(), std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null());
    }
    // HDR last: it needs the screen to be on
    let Some((paths, _)) = query(QDC_ONLY_ACTIVE_PATHS) else { return };
    for path in &paths {
        let t = &path.targetInfo;
        let Some((key, _)) = target_name(t.adapterId, t.id) else { continue };
        let Some(o) = p.outputs.iter().find(|o| o.enabled && o.key == key) else { continue };
        let (ok, on) = hdr_state(t.adapterId, t.id);
        if ok && on != o.hdr {
            set_hdr(t.adapterId, t.id, o.hdr);
        }
    }
}


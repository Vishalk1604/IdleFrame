//! The path-traced art. It is rendered offline in Blender Cycles on an RTX
//! GPU (see `art-src/`) and built into the program, so nothing is ray traced
//! on the user's machine: a theme only scales its pictures to the screen.
//!
//! Clean, full-quality copies are also written to Pictures\IdleFrame for
//! use anywhere else; the wallpaper's darkening behind the stats is added
//! only when it draws.

use crate::canvas::Canvas;
use crate::rt::{self, Layer};
use image::imageops::FilterType;
use image::{RgbImage, RgbaImage};

macro_rules! art {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../assets/art/", $name)) as &[u8])
    };
}

pub const FILES: [(&str, &[u8]); 7] = [
    art!("sigil.jpg"),
    art!("seraph.jpg"),
    art!("nova.jpg"),
    art!("thorn-left.png"),
    art!("thorn-right.png"),
    art!("liquid.jpg"),
    art!("mercury.jpg"),
];

fn bytes(name: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|f| f.0 == name).map(|f| f.1)
}

/// Where the clean copies go.
pub fn folder() -> std::path::PathBuf {
    #[cfg(windows)]
    if let Some(p) = known_pictures() {
        return p.join("IdleFrame");
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(std::path::PathBuf::from).unwrap_or_else(|| ".".into());
    home.join("Pictures").join("IdleFrame")
}

/// The user's real Pictures folder (it may have been moved, e.g. to OneDrive).
#[cfg(windows)]
fn known_pictures() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};
    let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
    unsafe {
        if SHGetKnownFolderPath(&FOLDERID_Pictures, 0, std::ptr::null_mut(), &mut p) != 0 || p.is_null() {
            return None;
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        windows_sys::Win32::System::Com::CoTaskMemFree(p as _);
        Some(s.into())
    }
}

/// Write the clean copies, once (skips files already there).
pub fn export_clean() {
    let dir = folder();
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    for (name, data) in FILES {
        let p = dir.join(name);
        // write it if missing or from an older version of the art
        if std::fs::metadata(&p).map(|m| m.len() != data.len() as u64).unwrap_or(true) {
            let _ = std::fs::write(p, data);
        }
    }
    let readme = dir.join("README.txt");
    {
        let _ = std::fs::write(
            readme,
            "IdleFrame's theme art, path traced in Blender Cycles. Full quality, nothing blurred or\r\n\
             darkened: sigil, seraph, nova, liquid and mercury are 3840 x 3840 pictures (a screen shows\r\n\
             the middle of them); the thorn vines are PNGs with transparent backgrounds.\r\n\r\n\
             The etched angels behind seraph and nova are engravings by Gustave Dore (public domain,\r\n\
             from Wikimedia Commons): Paradiso, Canto 31 and an illustration for Paradise Lost.\r\n",
        );
    }
}

/// A chrome piece drawn into `rect` (x, y, w, h in screen pixels), with a
/// soft drop shadow and a glow around its brightest highlights.
pub fn piece(cv: &mut Canvas, name: &str, rect: (f32, f32, f32, f32), glints: usize, seed: u64) {
    let Some(data) = bytes(name) else { return };
    let Ok(img) = image::load_from_memory(data) else { return };
    let img: RgbaImage = img.to_rgba8();
    let (w, h) = (rect.2.round().max(1.0) as u32, rect.3.round().max(1.0) as u32);
    let img = image::imageops::resize(&img, w, h, if crate::rt::samples(16) < 16 { FilterType::Triangle } else { FilterType::Lanczos3 });
    let (x0, y0) = (rect.0.round() as i32, rect.1.round() as i32);
    // room around it for the shadow and glow
    let size = rect.2.max(rect.3);
    let m = (size * 0.06).clamp(6.0, 90.0) as i32;
    let (lw, lh) = (w as usize + 2 * m as usize, h as usize + 2 * m as usize);
    let mut col = vec![0u32; lw * lh];
    let mut cov = vec![0.0f32; lw * lh];
    let mut hot = vec![0.0f32; lw * lh];
    for (x, y, p) in img.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        let i = (y as usize + m as usize) * lw + x as usize + m as usize;
        col[i] = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
        cov[i] = a;
        let lum = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.0;
        hot[i] = ((lum - 0.82) * 6.0).max(0.0) * a;
    }
    let layer = Layer { x0: x0 - m, y0: y0 - m, w: lw, h: lh, col, cov, hot };
    rt::composite(cv, &layer, size, 0.7, 0.5, glints, seed);
}

/// A liquid plate over the whole canvas: the middle of the square picture,
/// cut to the screen's shape.
pub fn plate(cv: &mut Canvas, name: &str) {
    let Some(data) = bytes(name) else { return };
    let Ok(img) = image::load_from_memory(data) else { return };
    let img: RgbImage = img.to_rgb8();
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let (cw, ch) = (cv.w as f32, cv.h as f32);
    let k = (iw / cw).min(ih / ch);
    let (sw, sh) = ((cw * k).round() as u32, (ch * k).round() as u32);
    let (sx, sy) = (((iw as u32) - sw) / 2, ((ih as u32) - sh) / 2);
    let crop = image::imageops::crop_imm(&img, sx, sy, sw, sh).to_image();
    let filter = if crate::rt::samples(16) < 16 { FilterType::Triangle } else { FilterType::Lanczos3 };
    let out = image::imageops::resize(&crop, cv.w as u32, cv.h as u32, filter);
    for (i, p) in out.pixels().enumerate() {
        cv.px[i] = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
    }
}

/// The wallpaper's own touch on a plate: it settles into darkness behind
/// the stats so they read cleanly.
pub fn calm(cv: &mut Canvas, l: &crate::layout::MonitorLayout, depth: f32) {
    let pad = 10.0 * l.u;
    let feather = 150.0 * l.u;
    let rects: Vec<_> = l.widgets.iter().map(|(_, r)| *r).collect();
    let w = cv.w as usize;
    let px = &mut cv.px;
    rt::par_rows(px, w, |row0, rows| {
        for (j, row) in rows.chunks_mut(w).enumerate() {
            let y = (row0 + j) as f32;
            for (i, p) in row.iter_mut().enumerate() {
                let x = i as f32;
                let mut m = 1.0f32;
                for r in &rects {
                    let dx = (r.x as f32 - x).max(x - r.right() as f32).max(0.0);
                    let dy = (r.y as f32 - y).max(y - r.bottom() as f32).max(0.0);
                    m = m.min(rt::smooth(-pad, pad + feather, dx.hypot(dy)));
                }
                if m < 1.0 {
                    let k = 1.0 - depth * (1.0 - m);
                    let c = |v: u32| ((v as f32) * k) as u32;
                    *p = c(*p >> 16 & 255) << 16 | c(*p >> 8 & 255) << 8 | c(*p & 255);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn art_decodes() {
        for (name, data) in super::FILES {
            let img = image::load_from_memory(data).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(img.width() >= 1000 && img.height() >= 1000, "{name}");
        }
        assert!(super::folder().ends_with("IdleFrame"));
        println!("{}", super::folder().display());
    }
}

//! Full-resolution offline artwork. Only the wallpaper copy is darkened
//! under the stats. The clean originals are also available in Pictures.

use crate::canvas::Canvas;
use crate::rt;
use image::imageops::FilterType;
use image::RgbImage;

macro_rules! art {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../assets/art/", $name)) as &[u8])
    };
}

pub const FILES: [(&str, &[u8]); 8] = [
    art!("liquid2.jpg"),
    art!("reliquary.jpg"),
    art!("nocturne.jpg"),
    art!("tide.jpg"),
    art!("veil.jpg"),
    art!("vesper.jpg"),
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
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| ".".into());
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
    let text = "IdleFrame theme art, 3840 x 3840. Liquid, Liquid2 and Mercury were rendered in Blender Cycles.\r\n\
             Tide, Veil, Vesper, Reliquary and Nocturne were rendered in Rust. These originals contain no widgets.\r\n";
    if std::fs::read_to_string(&readme).map_or(true, |t| t != text) {
        let _ = std::fs::write(readme, text);
    }
}

/// A liquid plate over the whole canvas: the middle of the square picture,
/// cut to the screen's shape.
pub fn plate(cv: &mut Canvas, name: &str, focus: Option<f32>) {
    let Some(data) = bytes(name) else { return };
    let Ok(img) = image::load_from_memory(data) else { return };
    let img: RgbImage = img.into_rgb8();
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let (cw, ch) = (cv.w as f32, cv.h as f32);
    // In portrait frame the subject above the panel rows. Fade the
    // remaining lower edge of the square into the black canvas.
    let height = focus.map_or(ch, |free| (free * 1.65).min(cw * 1.55).max(cw));
    let shift = focus.map_or(0, |free| ((free - height) * 0.5).round() as i32);
    let k = (iw / cw).min(ih / height);
    let (sw, sh) = ((cw * k).round() as u32, (height * k).round() as u32);
    let (sx, sy) = (((iw as u32) - sw) / 2, ((ih as u32) - sh) / 2);
    let crop = image::imageops::crop_imm(&img, sx, sy, sw, sh).to_image();
    let filter = FilterType::Lanczos3;
    let out = image::imageops::resize(&crop, cv.w as u32, height.round() as u32, filter);
    for (y, row) in out.rows().enumerate() {
        let dest = y as i32 + shift;
        if dest < 0 || dest >= cv.h {
            continue;
        }
        let a = if focus.is_some() {
            let t = y as f32 / height;
            (255. * rt::smooth(0., 0.15, t) * rt::smooth(0., 0.15, 1. - t)) as u32
        } else {
            255
        };
        for (x, p) in row.enumerate() {
            let col = (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32;
            cv.px[dest as usize * cv.w as usize + x] = crate::canvas::mix(0, col, a);
        }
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
            assert!(img.width() >= 3840 && img.height() >= 3840, "{name}");
        }
        assert!(super::folder().ends_with("IdleFrame"));
        println!("{}", super::folder().display());
    }
}

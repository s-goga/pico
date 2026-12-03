//! Windows/Linux tray icon: the single-colour glyph from `branding/tray.svg`
//! (rendered at each tray size by `task icons`), tinted white or black to suit
//! the taskbar, the way macOS tints its menu bar template image.
//! (The full-colour app tile vanished on dark taskbars and blurred when scaled.)
#![cfg_attr(target_os = "macos", allow(dead_code))]

use tauri::image::Image;

/// Glyphs by pixel size, ascending (see TRAY_SIZES in scripts/icons.mjs).
const GLYPHS: [(u32, &[u8]); 7] = [
    (16, include_bytes!("../icons/tray/16.png")),
    (20, include_bytes!("../icons/tray/20.png")),
    (22, include_bytes!("../icons/tray/22.png")),
    (24, include_bytes!("../icons/tray/24.png")),
    (32, include_bytes!("../icons/tray/32.png")),
    (40, include_bytes!("../icons/tray/40.png")),
    (48, include_bytes!("../icons/tray/48.png")),
];

/// Tray slot in physical pixels: Windows draws 16 px x display scaling
/// (SM_CXSMICON); Linux panels are typically 22 px.
fn slot(scale: f64, windows: bool) -> u32 {
    let base = if windows { 16.0 } else { 22.0 };
    (base * scale.max(1.0)).round() as u32
}

/// The smallest glyph that covers the slot: exact sizes stay pixel-sharp,
/// others are only ever scaled down.
fn pick(px: u32) -> &'static [u8] {
    GLYPHS
        .iter()
        .find(|(s, _)| *s >= px)
        .unwrap_or(&GLYPHS[GLYPHS.len() - 1])
        .1
}

/// Keeps the glyph's alpha, sets every pixel to white (dark taskbar) or black.
fn tint(img: &Image<'_>, light_taskbar: bool) -> Image<'static> {
    let c = if light_taskbar { 0 } else { 255 };
    let mut rgba = img.rgba().to_vec();
    for p in rgba.chunks_exact_mut(4) {
        p[..3].fill(c);
    }
    Image::new_owned(rgba, img.width(), img.height())
}

/// Tray icon for a display with this scale factor.
pub fn image(scale: f64) -> tauri::Result<Image<'static>> {
    let img = Image::from_bytes(pick(slot(scale, cfg!(windows))))?;
    Ok(tint(&img, light_taskbar()))
}

/// Windows: the taskbar follows "Choose your default Windows mode", stored as
/// `SystemUsesLightTheme` (1 = light). Read via reg.exe to avoid a dependency.
#[cfg(windows)]
fn light_taskbar() -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "SystemUsesLightTheme",
        ])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()
        .is_some_and(|o| reg_dword_is_one(&String::from_utf8_lossy(&o.stdout)))
}

/// Linux panels are dark in nearly every desktop's default theme.
#[cfg(not(windows))]
fn light_taskbar() -> bool {
    false
}

/// `    SystemUsesLightTheme    REG_DWORD    0x1` -> true.
#[cfg_attr(not(windows), allow(dead_code))]
fn reg_dword_is_one(out: &str) -> bool {
    out.lines()
        .find(|l| l.contains("SystemUsesLightTheme"))
        .and_then(|l| l.split_whitespace().last())
        .is_some_and(|v| v == "0x1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_have_their_declared_size_and_a_shape() {
        for (size, bytes) in GLYPHS {
            let img = Image::from_bytes(bytes).unwrap();
            assert_eq!((img.width(), img.height()), (size, size));
            let opaque = img.rgba().chunks_exact(4).filter(|p| p[3] > 128).count();
            assert!(
                opaque > (size * size / 8) as usize,
                "{size}px glyph is nearly empty"
            );
        }
    }

    #[test]
    fn picks_exact_or_next_larger_size() {
        assert_eq!(slot(1.0, true), 16);
        assert_eq!(slot(1.25, true), 20);
        assert_eq!(slot(1.5, true), 24);
        assert_eq!(slot(2.0, true), 32);
        assert_eq!(slot(1.0, false), 22);
        let size = |px| Image::from_bytes(pick(px)).unwrap().width();
        assert_eq!(size(16), 16);
        assert_eq!(size(28), 32);
        assert_eq!(size(72), 48);
    }

    #[test]
    fn tints_keep_alpha() {
        let src = Image::new_owned(vec![10, 20, 30, 200, 0, 0, 0, 0], 2, 1);
        assert_eq!(
            tint(&src, false).rgba(),
            &[255, 255, 255, 200, 255, 255, 255, 0]
        );
        assert_eq!(tint(&src, true).rgba(), &[0, 0, 0, 200, 0, 0, 0, 0]);
    }

    #[test]
    fn reads_reg_output() {
        let out = "\r\nHKEY_CURRENT_USER\\Software\\...\\Personalize\r\n    SystemUsesLightTheme    REG_DWORD    0x1\r\n\r\n";
        assert!(reg_dword_is_one(out));
        assert!(!reg_dword_is_one(&out.replace("0x1", "0x0")));
        assert!(!reg_dword_is_one(""));
    }
}

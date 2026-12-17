use crate::store::Item;
use gpui_kit::RenderImage;
use image::{RgbaImage, imageops};
use std::path::{Path, PathBuf};
use windows::{
    Win32::{Foundation::SIZE, Graphics::Gdi::*, System::Com::*, UI::Shell::*},
    core::HSTRING,
};

#[derive(Hash, PartialEq, Eq, Clone, Debug)]
pub enum Key {
    Document(String),
    File(PathBuf),
}
impl Key {
    pub fn for_item(item: &Item) -> Self {
        // Keep per-file identity for folders, shortcuts, executables, icons,
        // and unknown shell handlers. Ordinary documents share one texture.
        if !item.dir
            && let Some(ext) = item.path.extension().and_then(|v| v.to_str())
        {
            let ext = ext.to_ascii_lowercase();
            if matches!(
                ext.as_str(),
                "txt"
                    | "md"
                    | "pdf"
                    | "doc"
                    | "docx"
                    | "xlsx"
                    | "xls"
                    | "ppt"
                    | "pptx"
                    | "csv"
                    | "json"
                    | "log"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "gif"
                    | "webp"
                    | "mp3"
                    | "mp4"
                    | "zip"
                    | "7z"
                    | "rar"
            ) {
                return Self::Document(ext);
            }
        }
        Self::File(item.path.clone())
    }
}

pub fn physical_size(logical: u8, scale: f32) -> u32 {
    (logical as f32 * scale).round().clamp(16., 192.) as u32
}

pub fn load(path: &Path, size: u32) -> Option<RenderImage> {
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok() };
    let source = shell_bitmap(path, size);
    if com {
        unsafe { CoUninitialize() }
    }
    let pixels = prepare(source?, size);
    Some(RenderImage::new([image::Frame::new(pixels)]))
}

fn shell_bitmap(path: &Path, size: u32) -> Option<RgbaImage> {
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let side = size as i32;
        let bitmap = factory
            .GetImage(
                SIZE { cx: side, cy: side },
                SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
            )
            .ok()?;
        let pixels = read_bitmap(bitmap);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

fn read_bitmap(bitmap: HBITMAP) -> Option<RgbaImage> {
    unsafe {
        let mut desc = BITMAP::default();
        if GetObjectW(
            bitmap.into(),
            size_of::<BITMAP>() as _,
            Some((&raw mut desc).cast()),
        ) == 0
            || !(1..=1024).contains(&desc.bmWidth)
            || !(1..=1024).contains(&desc.bmHeight)
        {
            return None;
        }
        let (width, height) = (desc.bmWidth, desc.bmHeight);
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = RgbaImage::new(width as _, height as _);
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as _,
            Some(pixels.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        (lines == height && pixels.pixels().any(|p| p[3] != 0)).then_some(pixels)
    }
}

// The shell image factory supplies straight BGRA, unlike DrawIconEx into a
// black DIB. GPUI's SRC_ALPHA blend expects the same straight channels.
// Only premultiply during resampling, never darken the source a second time.
fn prepare(mut pixels: RgbaImage, size: u32) -> RgbaImage {
    if pixels.dimensions() != (size, size) {
        for p in pixels.pixels_mut() {
            let a = p[3] as u32;
            for c in &mut p.0[..3] {
                *c = ((*c as u32 * a + 127) / 255) as u8;
            }
        }
        pixels = imageops::resize(&pixels, size, size, imageops::FilterType::Triangle);
        for p in pixels.pixels_mut() {
            let a = p[3] as u32;
            if a != 0 && a != 255 {
                for c in &mut p.0[..3] {
                    *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
    }
    // Linear sampling can touch a transparent neighbour at fractional DPI.
    // Extend the nearest colour without changing coverage.
    for y in 0..size {
        for x in 0..size {
            if pixels[(x, y)][3] != 0 {
                continue;
            }
            for (nx, ny) in [
                (x.saturating_sub(1), y),
                ((x + 1).min(size - 1), y),
                (x, y.saturating_sub(1)),
                (x, (y + 1).min(size - 1)),
            ] {
                let mut p = pixels[(nx, ny)];
                if p[3] > 0 {
                    p[3] = 0;
                    pixels[(x, y)] = p;
                    break;
                }
            }
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn correct_alpha_and_dpi() {
        assert_eq!(physical_size(36, 1.5), 54);
        assert_eq!(physical_size(52, 2.), 104);
        let mut src = RgbaImage::new(2, 2);
        src[(0, 0)] = image::Rgba([40, 120, 255, 128]);
        src[(1, 1)] = image::Rgba([19, 23, 27, 255]);
        let out = prepare(src, 2);
        assert_eq!(out[(0, 0)].0, [40, 120, 255, 128]);
        assert_eq!(out[(1, 1)].0, [19, 23, 27, 255]);
        assert_eq!(out[(1, 0)].0, [40, 120, 255, 0]);
    }
    #[test]
    fn downsampling_preserves_bright_edges() {
        let mut src = RgbaImage::new(2, 2);
        src[(0, 0)] = image::Rgba([255, 255, 255, 255]);
        let out = prepare(src, 1);
        assert_eq!(out[(0, 0)].0, [255, 255, 255, 64]);
    }
    #[test]
    fn cache_identity() {
        let key = |path: &str, dir| Key::for_item(&Item::new(path.into(), dir));
        assert_eq!(key("1.txt", false), key("2.TXT", false));
        for ext in ["lnk", "exe", "ico", "url"] {
            assert_ne!(
                key(&format!("1.{ext}"), false),
                key(&format!("2.{ext}"), false)
            );
        }
        assert_ne!(key("1.txt", true), key("2.txt", true));
    }
    #[test]
    fn actual_shell_icons() {
        for path in [
            std::env::current_exe().unwrap(),
            std::env::temp_dir(),
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md"),
        ] {
            for size in [36, 54, 78, 104] {
                let im = load(&path, size).unwrap();
                let bytes = im.as_bytes(0).unwrap();
                assert_eq!(bytes.len(), (size * size * 4) as usize);
                assert!(bytes.as_chunks::<4>().0.iter().any(|p| p[3] > 200));
                assert!(bytes.as_chunks::<4>().0.iter().any(|p| p[3] == 0));
            }
        }
    }
}

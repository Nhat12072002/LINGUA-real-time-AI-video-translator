//! Friendly name and icon of an application, read from its executable.

use crate::process::image_path;
use base64::Engine;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{HSTRING, PCWSTR, w};

#[derive(Debug, Clone)]
pub struct Identity {
    pub name: String,
    pub icon: Option<String>,
}

static CACHE: Mutex<Option<HashMap<String, Identity>>> = Mutex::new(None);

pub fn lookup(pid: u32, executable: &str) -> Identity {
    let fallback = || {
        let stem = executable.strip_suffix(".exe").unwrap_or(executable);
        let mut letters = stem.chars();
        letters.next().map_or_else(|| stem.into(), |c| c.to_uppercase().chain(letters).collect::<String>())
    };
    let Some(path) = image_path(pid) else { return Identity { name: fallback(), icon: None } };
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache
        .get_or_insert_default()
        .entry(path)
        .or_insert_with_key(|path| Identity {
            name: description(path).filter(|d| !d.trim().is_empty()).unwrap_or_else(fallback),
            icon: icon(path),
        })
        .clone()
}

fn description(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |name: PCWSTR| {
            let (mut value, mut length) = (std::ptr::null_mut::<c_void>(), 0u32);
            VerQueryValueW(data.as_ptr().cast(), name, &mut value, &mut length)
                .as_bool()
                .then_some((value, length))
                .filter(|(v, l)| !v.is_null() && *l > 0)
        };
        let (translation, length) = query(w!("\\VarFileInfo\\Translation"))?;
        if length < 4 {
            return None;
        }
        let codes = std::slice::from_raw_parts(translation as *const u16, 2);
        let key = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", codes[0], codes[1]));
        let (text, length) = query(PCWSTR(key.as_ptr()))?;
        let text = std::slice::from_raw_parts(text as *const u16, length as usize);
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..end]))
    }
}

fn icon(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let mut info = SHFILEINFOW::default();
        let size = size_of::<SHFILEINFOW>() as u32;
        SHGetFileInfoW(&path, Default::default(), Some(&mut info), size, SHGFI_ICON | SHGFI_LARGEICON);
        if info.hIcon.is_invalid() {
            return None;
        }
        let pixels = icon_pixels(info.hIcon);
        let _ = DestroyIcon(info.hIcon);
        let (rgba, width, height) = pixels?;
        let mut file = vec![];
        let mut encoder = png::Encoder::new(&mut file, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().ok()?.write_image_data(&rgba).ok()?;
        Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(file)))
    }
}

unsafe fn icon_pixels(icon: HICON) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let mut parts = ICONINFO::default();
        GetIconInfo(icon, &mut parts).ok()?;
        let result = (|| {
            let mut bitmap = BITMAP::default();
            let size = size_of::<BITMAP>() as i32;
            if GetObjectW(parts.hbmColor.into(), size, Some((&raw mut bitmap).cast())) == 0 {
                return None;
            }
            let (width, height) = (bitmap.bmWidth, bitmap.bmHeight);
            let mut header = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top row first
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            let screen = GetDC(None);
            let rows = GetDIBits(
                screen,
                parts.hbmColor,
                0,
                height as u32,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, screen);
            if rows == 0 {
                return None;
            }
            let opaque = pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
            for p in pixels.as_chunks_mut::<4>().0 {
                p.swap(0, 2); // BGRA to RGBA
                if opaque {
                    p[3] = 255; // old icons carry no transparency
                }
            }
            Some((pixels, width as u32, height as u32))
        })();
        let _ = DeleteObject(parts.hbmColor.into());
        let _ = DeleteObject(parts.hbmMask.into());
        result
    }
}

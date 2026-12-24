//! Real Windows `.exe` icon extractor cached to PNG under `%LOCALAPPDATA%\SupportAnything\icons\`.

use crate::storage;
use std::path::{Path, PathBuf};

/// Extracts the primary icon of `exe_path` into a cached RGBA PNG file (`icons/<id>.png`).
/// Returns `None` gracefully if no icon is embedded or on non-Windows platforms.
pub fn extract_and_cache_icon(exe_path: &Path, app_id: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let (rgba, w, h) = win::extract_exe_icon_rgba(exe_path)?;
        let _ = storage::ensure_dirs();
        let out_path = storage::icons_dir().join(format!("{app_id}.png"));
        let img = image::RgbaImage::from_raw(w, h, rgba)?;
        img.save(&out_path).ok()?;
        Some(out_path)
    }
    #[cfg(not(windows))]
    {
        let _ = (exe_path, app_id);
        None
    }
}

#[cfg(windows)]
mod win {
    use std::ffi::{OsStr, c_void};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;

    type Hicon = *mut c_void;
    type Hbitmap = *mut c_void;
    type Hdc = *mut c_void;

    #[repr(C)]
    struct IconInfo {
        f_icon: i32,
        x_hotspot: u32,
        y_hotspot: u32,
        hbm_mask: Hbitmap,
        hbm_color: Hbitmap,
    }

    #[repr(C)]
    struct Bitmap {
        bm_type: i32,
        bm_width: i32,
        bm_height: i32,
        bm_width_bytes: i32,
        bm_planes: u16,
        bm_bits_pixel: u16,
        bm_bits: *mut c_void,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ExtractIconExW(
            lpsz_file: *const u16,
            n_icon_index: i32,
            phicon_large: *mut Hicon,
            phicon_small: *mut Hicon,
            n_icons: u32,
        ) -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetIconInfo(h_icon: Hicon, piconinfo: *mut IconInfo) -> i32;
        fn DestroyIcon(h_icon: Hicon) -> i32;
        fn GetDC(h_wnd: *mut c_void) -> Hdc;
        fn ReleaseDC(h_wnd: *mut c_void, h_dc: Hdc) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetObjectW(h: Hbitmap, c: i32, pv: *mut c_void) -> i32;
        fn GetDIBits(
            hdc: Hdc,
            hbm: Hbitmap,
            start: u32,
            c_lines: u32,
            lpv_bits: *mut c_void,
            lpbmi: *mut BitmapInfoHeader,
            usage: u32,
        ) -> i32;
        fn DeleteObject(ho: Hbitmap) -> i32;
    }

    pub(super) fn extract_exe_icon_rgba(exe_path: &Path) -> Option<(Vec<u8>, u32, u32)> {
        let wide: Vec<u16> = OsStr::new(exe_path.as_os_str())
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut hicon: Hicon = null_mut();
        // SAFETY: Valid null-terminated path and single output icon handle.
        let count = unsafe { ExtractIconExW(wide.as_ptr(), 0, &mut hicon, null_mut(), 1) };
        if count == 0 || hicon.is_null() {
            return None;
        }

        let mut info = IconInfo {
            f_icon: 0,
            x_hotspot: 0,
            y_hotspot: 0,
            hbm_mask: null_mut(),
            hbm_color: null_mut(),
        };
        // SAFETY: `hicon` is valid and `info` is properly initialized.
        let ok = unsafe { GetIconInfo(hicon, &mut info) };
        // SAFETY: Release extracted icon handle immediately after copying bitmap handles.
        unsafe { DestroyIcon(hicon) };
        if ok == 0 || info.hbm_color.is_null() {
            if !info.hbm_mask.is_null() {
                // SAFETY: Cleanup owned bitmap handle.
                unsafe { DeleteObject(info.hbm_mask) };
            }
            return None;
        }

        let mut bm = Bitmap {
            bm_type: 0,
            bm_width: 0,
            bm_height: 0,
            bm_width_bytes: 0,
            bm_planes: 0,
            bm_bits_pixel: 0,
            bm_bits: null_mut(),
        };
        // SAFETY: `info.hbm_color` is a valid bitmap handle.
        unsafe {
            GetObjectW(
                info.hbm_color,
                std::mem::size_of::<Bitmap>() as i32,
                (&mut bm as *mut Bitmap).cast::<c_void>(),
            )
        };
        let w = bm.bm_width.max(0) as u32;
        let h = bm.bm_height.max(0) as u32;
        if w == 0 || h == 0 || w > 512 || h > 512 {
            // SAFETY: Cleanup owned bitmap handles.
            unsafe { DeleteObject(info.hbm_color) };
            if !info.hbm_mask.is_null() {
                // SAFETY: Cleanup owned bitmap handle.
                unsafe { DeleteObject(info.hbm_mask) };
            }
            return None;
        }

        let mut bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w as i32,
            bi_height: -(h as i32), // top-down
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0, // BI_RGB
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        // SAFETY: Null hwnd retrieves the screen DC.
        let hdc = unsafe { GetDC(null_mut()) };
        // SAFETY: `hdc`, `info.hbm_color`, `buf`, and `bmi` are valid and sized correctly.
        let lines = unsafe {
            GetDIBits(
                hdc,
                info.hbm_color,
                0,
                h,
                buf.as_mut_ptr().cast::<c_void>(),
                &mut bmi,
                0,
            )
        };
        // SAFETY: Release screen DC.
        unsafe { ReleaseDC(null_mut(), hdc) };
        // SAFETY: Delete owned bitmap handles.
        unsafe { DeleteObject(info.hbm_color) };
        if !info.hbm_mask.is_null() {
            // SAFETY: Delete owned mask bitmap handle.
            unsafe { DeleteObject(info.hbm_mask) };
        }
        if lines == 0 {
            return None;
        }

        // Convert BGRA -> RGBA and ensure opaque alpha if all alpha bytes are zero (legacy icons).
        let mut any_nonzero_alpha = false;
        for px in buf.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            if px[3] != 0 {
                any_nonzero_alpha = true;
            }
        }
        if !any_nonzero_alpha {
            for px in buf.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
        Some((buf, w, h))
    }
}

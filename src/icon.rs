use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DeleteDC, DeleteObject, DrawTextW,
    DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_NORMAL, FillRect,
    OUT_TT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO};

pub const ICON_SIZE: usize = 256;

#[derive(Debug, Clone)]
pub struct RenderedIcon {
    pub width: usize,
    pub height: usize,
    /// Unmultiplied RGBA8 pixels (width * height * 4)
    pub rgba: Vec<u8>,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn rgb_to_colorref(rgb: [u8; 3]) -> u32 {
    (rgb[0] as u32) | ((rgb[1] as u32) << 8) | ((rgb[2] as u32) << 16)
}

/// Renders the dynamic 256x256 battery number icon into an RGBA8 buffer using Win32 GDI.
/// Both the Windows tray icon (`HICON`) and the egui header preview share this exact output.
pub fn render_icon_rgba(
    text: &str,
    fg: [u8; 3],
    bg: Option<[u8; 3]>,
    bold: bool,
) -> RenderedIcon {
    let size = ICON_SIZE as i32;
    let mut rgba = vec![0u8; ICON_SIZE * ICON_SIZE * 4];

    unsafe {
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        if hdc.is_null() {
            return RenderedIcon {
                width: ICON_SIZE,
                height: ICON_SIZE,
                rgba,
            };
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed(); 1],
        };

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbm = CreateDIBSection(
            hdc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            std::ptr::null_mut(),
            0,
        );

        if hbm.is_null() || bits_ptr.is_null() {
            DeleteDC(hdc);
            return RenderedIcon {
                width: ICON_SIZE,
                height: ICON_SIZE,
                rgba,
            };
        }

        let old_bm = SelectObject(hdc, hbm);

        let pixel_count = ICON_SIZE * ICON_SIZE;
        let dib_slice = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, pixel_count * 4);
        dib_slice.fill(0);

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: size,
            bottom: size,
        };

        if let Some(bg_rgb) = bg {
            let brush = CreateSolidBrush(rgb_to_colorref(bg_rgb));
            FillRect(hdc, &rect, brush);
            DeleteObject(brush);
        }

        // Tuned pixel heights for the 256x256 canvas: 3+ chars ("100") vs 1-2 chars ("85", "-")
        let font_height = if text.len() >= 3 { -164 } else { -244 };

        let face = to_wide_null("Arial");
        let weight = if bold { FW_BOLD } else { FW_NORMAL };
        let hfont = CreateFontW(
            font_height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            (DEFAULT_PITCH | FF_DONTCARE) as u32,
            face.as_ptr(),
        );

        let old_font = SelectObject(hdc, hfont);
        SetBkMode(hdc, TRANSPARENT as i32);

        if bg.is_none() {
            // Render white on black, then use luminance as crisp anti-aliased alpha
            SetTextColor(hdc, 0x00FF_FFFF);
        } else {
            SetTextColor(hdc, rgb_to_colorref(fg));
        }

        let wide_text: Vec<u16> = OsStr::new(text).encode_wide().collect();
        DrawTextW(
            hdc,
            wide_text.as_ptr(),
            wide_text.len() as i32,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
        );

        // Read back BGRA DIB pixels into RGBA8
        if bg.is_none() {
            for i in 0..pixel_count {
                let off = i * 4;
                let luma = dib_slice[off + 2]; // R channel (white on black)
                rgba[off] = fg[0];
                rgba[off + 1] = fg[1];
                rgba[off + 2] = fg[2];
                rgba[off + 3] = luma;
            }
        } else {
            for i in 0..pixel_count {
                let off = i * 4;
                rgba[off] = dib_slice[off + 2]; // R
                rgba[off + 1] = dib_slice[off + 1]; // G
                rgba[off + 2] = dib_slice[off]; // B
                rgba[off + 3] = 255;
            }
        }

        SelectObject(hdc, old_font);
        DeleteObject(hfont);
        SelectObject(hdc, old_bm);
        DeleteObject(hbm);
        DeleteDC(hdc);
    }

    RenderedIcon {
        width: ICON_SIZE,
        height: ICON_SIZE,
        rgba,
    }
}

/// Converts a `RenderedIcon` into a Windows `HICON` with premultiplied 32-bit alpha.
/// Caller is responsible for calling `DestroyIcon` when done.
pub fn create_hicon_from_rgba(icon: &RenderedIcon) -> HICON {
    let w = icon.width as i32;
    let h = icon.height as i32;

    unsafe {
        let hdc = CreateCompatibleDC(std::ptr::null_mut());
        if hdc.is_null() {
            return std::ptr::null_mut();
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed(); 1],
        };

        let mut bits_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
        let hbm_color = CreateDIBSection(
            hdc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            std::ptr::null_mut(),
            0,
        );
        DeleteDC(hdc);

        if hbm_color.is_null() || bits_ptr.is_null() {
            return std::ptr::null_mut();
        }

        let pixel_count = icon.width * icon.height;
        let dst = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, pixel_count * 4);
        for i in 0..pixel_count {
            let off = i * 4;
            let r = icon.rgba[off] as u16;
            let g = icon.rgba[off + 1] as u16;
            let b = icon.rgba[off + 2] as u16;
            let a = icon.rgba[off + 3] as u16;
            // Premultiplied BGRA for clean Windows tray alpha compositing
            dst[off] = ((b * a) / 255) as u8;
            dst[off + 1] = ((g * a) / 255) as u8;
            dst[off + 2] = ((r * a) / 255) as u8;
            dst[off + 3] = a as u8;
        }

        // All-zero 1-bit mask bitmap (alpha channel in hbmColor controls transparency)
        let mask_stride = ((icon.width + 15) / 16) * 2;
        let mask_bits = vec![0u8; mask_stride * icon.height];
        let hbm_mask = CreateBitmap(w, h, 1, 1, mask_bits.as_ptr() as *const std::ffi::c_void);

        let info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };

        let hicon = CreateIconIndirect(&info);

        DeleteObject(hbm_color);
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask);
        }

        hicon
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    #[test]
    fn renders_transparent_and_opaque_hicon() {
        let trans = render_icon_rgba("85", [0x5B, 0xB8, 0xFF], None, false);
        assert_eq!(trans.rgba.len(), ICON_SIZE * ICON_SIZE * 4);
        assert!(trans.rgba.chunks_exact(4).any(|px| px[3] > 0));
        assert!(trans.rgba.chunks_exact(4).any(|px| px[3] == 0));

        let hicon = create_hicon_from_rgba(&trans);
        assert!(!hicon.is_null());
        unsafe {
            DestroyIcon(hicon);
        }

        let opaque = render_icon_rgba("100", [0x47, 0xFF, 0x0C], Some([0x0F, 0x17, 0x2A]), true);
        assert!(opaque.rgba.chunks_exact(4).all(|px| px[3] == 255));
    }
}

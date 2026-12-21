use std::mem::{size_of, zeroed};
use std::ptr;

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, GetDC, ReleaseDC,
};
use windows::Win32::UI::Controls::{
    BCM_SETIMAGELIST, BUTTON_IMAGELIST, BUTTON_IMAGELIST_ALIGN_LEFT, HIMAGELIST, ILC_COLOR32,
    ILC_MASK, ImageList_Create, ImageList_ReplaceIcon,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_SETIMAGE, CreateIconIndirect, HICON, ICONINFO, IMAGE_ICON, SendMessageW,
};

pub struct UiIcons {
    pub iml_play: HIMAGELIST,
    pub iml_stop: HIMAGELIST,
    pub iml_restart: HIMAGELIST,
    pub iml_globe: HIMAGELIST,
    pub iml_database: HIMAGELIST,
    pub iml_folder: HIMAGELIST,
    pub iml_mail: HIMAGELIST,
    pub iml_open: HIMAGELIST,
    pub iml_sliders: HIMAGELIST,
    pub iml_plus: HIMAGELIST,

    pub ico_hosts: HICON,
    pub ico_help: HICON,
    pub ico_settings: HICON,

    pub ico_server_on: HICON,
    pub ico_server_off: HICON,
    pub ico_db_on: HICON,
    pub ico_db_off: HICON,
    pub ico_mail_on: HICON,
    pub ico_mail_off: HICON,
    pub ico_redis_on: HICON,
    pub ico_redis_off: HICON,
}

impl UiIcons {
    pub fn new() -> Self {
        let svg_play = include_str!("../../assets/icons/play.svg");
        let svg_stop = include_str!("../../assets/icons/square.svg");
        let svg_restart = include_str!("../../assets/icons/refresh-cw.svg");
        let svg_globe = include_str!("../../assets/icons/globe.svg");
        let svg_db = include_str!("../../assets/icons/database.svg");
        let svg_folder = include_str!("../../assets/icons/folder.svg");
        let svg_server = include_str!("../../assets/icons/server.svg");
        let svg_mail = include_str!("../../assets/icons/mail.svg");
        let svg_open = include_str!("../../assets/icons/external-link.svg");
        let svg_sliders = include_str!("../../assets/icons/sliders.svg");
        let svg_plus = include_str!("../../assets/icons/plus.svg");
        let svg_hosts = include_str!("../../assets/icons/file-text.svg");
        let svg_help = include_str!("../../assets/icons/help-circle.svg");
        let svg_settings = include_str!("../../assets/icons/settings.svg");
        let svg_zap = include_str!("../../assets/icons/zap.svg");

        Self {
            iml_play: make_imagelist(svg_play, "#16a34a", 16),
            iml_stop: make_imagelist(svg_stop, "#dc2626", 16),
            iml_restart: make_imagelist(svg_restart, "#2563eb", 15),
            iml_globe: make_imagelist(svg_globe, "#2563eb", 16),
            iml_database: make_imagelist(svg_db, "#0284c7", 16),
            iml_folder: make_imagelist(svg_folder, "#d97706", 16),
            iml_mail: make_imagelist(svg_mail, "#7c3aed", 15),
            iml_open: make_imagelist(svg_open, "#2563eb", 15),
            iml_sliders: make_imagelist(svg_sliders, "#475569", 15),
            iml_plus: make_imagelist(svg_plus, "#16a34a", 15),

            ico_hosts: render_svg_hicon(svg_hosts, "#dc2626", 16),
            ico_help: render_svg_hicon(svg_help, "#475569", 16),
            ico_settings: render_svg_hicon(svg_settings, "#475569", 16),

            ico_server_on: render_svg_hicon(svg_server, "#16a34a", 18),
            ico_server_off: render_svg_hicon(svg_server, "#64748b", 18),
            ico_db_on: render_svg_hicon(svg_db, "#16a34a", 18),
            ico_db_off: render_svg_hicon(svg_db, "#64748b", 18),
            ico_mail_on: render_svg_hicon(svg_mail, "#16a34a", 18),
            ico_mail_off: render_svg_hicon(svg_mail, "#64748b", 18),
            ico_redis_on: render_svg_hicon(svg_zap, "#16a34a", 18),
            ico_redis_off: render_svg_hicon(svg_zap, "#64748b", 18),
        }
    }

    pub unsafe fn set_button_imagelist(hwnd: HWND, himl: HIMAGELIST) {
        if himl.is_invalid() {
            return;
        }
        let bil = BUTTON_IMAGELIST {
            himl,
            margin: RECT {
                left: 6,
                top: 0,
                right: 4,
                bottom: 0,
            },
            uAlign: BUTTON_IMAGELIST_ALIGN_LEFT,
        };
        let _ = SendMessageW(
            hwnd,
            BCM_SETIMAGELIST,
            None,
            Some(LPARAM(&bil as *const BUTTON_IMAGELIST as isize)),
        );
    }

    pub unsafe fn set_button_icon_only(hwnd: HWND, hicon: HICON) {
        if hicon.is_invalid() {
            return;
        }
        let _ = SendMessageW(
            hwnd,
            BM_SETIMAGE,
            Some(WPARAM(IMAGE_ICON.0 as usize)),
            Some(LPARAM(hicon.0 as isize)),
        );
    }
}

fn make_imagelist(svg: &str, color: &str, size: u32) -> HIMAGELIST {
    let hicon = render_svg_hicon(svg, color, size);
    if hicon.is_invalid() {
        return HIMAGELIST::default();
    }
    unsafe {
        let himl = ImageList_Create(size as i32, size as i32, ILC_COLOR32 | ILC_MASK, 1, 1);
        if !himl.is_invalid() {
            let _ = ImageList_ReplaceIcon(himl, -1, hicon);
        }
        himl
    }
}

fn render_svg_hicon(svg: &str, color: &str, size: u32) -> HICON {
    let colored = svg.replace("currentColor", color);
    let opt = resvg::usvg::Options::default();
    let Ok(tree) = resvg::usvg::Tree::from_str(&colored, &opt) else {
        return HICON::default();
    };
    let Some(mut pixmap) = resvg::tiny_skia::Pixmap::new(size, size) else {
        return HICON::default();
    };
    let ts = tree.size();
    let sx = size as f32 / ts.width().max(1.0);
    let sy = size as f32 / ts.height().max(1.0);
    let transform = resvg::tiny_skia::Transform::from_scale(sx, sy);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    rgba_premul_to_hicon(pixmap.data(), size)
}

fn rgba_premul_to_hicon(rgba: &[u8], size: u32) -> HICON {
    unsafe {
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = size as i32;
        bi.bmiHeader.biHeight = -(size as i32); // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB.0;

        let hdc = GetDC(None);
        let mut bits: *mut core::ffi::c_void = ptr::null_mut();
        let Ok(hbm_color) = CreateDIBSection(Some(hdc), &bi, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = ReleaseDC(None, hdc);
            return HICON::default();
        };
        let _ = ReleaseDC(None, hdc);

        if bits.is_null() {
            let _ = DeleteObject(hbm_color.into());
            return HICON::default();
        }

        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
        for (src_px, dst_px) in rgba.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            let a = src_px[3] as u32;
            if a == 0 {
                dst_px[0] = 0;
                dst_px[1] = 0;
                dst_px[2] = 0;
                dst_px[3] = 0;
            } else {
                let r = ((src_px[0] as u32 * 255) / a).min(255) as u8;
                let g = ((src_px[1] as u32 * 255) / a).min(255) as u8;
                let b = ((src_px[2] as u32 * 255) / a).min(255) as u8;
                dst_px[0] = b;
                dst_px[1] = g;
                dst_px[2] = r;
                dst_px[3] = a as u8;
            }
        }

        let mask_stride = ((size + 15) / 16) * 2;
        let mask_buf = vec![0u8; (mask_stride * size) as usize];
        let hbm_mask = CreateBitmap(size as i32, size as i32, 1, 1, Some(mask_buf.as_ptr() as _));

        let ii = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let hicon = CreateIconIndirect(&ii).unwrap_or_default();
        let _ = DeleteObject(hbm_color.into());
        let _ = DeleteObject(hbm_mask.into());
        hicon
    }
}

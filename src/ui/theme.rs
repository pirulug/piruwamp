use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
    DEFAULT_PITCH, FF_DONTCARE, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HBRUSH, HFONT, OUT_DEFAULT_PRECIS,
};
use windows::core::PCWSTR;

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

pub const BG_COLOR: u32 = rgb(248, 250, 252);
pub const PANEL_COLOR: u32 = rgb(255, 255, 255);
pub const ACCENT_COLOR: u32 = rgb(37, 99, 235);
pub const ACCENT_SOFT: u32 = rgb(239, 246, 255);
pub const SUCCESS_COLOR: u32 = rgb(22, 163, 74);
pub const SUCCESS_SOFT: u32 = rgb(240, 253, 244);
pub const TEXT_COLOR: u32 = rgb(15, 23, 42);
pub const MUTED_TEXT: u32 = rgb(100, 116, 139);
pub const BORDER_COLOR: u32 = rgb(226, 232, 240);

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn apply_win11_window_style(hwnd: HWND) {
    unsafe {
        let dark: i32 = 0; // Light mode
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
    }
}

pub fn create_ui_font(height: i32, weight: u32, face: &str) -> HFONT {
    let wide = to_wide(face);
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
            PCWSTR(wide.as_ptr()),
        )
    }
}

pub struct UiFonts {
    pub title: HFONT,
    pub heading: HFONT,
    pub body: HFONT,
    pub small: HFONT,
    pub mono: HFONT,
    pub bg_brush: HBRUSH,
    pub panel_brush: HBRUSH,
}

impl UiFonts {
    pub fn new() -> Self {
        unsafe {
            Self {
                title: create_ui_font(-26, FW_BOLD.0, "Segoe UI"),
                heading: create_ui_font(-16, FW_SEMIBOLD.0, "Segoe UI"),
                body: create_ui_font(-14, FW_NORMAL.0, "Segoe UI"),
                small: create_ui_font(-12, FW_NORMAL.0, "Segoe UI"),
                mono: create_ui_font(-13, FW_NORMAL.0, "Consolas"),
                bg_brush: CreateSolidBrush(windows::Win32::Foundation::COLORREF(BG_COLOR)),
                panel_brush: CreateSolidBrush(windows::Win32::Foundation::COLORREF(PANEL_COLOR)),
            }
        }
    }
}

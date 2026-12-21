use std::mem::zeroed;
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreatePen, CreateSolidBrush,
    DeleteDC, DeleteObject, DrawTextW, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER,
    EndPaint, FillRect, LineTo, MoveToEx, PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, GetClientRect, HICON};

use crate::core::config::config;
use crate::ui::app::PiruWampApp;
use crate::ui::theme::{
    ACCENT_COLOR, BG_COLOR, BORDER_COLOR, MUTED_TEXT, SUCCESS_COLOR, SUCCESS_SOFT, TEXT_COLOR,
    to_wide,
};

impl PiruWampApp {
    pub(super) unsafe fn paint(&self) {
        let mut ps: PAINTSTRUCT = zeroed();
        let screen_dc = BeginPaint(self.hwnd, &mut ps);
        let mut rc: RECT = zeroed();
        let _ = GetClientRect(self.hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);

        // Off-screen double buffer to eliminate any GDI flicker
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        let mem_bmp = CreateCompatibleBitmap(screen_dc, w, h);
        let old_bmp = SelectObject(mem_dc, mem_bmp.into());
        let hdc = mem_dc;

        let _ = FillRect(hdc, &rc, self.fonts.panel_brush);
        let _ = SetBkMode(hdc, TRANSPARENT);

        // Top-left PiruWamp logo + copyright (Laragon style)
        let _ = DrawIconEx(hdc, 20, 12, self.hicon_big, 40, 40, 0, None, DI_NORMAL);
        let _ = SelectObject(hdc, self.fonts.small.into());
        let _ = SetTextColor(hdc, COLORREF(MUTED_TEXT));
        let mut r_copy = RECT { left: 16, top: 54, right: 92, bottom: 70 };
        let mut t_copy = to_wide("© Pirulug");
        DrawTextW(hdc, &mut t_copy, &mut r_copy, DT_LEFT | DT_SINGLELINE);

        // Subtle separator below top header
        let pen_border = CreatePen(PS_SOLID, 1, COLORREF(BORDER_COLOR));
        let old_pen = SelectObject(hdc, pen_border.into());
        let _ = MoveToEx(hdc, 20, 76, None);
        let _ = LineTo(hdc, 724, 76);

        // Clean service rows (Apache, MariaDB, PostgreSQL, Redis, Mailpit)
        let ap_on = self.apache_running.load(Ordering::SeqCst);
        let db_on = self.mariadb_running.load(Ordering::SeqCst);
        let pg_on = self.postgresql_running.load(Ordering::SeqCst);
        let rd_on = self.redis_running.load(Ordering::SeqCst);
        let mp_on = self.mailpit.is_running();

        let ap_ver = config()
            .active_apache_version()
            .unwrap_or_else(|| "No instalado".to_string());
        let db_ver = config()
            .active_mariadb_version()
            .unwrap_or_else(|| "No instalado".to_string());
        let pg_ver = config()
            .active_postgresql_version()
            .unwrap_or_else(|| "No instalado".to_string());
        let rd_ver = config()
            .active_redis_version()
            .unwrap_or_else(|| "No instalado".to_string());
        let mp_ver = config()
            .active_mailpit_version()
            .unwrap_or_else(|| "No instalado".to_string());

        let ap_ports = format!(":{} / :443", config().apache_port());
        let db_ports = format!(":{}", config().mariadb_port());
        let pg_ports = format!(":{}", config().postgresql_port());
        let rd_ports = format!(":{}", config().redis_port());
        let mp_ports = format!(":{} / :{}", config().mailpit_smtp_port(), config().mailpit_ui_port());

        let draw_svc_row = |y: i32, icon: HICON, name: &str, ver: &str, ports: &str, on: bool| {
            let _ = DrawIconEx(hdc, 22, y + 5, icon, 18, 18, 0, None, DI_NORMAL);

            let _ = SelectObject(hdc, self.fonts.heading.into());
            let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
            let mut r_n = RECT { left: 48, top: y + 3, right: 152, bottom: y + 25 };
            let mut t_n = to_wide(name);
            DrawTextW(hdc, &mut t_n, &mut r_n, DT_LEFT | DT_SINGLELINE | DT_VCENTER);

            let _ = SelectObject(hdc, self.fonts.body.into());
            let _ = SetTextColor(hdc, COLORREF(MUTED_TEXT));
            let mut r_v = RECT { left: 158, top: y + 4, right: 314, bottom: y + 24 };
            let mut t_v = to_wide(ver);
            DrawTextW(hdc, &mut t_v, &mut r_v, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);

            let mut r_p = RECT { left: 320, top: y + 4, right: 432, bottom: y + 24 };
            let mut t_p = to_wide(ports);
            DrawTextW(hdc, &mut t_p, &mut r_p, DT_LEFT | DT_SINGLELINE);

            let badge_bg = if on { SUCCESS_SOFT } else { BG_COLOR };
            let badge_fg = if on { SUCCESS_COLOR } else { MUTED_TEXT };
            let b_badge = CreateSolidBrush(COLORREF(badge_bg));
            let ob2 = SelectObject(hdc, b_badge.into());
            let _ = RoundRect(hdc, 438, y + 3, 510, y + 25, 10, 10);
            SelectObject(hdc, ob2);
            let _ = DeleteObject(b_badge.into());

            let _ = SelectObject(hdc, self.fonts.small.into());
            let _ = SetTextColor(hdc, COLORREF(badge_fg));
            let mut r_b = RECT { left: 448, top: y + 5, right: 506, bottom: y + 23 };
            let mut t_b = to_wide(if on { "Activo" } else { "Detenido" });
            DrawTextW(hdc, &mut t_b, &mut r_b, DT_LEFT | DT_SINGLELINE | DT_VCENTER);
        };

        draw_svc_row(
            88,
            if ap_on { self.icons.ico_server_on } else { self.icons.ico_server_off },
            "Apache",
            &ap_ver,
            &ap_ports,
            ap_on,
        );
        draw_svc_row(
            128,
            if db_on { self.icons.ico_db_on } else { self.icons.ico_db_off },
            "MariaDB",
            &db_ver,
            &db_ports,
            db_on,
        );
        draw_svc_row(
            168,
            if pg_on { self.icons.ico_db_on } else { self.icons.ico_db_off },
            "PostgreSQL",
            &pg_ver,
            &pg_ports,
            pg_on,
        );
        draw_svc_row(
            208,
            if rd_on { self.icons.ico_redis_on } else { self.icons.ico_redis_off },
            "Redis",
            &rd_ver,
            &rd_ports,
            rd_on,
        );
        draw_svc_row(
            248,
            if mp_on { self.icons.ico_mail_on } else { self.icons.ico_mail_off },
            "Mailpit",
            &mp_ver,
            &mp_ports,
            mp_on,
        );

        // Separator above projects/console
        let _ = MoveToEx(hdc, 20, 290, None);
        let _ = LineTo(hdc, 724, 290);

        // Projects label
        let _ = SelectObject(hdc, self.fonts.body.into());
        let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
        let mut r_pr = RECT { left: 20, top: 308, right: 104, bottom: 330 };
        let mut t_pr = to_wide(&format!("Sitios ({}):", self.projects.len()));
        DrawTextW(hdc, &mut t_pr, &mut r_pr, DT_LEFT | DT_SINGLELINE);

        // Bottom tagline above the 5 Laragon action buttons
        let php_ver = config()
            .active_php_version()
            .unwrap_or_else(|| "Sin PHP".to_string());
        let tagline = if self.service_busy.load(Ordering::SeqCst) {
            "Procesando operacion...".to_string()
        } else {
            format!("Entorno de desarrollo web local  •  {}", php_ver)
        };
        let _ = SelectObject(hdc, self.fonts.small.into());
        let _ = SetTextColor(
            hdc,
            COLORREF(if self.service_busy.load(Ordering::SeqCst) {
                ACCENT_COLOR
            } else {
                MUTED_TEXT
            }),
        );
        let mut r_tag = RECT { left: 20, top: 466, right: 724, bottom: 484 };
        let mut t_tag = to_wide(&tagline);
        DrawTextW(hdc, &mut t_tag, &mut r_tag, DT_LEFT | DT_SINGLELINE);

        SelectObject(hdc, old_pen);
        let _ = DeleteObject(pen_border.into());

        let _ = BitBlt(screen_dc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
        SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(mem_bmp.into());
        let _ = DeleteDC(mem_dc);

        let _ = EndPaint(self.hwnd, &ps);
    }
}

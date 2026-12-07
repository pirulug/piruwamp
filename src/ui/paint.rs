use std::mem::zeroed;
use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, DT_END_ELLIPSIS, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, Ellipse, EndPaint, FillRect, MoveToEx, LineTo, PAINTSTRUCT,
    PS_SOLID, RoundRect, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};

use crate::core::config::config;
use crate::ui::app::PiruWampApp;
use crate::ui::ids::MainTab;
use crate::ui::theme::{
    ACCENT_COLOR, ACCENT_SOFT, BG_COLOR, BORDER_COLOR, MUTED_TEXT, SUCCESS_COLOR, SUCCESS_SOFT,
    TEXT_COLOR, to_wide,
};

impl PiruWampApp {
    pub(super) unsafe fn paint(&self) {
        let mut ps: PAINTSTRUCT = zeroed();
        let hdc = BeginPaint(self.hwnd, &mut ps);
        let mut rc: RECT = zeroed();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(self.hwnd, &mut rc);
        let _ = FillRect(hdc, &rc, self.fonts.bg_brush);
        let _ = SetBkMode(hdc, TRANSPARENT);

        let _ = SelectObject(hdc, self.fonts.title.into());
        let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
        let mut r_title = RECT { left: 16, top: 12, right: 400, bottom: 42 };
        let mut t_title = to_wide("PiruWamp");
        DrawTextW(hdc, &mut t_title, &mut r_title, DT_LEFT | DT_SINGLELINE);

        let _ = SelectObject(hdc, self.fonts.small.into());
        let _ = SetTextColor(hdc, COLORREF(MUTED_TEXT));
        let mut r_sub = RECT { left: 16, top: 42, right: 400, bottom: 60 };
        let mut t_sub = to_wide("Entorno de desarrollo web local");
        DrawTextW(hdc, &mut t_sub, &mut r_sub, DT_LEFT | DT_SINGLELINE);

        if self.service_busy.load(Ordering::SeqCst) {
            let _ = SetTextColor(hdc, COLORREF(ACCENT_COLOR));
            let mut r_busy = RECT { left: 390, top: 26, right: 494, bottom: 48 };
            let mut t_busy = to_wide("Procesando...");
            DrawTextW(hdc, &mut t_busy, &mut r_busy, DT_LEFT | DT_SINGLELINE);
        }

        let pen_border = CreatePen(PS_SOLID, 1, COLORREF(BORDER_COLOR));
        let old_pen = SelectObject(hdc, pen_border.into());
        let _ = MoveToEx(hdc, 16, 66, None);
        let _ = LineTo(hdc, 688, 66);

        let tab_bar_x1 = if self.active_tab == MainTab::Control { 500 } else { 594 };
        let tab_bar_x2 = if self.active_tab == MainTab::Control { 586 } else { 688 };
        let b_tab = CreateSolidBrush(COLORREF(ACCENT_COLOR));
        let r_tab = RECT { left: tab_bar_x1, top: 54, right: tab_bar_x2, bottom: 57 };
        let _ = FillRect(hdc, &r_tab, b_tab);
        let _ = DeleteObject(b_tab.into());

        let draw_card = |x1: i32, y1: i32, x2: i32, y2: i32| {
            let old_b = SelectObject(hdc, self.fonts.panel_brush.into());
            let _ = RoundRect(hdc, x1, y1, x2, y2, 10, 10);
            SelectObject(hdc, old_b);
        };

        if self.active_tab == MainTab::Control {
            draw_card(16, 78, 344, 184);
            draw_card(360, 78, 688, 184);
            draw_card(16, 194, 688, 272);
            draw_card(16, 282, 688, 366);

            let ap_on = self.apache_running.load(Ordering::SeqCst);
            let db_on = self.mariadb_running.load(Ordering::SeqCst);
            let ap_port_lbl = format!("Puerto {}", config().apache_port());
            let db_port_lbl = format!("Puerto {}", config().mariadb_port());

            let draw_svc_header = |x: i32, name: &str, ver: Option<String>, port: &str, on: bool| {
                let dot_col = if on { SUCCESS_COLOR } else { MUTED_TEXT };
                let b_dot = CreateSolidBrush(COLORREF(dot_col));
                let p_dot = CreatePen(PS_SOLID, 1, COLORREF(dot_col));
                let ob = SelectObject(hdc, b_dot.into());
                let op = SelectObject(hdc, p_dot.into());
                let _ = Ellipse(hdc, x + 14, 96, x + 24, 106);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                let _ = DeleteObject(b_dot.into());
                let _ = DeleteObject(p_dot.into());

                let _ = SelectObject(hdc, self.fonts.heading.into());
                let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
                let mut r_n = RECT { left: x + 30, top: 91, right: x + 200, bottom: 112 };
                let mut t_n = to_wide(name);
                DrawTextW(hdc, &mut t_n, &mut r_n, DT_LEFT | DT_SINGLELINE);

                let badge_bg = if on { SUCCESS_SOFT } else { BG_COLOR };
                let badge_fg = if on { SUCCESS_COLOR } else { MUTED_TEXT };
                let b_badge = CreateSolidBrush(COLORREF(badge_bg));
                let ob2 = SelectObject(hdc, b_badge.into());
                let _ = RoundRect(hdc, x + 236, 90, x + 314, 110, 10, 10);
                SelectObject(hdc, ob2);
                let _ = DeleteObject(b_badge.into());

                let _ = SelectObject(hdc, self.fonts.small.into());
                let _ = SetTextColor(hdc, COLORREF(badge_fg));
                let mut r_b = RECT { left: x + 244, top: 92, right: x + 310, bottom: 108 };
                let mut t_b = to_wide(if on { "Activo" } else { "Detenido" });
                DrawTextW(hdc, &mut t_b, &mut r_b, DT_LEFT | DT_SINGLELINE | DT_VCENTER);

                let ver_txt = ver.unwrap_or_else(|| "No configurado".to_string());
                let sub = if on { format!("{} - {}", ver_txt, port) } else { ver_txt };
                let _ = SelectObject(hdc, self.fonts.small.into());
                let _ = SetTextColor(hdc, COLORREF(MUTED_TEXT));
                let mut r_s = RECT { left: x + 14, top: 116, right: x + 314, bottom: 134 };
                let mut t_s = to_wide(&sub);
                DrawTextW(hdc, &mut t_s, &mut r_s, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
            };

            draw_svc_header(16, "Apache", config().active_apache_version(), &ap_port_lbl, ap_on);
            draw_svc_header(360, "MariaDB", config().active_mariadb_version(), &db_port_lbl, db_on);

            let _ = SelectObject(hdc, self.fonts.heading.into());
            let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
            let mut r_qa = RECT { left: 30, top: 204, right: 300, bottom: 224 };
            let mut t_qa = to_wide("Acciones Rapidas");
            DrawTextW(hdc, &mut t_qa, &mut r_qa, DT_LEFT | DT_SINGLELINE);

            let php_ver = config().active_php_version().unwrap_or_else(|| "Sin PHP".to_string());
            let b_php = CreateSolidBrush(COLORREF(ACCENT_SOFT));
            let obp = SelectObject(hdc, b_php.into());
            let _ = RoundRect(hdc, 540, 202, 674, 222, 8, 8);
            SelectObject(hdc, obp);
            let _ = DeleteObject(b_php.into());
            let _ = SelectObject(hdc, self.fonts.small.into());
            let _ = SetTextColor(hdc, COLORREF(ACCENT_COLOR));
            let mut r_php = RECT { left: 548, top: 204, right: 670, bottom: 220 };
            let mut t_php = to_wide(&format!("PHP: {}", php_ver));
            DrawTextW(hdc, &mut t_php, &mut r_php, DT_LEFT | DT_SINGLELINE);

            let _ = SelectObject(hdc, self.fonts.heading.into());
            let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
            let mut r_pr = RECT { left: 30, top: 291, right: 350, bottom: 311 };
            let mut t_pr = to_wide(&format!("Proyectos ({})", self.projects.len()));
            DrawTextW(hdc, &mut t_pr, &mut r_pr, DT_LEFT | DT_SINGLELINE);

            let _ = SelectObject(hdc, self.fonts.heading.into());
            let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
            let mut r_con = RECT { left: 16, top: 382, right: 300, bottom: 404 };
            let mut t_con = to_wide("Consola de Eventos");
            DrawTextW(hdc, &mut t_con, &mut r_con, DT_LEFT | DT_SINGLELINE);
        } else {
            draw_card(16, 78, 688, 166);
            draw_card(16, 178, 688, 326);
            draw_card(16, 338, 688, 478);
            draw_card(16, 490, 688, 572);

            let _ = SelectObject(hdc, self.fonts.heading.into());
            let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
            let mut r1 = RECT { left: 30, top: 92, right: 500, bottom: 112 };
            let mut t1 = to_wide("Carpeta de Proyectos (DocumentRoot / www)");
            DrawTextW(hdc, &mut t1, &mut r1, DT_LEFT | DT_SINGLELINE);

            let mut r2 = RECT { left: 30, top: 190, right: 500, bottom: 210 };
            let mut t2 = to_wide("Directorios Base de PiruWamp");
            DrawTextW(hdc, &mut t2, &mut r2, DT_LEFT | DT_SINGLELINE);

            let dirs = [
                ("Raiz de PiruWamp", config().wamp_root_str(), 218),
                ("Datos MariaDB (data/)", config().data_path().to_string_lossy().to_string(), 252),
                ("Temporales (tmp/)", config().tmp_path().to_string_lossy().to_string(), 286),
            ];
            for (lbl, val, y) in dirs {
                let _ = SelectObject(hdc, self.fonts.body.into());
                let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
                let mut rl = RECT { left: 30, top: y, right: 210, bottom: y + 22 };
                let mut tl = to_wide(lbl);
                DrawTextW(hdc, &mut tl, &mut rl, DT_LEFT | DT_SINGLELINE);

                let _ = SelectObject(hdc, self.fonts.small.into());
                let _ = SetTextColor(hdc, COLORREF(MUTED_TEXT));
                let mut rv = RECT { left: 216, top: y + 2, right: 598, bottom: y + 22 };
                let mut tv = to_wide(&val);
                DrawTextW(hdc, &mut tv, &mut rv, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS);
            }

            let _ = SelectObject(hdc, self.fonts.heading.into());
            let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
            let mut r3 = RECT { left: 30, top: 350, right: 500, bottom: 370 };
            let mut t3 = to_wide("Servicios y Versiones Activas (bin/)");
            DrawTextW(hdc, &mut t3, &mut r3, DT_LEFT | DT_SINGLELINE);

            let versions = [
                (
                    format!("Apache (:{})", config().apache_port()),
                    config().active_apache_version(),
                    378,
                ),
                ("PHP".to_string(), config().active_php_version(), 402),
                (
                    format!("MariaDB (:{})", config().mariadb_port()),
                    config().active_mariadb_version(),
                    426,
                ),
                (
                    format!(
                        "Mailpit (:{}/{})",
                        config().mailpit_smtp_port(),
                        config().mailpit_ui_port()
                    ),
                    config().active_mailpit_version(),
                    450,
                ),
            ];
            for (svc, ver, y) in versions {
                let _ = SelectObject(hdc, self.fonts.body.into());
                let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
                let mut rs = RECT { left: 30, top: y, right: 180, bottom: y + 20 };
                let mut ts = to_wide(&svc);
                DrawTextW(hdc, &mut ts, &mut rs, DT_LEFT | DT_SINGLELINE);

                let _ = SetTextColor(hdc, COLORREF(MUTED_TEXT));
                let mut rv = RECT { left: 190, top: y, right: 660, bottom: y + 20 };
                let mut tv = to_wide(&ver.unwrap_or_else(|| "No configurado".to_string()));
                DrawTextW(hdc, &mut tv, &mut rv, DT_LEFT | DT_SINGLELINE);
            }

            let _ = SelectObject(hdc, self.fonts.heading.into());
            let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
            let mut r4 = RECT { left: 30, top: 500, right: 500, bottom: 520 };
            let mut t4 = to_wide("Editor de Texto y Archivo Hosts");
            DrawTextW(hdc, &mut t4, &mut r4, DT_LEFT | DT_SINGLELINE);

            let ed = config().text_editor();
            let ed_label = if ed.eq_ignore_ascii_case("notepad++") {
                "Editor activo: Notepad++"
            } else {
                "Editor activo: Bloc de notas (Notepad)"
            };
            let _ = SelectObject(hdc, self.fonts.body.into());
            let _ = SetTextColor(hdc, COLORREF(MUTED_TEXT));
            let mut r_ed = RECT { left: 30, top: 530, right: 348, bottom: 552 };
            let mut t_ed = to_wide(ed_label);
            DrawTextW(hdc, &mut t_ed, &mut r_ed, DT_LEFT | DT_SINGLELINE);
        }

        SelectObject(hdc, old_pen);
        let _ = DeleteObject(pen_border.into());
        let _ = EndPaint(self.hwnd, &ps);
    }
}

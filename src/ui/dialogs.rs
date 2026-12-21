use std::mem::{size_of, zeroed};

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{PBM_SETRANGE32, PROGRESS_CLASSW};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    BS_AUTOCHECKBOX, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_SETCURSEL,
    CreateWindowExW, DestroyWindow, ES_AUTOHSCROLL, ES_NUMBER, GetDlgItem, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, HMENU, ICON_BIG, ICON_SMALL, IDC_ARROW, IsWindow,
    LBS_NOTIFY, LB_ADDSTRING, LB_RESETCONTENT, LoadCursorW, PostMessageW, RegisterClassExW,
    SW_HIDE, SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    WNDCLASSEXW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WM_SETICON, WS_BORDER, WS_CAPTION,
    WS_CHILD, WS_EX_CLIENTEDGE, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    GWLP_USERDATA,
};
use windows::core::PCWSTR;

use crate::core::config::config;
use crate::managers::live_monitor::live_monitor;
use crate::managers::php_manager::PHPManager;
use crate::managers::repositories::{ComponentKind, Repository};
use crate::ui::app::{PiruWampApp, sub_wnd_proc};
use crate::ui::ids::*;
use crate::ui::theme::{BG_COLOR, apply_win11_window_style, to_wide};

impl PiruWampApp {
    pub(super) fn center_over_main(&self, w: i32, h: i32) -> (i32, i32) {
        let mut rc: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(self.hwnd, &mut rc) }.is_ok() {
            let cx = (rc.left + rc.right) / 2;
            let cy = (rc.top + rc.bottom) / 2;
            return ((cx - w / 2).max(20), (cy - h / 2).max(20));
        }
        (220, 160)
    }

    pub(super) unsafe fn register_sub_class(&self, hinstance: HINSTANCE, cls: &[u16]) {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(sub_wnd_proc),
            hInstance: hinstance,
            hIcon: self.hicon_big,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: CreateSolidBrush(COLORREF(BG_COLOR)),
            lpszClassName: PCWSTR(cls.as_ptr()),
            hIconSm: self.hicon_small,
            ..zeroed()
        };
        RegisterClassExW(&wc);
    }

    unsafe fn apply_sub_window_style(&self, hwnd: HWND) {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *const PiruWampApp as isize);
        apply_win11_window_style(hwnd);
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(self.hicon_big.0 as isize)),
        );
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(self.hicon_small.0 as isize)),
        );
    }

    pub(super) unsafe fn get_child_text(parent: HWND, id: i32) -> String {
        let Ok(ctrl) = GetDlgItem(Some(parent), id) else {
            return String::new();
        };
        let len = GetWindowTextLengthW(ctrl);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(ctrl, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    pub(super) fn open_about_window(&mut self) {
        unsafe {
            if let Some(h) = self.hwnd_about {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(380, 210);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("Acerca de PiruWamp").as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                380,
                210,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let lbl_cls = to_wide("STATIC");
            let lines = [
                ("PiruWamp", self.fonts.heading, 18),
                ("Edicion Rust + Win32 Nativo", self.fonts.body, 46),
                ("Gestor WAMP ligero y portatil para Windows.", self.fonts.body, 72),
                ("Autor: Pirulug", self.fonts.body, 98),
            ];
            for (text, font, y) in lines {
                let lbl = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(lbl_cls.as_ptr()),
                    PCWSTR(to_wide(text).as_ptr()),
                    WS_CHILD | WS_VISIBLE,
                    20,
                    y,
                    330,
                    22,
                    Some(hwnd),
                    None,
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(lbl), WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            }

            let btn_cls = to_wide("BUTTON");
            let b_close = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Cerrar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                262,
                134,
                88,
                28,
                Some(hwnd),
                Some(HMENU(ID_ABOUT_CLOSE as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_close), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            self.hwnd_about = Some(hwnd);
        }
    }

    pub(super) fn open_ports_window(&mut self) {
        unsafe {
            if let Some(h) = self.hwnd_ports {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(380, 200);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("Configurar Puertos (Apache / MariaDB)").as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                380,
                200,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let lbl_cls = to_wide("STATIC");
            let edit_cls = to_wide("EDIT");

            let l_ap = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(to_wide("Puerto HTTP de Apache (defecto 80):").as_ptr()),
                WS_CHILD | WS_VISIBLE,
                18,
                22,
                236,
                22,
                Some(hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(l_ap), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let e_ap = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR(to_wide(&config().apache_port().to_string()).as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                262,
                18,
                88,
                26,
                Some(hwnd),
                Some(HMENU(ID_PORTS_APACHE as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(e_ap), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let l_db = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(to_wide("Puerto de MariaDB (defecto 3306):").as_ptr()),
                WS_CHILD | WS_VISIBLE,
                18,
                62,
                236,
                22,
                Some(hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(l_db), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let e_db = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR(to_wide(&config().mariadb_port().to_string()).as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                262,
                58,
                88,
                26,
                Some(hwnd),
                Some(HMENU(ID_PORTS_MARIADB as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(e_db), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let btn_cls = to_wide("BUTTON");
            let b_reset = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Restaurar 80/3306").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                18,
                114,
                128,
                28,
                Some(hwnd),
                Some(HMENU(ID_PORTS_RESET as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_reset), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let b_save = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Guardar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                172,
                114,
                88,
                28,
                Some(hwnd),
                Some(HMENU(ID_PORTS_SAVE as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_save), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let b_cancel = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Cancelar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                266,
                114,
                84,
                28,
                Some(hwnd),
                Some(HMENU(ID_PORTS_CANCEL as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_cancel), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let _ = SetFocus(Some(e_ap));
            self.hwnd_ports = Some(hwnd);
        }
    }

    pub(super) fn open_create_project_window(&mut self) {
        unsafe {
            if let Some(h) = self.hwnd_create_proj {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(360, 170);
            let title = to_wide("Crear Proyecto");
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                360,
                170,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let lbl_cls = to_wide("STATIC");
            let lbl_txt = to_wide("Nombre del proyecto (ej. miweb):");
            let lbl = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(lbl_txt.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                16,
                16,
                310,
                20,
                Some(hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(lbl), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let edit_cls = to_wide("EDIT");
            let edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(0x0080),
                16,
                42,
                312,
                26,
                Some(hwnd),
                Some(HMENU(ID_CREATE_PROJ_EDIT as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(edit), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let btn_cls = to_wide("BUTTON");
            let b_ok = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Crear").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                156,
                84,
                80,
                28,
                Some(hwnd),
                Some(HMENU(ID_CREATE_PROJ_OK as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_ok), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let b_cancel = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Cancelar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                246,
                84,
                82,
                28,
                Some(hwnd),
                Some(HMENU(ID_CREATE_PROJ_CANCEL as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_cancel), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
            let _ = SetFocus(Some(edit));
            self.hwnd_create_proj = Some(hwnd);
        }
    }

    pub(super) fn open_project_config_window(&mut self, project_name: &str) {
        self.proj_config_target = Some(project_name.to_string());
        unsafe {
            if let Some(h) = self.hwnd_proj_config {
                if IsWindow(Some(h)).as_bool() {
                    let _ = DestroyWindow(h);
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(472, 360);
            let title = to_wide(&format!("Configurar Proyecto: {}", project_name));
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                472,
                360,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let lbl_cls = to_wide("STATIC");
            let lbl_txt = to_wide("Subcarpeta DocumentRoot (ej. public para Laravel, vacio = raiz):");
            let lbl = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(lbl_txt.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                16,
                14,
                424,
                20,
                Some(hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(lbl), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let current_sub = config().get_project_docroot(project_name);
            let edit_cls = to_wide("EDIT");
            let edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR(to_wide(&current_sub).as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(0x0080),
                16,
                40,
                424,
                26,
                Some(hwnd),
                Some(HMENU(ID_PROJ_CFG_SUBPATH as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(edit), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let btn_cls = to_wide("BUTTON");
            let presets = [
                ("Raiz (/)", ID_PROJ_CFG_PRESET_ROOT, 16, 90),
                ("public (Laravel)", ID_PROJ_CFG_PRESET_PUBLIC, 114, 130),
                ("web", ID_PROJ_CFG_PRESET_WEB, 252, 70),
            ];
            for (lbl, id, x, w) in presets {
                let b = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(to_wide(lbl).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    x,
                    76,
                    w,
                    26,
                    Some(hwnd),
                    Some(HMENU(id as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
            }

            let b_save = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Guardar DocumentRoot").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                16,
                112,
                166,
                28,
                Some(hwnd),
                Some(HMENU(ID_PROJ_CFG_SAVE as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_save), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let lbl_tools = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(to_wide("Herramientas y Acceso Rapido:").as_ptr()),
                WS_CHILD | WS_VISIBLE,
                16,
                154,
                300,
                20,
                Some(hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(lbl_tools), WM_SETFONT, WPARAM(self.fonts.heading.0 as usize), LPARAM(1));

            let tool_btns = [
                ("Abrir Carpeta", ID_PROJ_CFG_OPEN_DIR, 16, 102),
                ("Terminal (PHP)", ID_PROJ_CFG_TERMINAL, 124, 108),
                ("VS Code", ID_PROJ_CFG_VSCODE, 238, 86),
                ("Abrir HTTPS", ID_PROJ_CFG_HTTPS, 330, 110),
            ];
            for (lbl, id, x, w) in tool_btns {
                let b = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(to_wide(lbl).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    x,
                    180,
                    w,
                    28,
                    Some(hwnd),
                    Some(HMENU(id as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
            }

            let lbl_db = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(to_wide("Base de Datos y Gestion del Proyecto:").as_ptr()),
                WS_CHILD | WS_VISIBLE,
                16,
                222,
                340,
                20,
                Some(hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(lbl_db), WM_SETFONT, WPARAM(self.fonts.heading.0 as usize), LPARAM(1));

            let db_btns = [
                ("Backup SQL", ID_PROJ_CFG_BACKUP_SQL, 16, 108),
                ("Restaurar SQL", ID_PROJ_CFG_RESTORE_SQL, 130, 112),
                ("Eliminar Proyecto", ID_PROJ_CFG_DELETE, 248, 122),
            ];
            for (lbl, id, x, w) in db_btns {
                let b = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(to_wide(lbl).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    x,
                    248,
                    w,
                    28,
                    Some(hwnd),
                    Some(HMENU(id as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
            }

            let b_cancel = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Cerrar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                352,
                286,
                88,
                28,
                Some(hwnd),
                Some(HMENU(ID_PROJ_CFG_CANCEL as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_cancel), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let _ = SetFocus(Some(edit));
            self.hwnd_proj_config = Some(hwnd);
        }
    }

    pub(super) fn open_extensions_window(&mut self) {
        self.ext_list = PHPManager::get_extensions();
        unsafe {
            if let Some(h) = self.hwnd_extensions {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    self.refresh_extensions_list();
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(420, 420);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("Extensiones de PHP").as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                420,
                420,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let edit_cls = to_wide("EDIT");
            let edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                14,
                14,
                290,
                26,
                Some(hwnd),
                Some(HMENU(ID_EXT_FILTER as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(edit), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let btn_cls = to_wide("BUTTON");
            let b_rel = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Recargar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                312,
                14,
                82,
                26,
                Some(hwnd),
                Some(HMENU(ID_EXT_RELOAD as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_rel), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let lb_cls = to_wide("LISTBOX");
            let lb = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(lb_cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_BORDER | WINDOW_STYLE(LBS_NOTIFY as u32),
                14,
                50,
                380,
                284,
                Some(hwnd),
                Some(HMENU(ID_EXT_LIST as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(lb), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let b_tog = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Activar / Desactivar Seleccionada").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                14,
                342,
                380,
                28,
                Some(hwnd),
                Some(HMENU(ID_EXT_TOGGLE as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_tog), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            self.hwnd_extensions = Some(hwnd);
            self.refresh_extensions_list();
        }
    }

    pub(super) fn refresh_extensions_list(&mut self) {
        let Some(hwnd) = self.hwnd_extensions else { return };
        unsafe {
            let filter = Self::get_child_text(hwnd, ID_EXT_FILTER as i32).to_lowercase();
            let Ok(lb) = GetDlgItem(Some(hwnd), ID_EXT_LIST as i32) else {
                return;
            };
            let _ = SendMessageW(lb, LB_RESETCONTENT, None, None);
            self.ext_filtered.clear();
            for (name, enabled) in &self.ext_list {
                if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                    continue;
                }
                self.ext_filtered.push((name.clone(), *enabled));
                let mark = if *enabled { "[Activa] " } else { "[Inactiva] " };
                let w = to_wide(&format!("{}{}", mark, name));
                let _ = SendMessageW(lb, LB_ADDSTRING, None, Some(LPARAM(w.as_ptr() as isize)));
            }
        }
    }

    pub(super) fn open_insights_window(&mut self) {
        unsafe {
            if let Some(h) = self.hwnd_insights {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    self.refresh_insights_list();
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(660, 460);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("PiruWamp Insights - Monitor en Vivo").as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                660,
                460,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let btn_cls = to_wide("BUTTON");
            let filters = [
                ("ALL", ID_INS_ALL, 14, 54),
                ("HTTP", ID_INS_HTTP, 74, 60),
                ("LOG", ID_INS_LOG, 140, 56),
                ("QUERY", ID_INS_QUERY, 202, 66),
                ("DUMP", ID_INS_DUMP, 274, 60),
            ];
            for (lbl, id, x, w) in filters {
                let b = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(to_wide(lbl).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    x,
                    14,
                    w,
                    26,
                    Some(hwnd),
                    Some(HMENU(id as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
            }

            let b_clr = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Limpiar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                432,
                14,
                76,
                26,
                Some(hwnd),
                Some(HMENU(ID_INS_CLEAR as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_clr), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let mon_txt = if live_monitor().is_running() {
                "Detener Monitor"
            } else {
                "Iniciar Monitor"
            };
            let b_tog = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide(mon_txt).as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                516,
                14,
                118,
                26,
                Some(hwnd),
                Some(HMENU(ID_INS_TOGGLE as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_tog), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let lb_cls = to_wide("LISTBOX");
            let lb = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(lb_cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_BORDER | WINDOW_STYLE(LBS_NOTIFY as u32),
                14,
                50,
                620,
                220,
                Some(hwnd),
                Some(HMENU(ID_INS_LIST as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(lb), WM_SETFONT, WPARAM(self.fonts.mono.0 as usize), LPARAM(1));

            let edit_cls = to_wide("EDIT");
            let det = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_VSCROLL | WINDOW_STYLE(0x0004 | 0x0040 | 0x0800),
                14,
                280,
                620,
                130,
                Some(hwnd),
                Some(HMENU(ID_INS_DETAILS as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(det), WM_SETFONT, WPARAM(self.fonts.mono.0 as usize), LPARAM(1));

            self.hwnd_insights = Some(hwnd);
            self.refresh_insights_list();
        }
    }

    pub(super) fn refresh_insights_list(&mut self) {
        let Some(hwnd) = self.hwnd_insights else { return };
        unsafe {
            let Ok(lb) = GetDlgItem(Some(hwnd), ID_INS_LIST as i32) else {
                return;
            };
            let _ = SendMessageW(lb, LB_RESETCONTENT, None, None);
            let events = live_monitor().get_events();
            self.insights_events.clear();
            for evt in events.into_iter().rev() {
                if self.insights_filter != "ALL" && evt.event_type != self.insights_filter {
                    continue;
                }
                let line = format!("[{}] [{}] {}", evt.time, evt.badge, evt.title);
                self.insights_events.push(evt);
                let w = to_wide(&line);
                let _ = SendMessageW(lb, LB_ADDSTRING, None, Some(LPARAM(w.as_ptr() as isize)));
            }
        }
    }

    pub(super) fn open_repo_window(&mut self, kind: ComponentKind) {
        self.repo_kind = Some(kind);
        let title = match kind {
            ComponentKind::Apache => "Gestor de Versiones de Apache",
            ComponentKind::Php => "Gestor de Versiones de PHP",
            ComponentKind::MariaDb => "Gestor de Versiones de MariaDB",
            ComponentKind::PostgreSql => "Gestor de Versiones de PostgreSQL",
            ComponentKind::Redis => "Gestor de Versiones de Redis",
            ComponentKind::PhpMyAdmin => "Gestor de Versiones de phpMyAdmin",
            ComponentKind::Mailpit => "Gestor de Versiones de Mailpit",
        };
        unsafe {
            if let Some(h) = self.hwnd_repo {
                if IsWindow(Some(h)).as_bool() {
                    let _ = DestroyWindow(h);
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let height = if kind == ComponentKind::Php { 440 } else { 350 };
            let (px, py) = self.center_over_main(520, height);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide(title).as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                520,
                height,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let btn_cls = to_wide("BUTTON");
            let b_ref = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Actualizar lista").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                374,
                12,
                120,
                26,
                Some(hwnd),
                Some(HMENU(ID_REPO_REFRESH as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_ref), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let lb_cls = to_wide("LISTBOX");
            let lb = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(lb_cls.as_ptr()),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WS_VSCROLL | WS_BORDER | WINDOW_STYLE(LBS_NOTIFY as u32),
                14,
                46,
                480,
                190,
                Some(hwnd),
                Some(HMENU(ID_REPO_LIST as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(lb), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let b_act = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Activar / Descargar e Instalar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                14,
                244,
                240,
                28,
                Some(hwnd),
                Some(HMENU(ID_REPO_ACTION as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_act), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            let pb = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PROGRESS_CLASSW,
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE,
                264,
                248,
                230,
                20,
                Some(hwnd),
                Some(HMENU(ID_REPO_PROGRESS as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = SendMessageW(pb, PBM_SETRANGE32, Some(WPARAM(0)), Some(LPARAM(100)));

            let lbl_cls_st = to_wide("STATIC");
            let st_repo = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls_st.as_ptr()),
                PCWSTR(to_wide("Listo. Selecciona una version para instalar, actualizar o activar.").as_ptr()),
                WS_CHILD | WS_VISIBLE,
                14,
                278,
                480,
                18,
                Some(hwnd),
                Some(HMENU(ID_REPO_STATUS as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(st_repo), WM_SETFONT, WPARAM(self.fonts.small.0 as usize), LPARAM(1));

            if kind == ComponentKind::Php {
                let (up, mem) = PHPManager::get_php_limits();
                let lbl_cls = to_wide("STATIC");
                let l_up = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(lbl_cls.as_ptr()),
                    PCWSTR(to_wide("upload_max (MB):").as_ptr()),
                    WS_CHILD | WS_VISIBLE,
                    14,
                    308,
                    120,
                    20,
                    Some(hwnd),
                    None,
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(l_up), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

                let edit_cls = to_wide("EDIT");
                let e_up = CreateWindowExW(
                    WS_EX_CLIENTEDGE,
                    PCWSTR(edit_cls.as_ptr()),
                    PCWSTR(to_wide(&up.to_string()).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    136,
                    306,
                    70,
                    24,
                    Some(hwnd),
                    Some(HMENU(ID_REPO_PHP_UP as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(e_up), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

                let l_mem = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(lbl_cls.as_ptr()),
                    PCWSTR(to_wide("memory_limit (MB):").as_ptr()),
                    WS_CHILD | WS_VISIBLE,
                    220,
                    308,
                    126,
                    20,
                    Some(hwnd),
                    None,
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(l_mem), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

                let e_mem = CreateWindowExW(
                    WS_EX_CLIENTEDGE,
                    PCWSTR(edit_cls.as_ptr()),
                    PCWSTR(to_wide(&mem.to_string()).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    350,
                    306,
                    70,
                    24,
                    Some(hwnd),
                    Some(HMENU(ID_REPO_PHP_MEM as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(e_mem), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

                let b_save = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(to_wide("Guardar Limites").as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    14,
                    344,
                    140,
                    28,
                    Some(hwnd),
                    Some(HMENU(ID_REPO_PHP_SAVE as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b_save), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

                let im_installed = PHPManager::is_imagick_installed();
                let b_im = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(
                        to_wide(if im_installed {
                            "PECL Imagick: Instalado"
                        } else {
                            "Instalar Imagick"
                        })
                        .as_ptr(),
                    ),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                    168,
                    344,
                    180,
                    28,
                    Some(hwnd),
                    Some(HMENU(ID_REPO_PHP_IMAGICK as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b_im), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
                let _ = EnableWindow(b_im, !im_installed);
            }

            self.hwnd_repo = Some(hwnd);
            self.refresh_repo_list();
        }
    }

    pub(super) fn refresh_repo_list(&mut self) {
        let (Some(hwnd), Some(kind)) = (self.hwnd_repo, self.repo_kind) else {
            return;
        };
        let mut available = Repository::load_available_versions(kind);
        let installed = Repository::get_installed_versions(kind);
        for inst in &installed {
            available.entry(inst.clone()).or_default();
        }
        let active = match kind {
            ComponentKind::Apache => config().active_apache_version(),
            ComponentKind::Php => config().active_php_version(),
            ComponentKind::MariaDb => config().active_mariadb_version(),
            ComponentKind::PostgreSql => config().active_postgresql_version(),
            ComponentKind::Redis => config().active_redis_version(),
            ComponentKind::PhpMyAdmin => config().active_phpmyadmin_version(),
            ComponentKind::Mailpit => config().active_mailpit_version(),
        };

        self.repo_items.clear();
        unsafe {
            let Ok(lb) = GetDlgItem(Some(hwnd), ID_REPO_LIST as i32) else {
                return;
            };
            let _ = SendMessageW(lb, LB_RESETCONTENT, None, None);

            if kind == ComponentKind::Php {
                // Agrupar por rama minor (8.6, 8.5, 8.4...) para mantener una sola version por rama
                let mut branches: std::collections::BTreeMap<(u32, u32), (String, Option<(String, String)>, Option<String>)> =
                    std::collections::BTreeMap::new();

                let parse_bm = |b: &str| -> (u32, u32) {
                    let mut it = b.split('.');
                    (
                        it.next().and_then(|s| s.parse().ok()).unwrap_or(0),
                        it.next().and_then(|s| s.parse().ok()).unwrap_or(0),
                    )
                };

                for (name, url) in available {
                    if let Some(br) = Repository::php_branch(&name) {
                        let key = parse_bm(&br);
                        let entry = branches.entry(key).or_insert((br, None, None));
                        if !url.is_empty() {
                            entry.1 = Some((name.clone(), url));
                        }
                        if installed.contains(&name) {
                            entry.2 = Some(name);
                        }
                    }
                }

                for (_, (br, latest_opt, inst_opt)) in branches.into_iter().rev() {
                    let (target_name, target_url, is_inst, is_act, line) = match (latest_opt, inst_opt) {
                        (Some((lat_name, lat_url)), Some(inst_name)) if inst_name != lat_name => {
                            let is_active_branch = active.as_deref() == Some(inst_name.as_str());
                            let tag = if is_active_branch {
                                "[Activa - Actualizar]"
                            } else {
                                "[Actualizar]"
                            };
                            (
                                lat_name.clone(),
                                lat_url,
                                false,
                                false,
                                format!("{}  ({} -> {})  {}", br, inst_name, lat_name, tag),
                            )
                        }
                        (Some((lat_name, lat_url)), Some(inst_name)) => {
                            let is_act = active.as_deref() == Some(inst_name.as_str());
                            let tag = if is_act { "[Activo]" } else { "[Instalado]" };
                            (
                                inst_name,
                                lat_url,
                                true,
                                is_act,
                                format!("{}  ({})  {}", br, lat_name, tag),
                            )
                        }
                        (Some((lat_name, lat_url)), None) => (
                            lat_name.clone(),
                            lat_url,
                            false,
                            false,
                            format!("{}  ({})  [Disponible]", br, lat_name),
                        ),
                        (None, Some(inst_name)) => {
                            let is_act = active.as_deref() == Some(inst_name.as_str());
                            let tag = if is_act { "[Activo]" } else { "[Instalado]" };
                            (
                                inst_name.clone(),
                                String::new(),
                                true,
                                is_act,
                                format!("{}  ({})  {}", br, inst_name, tag),
                            )
                        }
                        (None, None) => continue,
                    };
                    self.repo_items
                        .push((target_name, target_url, is_inst, is_act));
                    let w = to_wide(&line);
                    let _ = SendMessageW(lb, LB_ADDSTRING, None, Some(LPARAM(w.as_ptr() as isize)));
                }
            } else {
                for (name, url) in available {
                    let is_inst = installed.contains(&name);
                    let is_act = active.as_deref() == Some(name.as_str());
                    let is_pma_snapshot = kind == ComponentKind::PhpMyAdmin
                        && name.to_lowercase().contains("snapshot")
                        && !url.is_empty();
                    let (tag, push_inst, push_act) = if is_pma_snapshot && is_act {
                        ("[Activo - Actualizar Snapshot]", false, false)
                    } else if is_pma_snapshot && is_inst {
                        ("[Instalado - Actualizar Snapshot]", false, false)
                    } else if is_act {
                        ("[Activo]", is_inst, is_act)
                    } else if is_inst {
                        ("[Instalado]", is_inst, is_act)
                    } else {
                        ("[Disponible]", is_inst, is_act)
                    };
                    let line = format!("{}  {}", name, tag);
                    self.repo_items.push((name, url, push_inst, push_act));
                    let w = to_wide(&line);
                    let _ = SendMessageW(lb, LB_ADDSTRING, None, Some(LPARAM(w.as_ptr() as isize)));
                }
            }
        }
    }

    pub(super) fn open_setup_window(&mut self) {
        unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let height = 140 + (self.setup_options.len() as i32 * 36);
            let (px, py) = self.center_over_main(460, height);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("Asistente de Configuracion Inicial").as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_VISIBLE,
                px,
                py,
                460,
                height,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let lbl_cls = to_wide("STATIC");
            let combo_cls = to_wide("COMBOBOX");
            let mut y = 16;
            for (idx, opt) in self.setup_options.iter().enumerate() {
                let l = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(lbl_cls.as_ptr()),
                    PCWSTR(to_wide(opt.title).as_ptr()),
                    WS_CHILD | WS_VISIBLE,
                    16,
                    y + 4,
                    160,
                    22,
                    Some(hwnd),
                    None,
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(l), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

                let cb = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(combo_cls.as_ptr()),
                    PCWSTR::null(),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_VSCROLL,
                    184,
                    y,
                    246,
                    200,
                    Some(hwnd),
                    Some(HMENU((ID_SETUP_COMBO_BASE + idx) as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(cb), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

                let mut sel_idx = 0usize;
                for (vi, ver) in opt.versions.iter().enumerate() {
                    if ver == &opt.selected {
                        sel_idx = vi;
                    }
                    let txt = if opt.installed.contains(ver) {
                        format!("{} (Instalado)", ver)
                    } else {
                        ver.clone()
                    };
                    let w = to_wide(&txt);
                    let _ = SendMessageW(cb, CB_ADDSTRING, None, Some(LPARAM(w.as_ptr() as isize)));
                }
                let _ = SendMessageW(cb, CB_SETCURSEL, Some(WPARAM(sel_idx)), None);
                y += 36;
            }

            let st = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(to_wide("Listo para instalar.").as_ptr()),
                WS_CHILD | WS_VISIBLE,
                16,
                y,
                414,
                20,
                Some(hwnd),
                Some(HMENU(ID_SETUP_STATUS as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(st), WM_SETFONT, WPARAM(self.fonts.small.0 as usize), LPARAM(1));

            let pb = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PROGRESS_CLASSW,
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE,
                16,
                y + 24,
                260,
                22,
                Some(hwnd),
                Some(HMENU(ID_SETUP_PROGRESS as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = SendMessageW(pb, PBM_SETRANGE32, Some(WPARAM(0)), Some(LPARAM(100)));

            let btn_cls = to_wide("BUTTON");
            let b_inst = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(btn_cls.as_ptr()),
                PCWSTR(to_wide("Descargar e Instalar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                286,
                y + 20,
                144,
                28,
                Some(hwnd),
                Some(HMENU(ID_SETUP_INSTALL as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(b_inst), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));

            self.hwnd_setup = Some(hwnd);
        }
    }

    pub(super) fn open_settings_window(&mut self) {
        unsafe {
            if let Some(h) = self.hwnd_settings {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    self.sync_prefs_tab();
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            self.register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(556, 446);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("Preferencias").as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                556,
                446,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            self.apply_sub_window_style(hwnd);

            let lbl_cls = to_wide("STATIC");
            let edit_cls = to_wide("EDIT");
            let btn_cls = to_wide("BUTTON");
            let cfg = config();

            let add_lbl = |text: &str,
                           x: i32,
                           y: i32,
                           w: i32,
                           h: i32,
                           font: windows::Win32::Graphics::Gdi::HFONT| {
                let st = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(lbl_cls.as_ptr()),
                    PCWSTR(to_wide(text).as_ptr()),
                    WS_CHILD | WS_VISIBLE,
                    x,
                    y,
                    w,
                    h,
                    Some(hwnd),
                    None,
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(st), WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
                st
            };

            let add_btn = |text: &str, id: usize, x: i32, y: i32, w: i32, h: i32, def: bool| {
                let style = WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WINDOW_STYLE(if def { BS_DEFPUSHBUTTON as u32 } else { BS_PUSHBUTTON as u32 });
                let b = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(to_wide(text).as_ptr()),
                    style,
                    x,
                    y,
                    w,
                    h,
                    Some(hwnd),
                    Some(HMENU(id as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
                b
            };

            let add_chk = |text: &str, id: usize, x: i32, y: i32, w: i32, checked: bool| {
                let b = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(btn_cls.as_ptr()),
                    PCWSTR(to_wide(text).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                    x,
                    y,
                    w,
                    22,
                    Some(hwnd),
                    Some(HMENU(id as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(b), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
                let _ = SendMessageW(b, 0x00F1, Some(WPARAM(if checked { 1 } else { 0 })), None);
                b
            };

            let add_num_edit = |val: u16, id: usize, x: i32, y: i32, w: i32| {
                let ed = CreateWindowExW(
                    WS_EX_CLIENTEDGE,
                    PCWSTR(edit_cls.as_ptr()),
                    PCWSTR(to_wide(&val.to_string()).as_ptr()),
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_NUMBER as u32),
                    x,
                    y,
                    w,
                    24,
                    Some(hwnd),
                    Some(HMENU(id as _)),
                    Some(hinstance),
                    None,
                )
                .unwrap_or_default();
                let _ = PostMessageW(Some(ed), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
                ed
            };

            // Top Tabs (General / Servicios & Puertos / Mail Catcher)
            self.prefs_tab = 0;
            add_btn("General", ID_PREF_TAB_GENERAL, 16, 12, 110, 28, true);
            add_btn("Servicios & Puertos", ID_PREF_TAB_SERVICES, 132, 12, 156, 28, false);
            add_btn("Mail Catcher", ID_PREF_TAB_MAIL, 294, 12, 130, 28, false);

            self.prefs_tab_general.clear();
            self.prefs_tab_services.clear();
            self.prefs_tab_mail.clear();

            // --- Tab 0: General ---
            self.prefs_tab_general.push(add_chk(
                "Minimizar a la bandeja al cerrar",
                ID_PREF_CHK_MINIMIZE_TRAY,
                20,
                56,
                320,
                self.minimize_to_tray,
            ));
            self.prefs_tab_general.push(add_chk(
                "Ejecutar minimizado en bandeja",
                ID_PREF_CHK_START_MIN,
                20,
                84,
                320,
                self.start_minimized,
            ));
            self.prefs_tab_general.push(add_chk(
                "Iniciar Todo automáticamente al abrir PiruWamp",
                ID_PREF_CHK_AUTO_START,
                20,
                112,
                360,
                cfg.auto_start_services(),
            ));

            self.prefs_tab_general.push(add_lbl(
                "Root Documentos (www):",
                20,
                148,
                300,
                18,
                self.fonts.heading,
            ));
            let ed_www = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                PCWSTR(edit_cls.as_ptr()),
                PCWSTR(to_wide(&cfg.www_path().display().to_string()).as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                20,
                170,
                500,
                26,
                Some(hwnd),
                Some(HMENU(ID_LOC_WWW_EDIT as _)),
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            let _ = PostMessageW(Some(ed_www), WM_SETFONT, WPARAM(self.fonts.body.0 as usize), LPARAM(1));
            self.prefs_tab_general.push(ed_www);

            self.prefs_tab_general.push(add_btn("Aplicar carpeta", ID_LOC_WWW_APPLY, 20, 202, 126, 26, false));
            self.prefs_tab_general.push(add_btn("Restaurar", ID_LOC_WWW_RESTORE, 152, 202, 96, 26, false));
            self.prefs_tab_general.push(add_btn("Abrir www", ID_LOC_WWW_OPEN, 254, 202, 96, 26, false));

            self.prefs_tab_general.push(add_lbl(
                &format!("Data Dir (MariaDB): {}", cfg.data_path().display()),
                0,
                242,
                500,
                18,
                self.fonts.small,
            ));
            self.prefs_tab_general.push(add_lbl(
                &format!("Raíz PiruWamp: {}", cfg.wamp_root_str()),
                0,
                260,
                500,
                18,
                self.fonts.small,
            ));
            self.prefs_tab_general.push(add_btn("Abrir Raíz", ID_LOC_OPEN_ROOT, 20, 282, 108, 26, false));
            self.prefs_tab_general.push(add_btn("Abrir Datos", ID_LOC_OPEN_DATA, 134, 282, 108, 26, false));
            self.prefs_tab_general.push(add_btn("Abrir Tmp", ID_LOC_OPEN_TMP, 248, 282, 100, 26, false));

            self.prefs_tab_general.push(add_lbl(
                &format!("Editor ({}) y Virtual Hosts (*.test)", cfg.text_editor()),
                0,
                320,
                400,
                18,
                self.fonts.heading,
            ));
            self.prefs_tab_general.push(add_btn("Usar Notepad", ID_LOC_EDITOR_NOTEPAD, 20, 344, 114, 26, false));
            self.prefs_tab_general.push(add_btn("Usar Notepad++", ID_LOC_EDITOR_NPP, 140, 344, 126, 26, false));
            self.prefs_tab_general.push(add_btn("Abrir Hosts", ID_LOC_OPEN_HOSTS, 272, 344, 110, 26, false));

            // --- Tab 1: Servicios & Puertos ---
            self.prefs_tab_services.push(add_lbl(
                "Puertos de Servicios",
                20,
                56,
                300,
                20,
                self.fonts.heading,
            ));
            self.prefs_tab_services.push(add_lbl("Apache HTTP:", 24, 92, 130, 20, self.fonts.body));
            self.prefs_tab_services.push(add_num_edit(cfg.apache_port(), ID_PREF_APACHE_PORT, 160, 88, 86));
            self.prefs_tab_services.push(add_lbl("SSL: 443", 260, 92, 74, 20, self.fonts.small));
            self.prefs_tab_services.push(add_btn("Habilitar / Regenerar SSL", IDM_APACHE_SSL, 342, 87, 178, 26, false));

            self.prefs_tab_services.push(add_lbl("MariaDB / MySQL:", 24, 132, 130, 20, self.fonts.body));
            self.prefs_tab_services.push(add_num_edit(cfg.mariadb_port(), ID_PREF_MARIADB_PORT, 160, 128, 86));

            self.prefs_tab_services.push(add_lbl("PostgreSQL:", 260, 132, 84, 20, self.fonts.body));
            self.prefs_tab_services.push(add_num_edit(cfg.postgresql_port(), ID_PREF_POSTGRES_PORT, 350, 128, 86));

            self.prefs_tab_services.push(add_lbl("Redis:", 24, 172, 130, 20, self.fonts.body));
            self.prefs_tab_services.push(add_num_edit(cfg.redis_port(), ID_PREF_REDIS_PORT, 160, 168, 86));

            self.prefs_tab_services.push(add_lbl("Mailpit SMTP:", 24, 212, 130, 20, self.fonts.body));
            self.prefs_tab_services.push(add_num_edit(cfg.mailpit_smtp_port(), ID_PREF_MAILPIT_SMTP, 160, 208, 86));
            self.prefs_tab_services.push(add_lbl("Web UI:", 260, 212, 60, 20, self.fonts.body));
            self.prefs_tab_services.push(add_num_edit(cfg.mailpit_ui_port(), ID_PREF_MAILPIT_UI, 326, 208, 86));

            self.prefs_tab_services.push(add_lbl(
                "Nota: Si algún servicio está activo, se reiniciará automáticamente para aplicar los cambios.",
                20,
                252,
                500,
                36,
                self.fonts.small,
            ));
            self.prefs_tab_services.push(add_btn("Guardar y Aplicar Puertos", ID_PREF_PORTS_SAVE, 20, 296, 196, 30, false));
            self.prefs_tab_services.push(add_btn("Restaurar por defecto", ID_PREF_PORTS_RESET, 224, 296, 164, 30, false));

            // --- Tab 2: Mail Catcher (Mailpit) ---
            let mp_state = if self.mailpit.is_running() { "Activo" } else { "Detenido" };
            let mp_ver = cfg.active_mailpit_version().unwrap_or_else(|| "No instalado".to_string());
            self.prefs_tab_mail.push(add_lbl(
                "Mail Catcher integrado (Mailpit)",
                20,
                56,
                320,
                20,
                self.fonts.heading,
            ));
            self.prefs_tab_mail.push(add_lbl(
                &format!("Estado: {}   |   Versión: {}", mp_state, mp_ver),
                0,
                88,
                480,
                20,
                self.fonts.body,
            ));
            self.prefs_tab_mail.push(add_lbl(
                &format!("Servidor SMTP: 127.0.0.1:{}", cfg.mailpit_smtp_port()),
                0,
                118,
                480,
                20,
                self.fonts.body,
            ));
            self.prefs_tab_mail.push(add_lbl(
                &format!("Bandeja Web: http://127.0.0.1:{}", cfg.mailpit_ui_port()),
                0,
                144,
                480,
                20,
                self.fonts.body,
            ));
            self.prefs_tab_mail.push(add_lbl(
                "Al iniciar Mailpit, PiruWamp configura automáticamente SMTP, smtp_port y sendmail_path en php.ini.",
                0,
                178,
                500,
                36,
                self.fonts.small,
            ));
            self.prefs_tab_mail.push(add_btn("Iniciar / Detener Mailpit", IDM_MAILPIT_TOGGLE, 20, 226, 176, 30, false));
            self.prefs_tab_mail.push(add_btn("Abrir Bandeja Web", IDM_MAILPIT_WEB, 204, 226, 150, 30, false));
            self.prefs_tab_mail.push(add_btn("Versiones de Mailpit", IDM_MAILPIT_VERSIONS, 362, 226, 158, 30, false));

            add_btn("Cerrar", ID_LOC_CLOSE, 424, 374, 100, 28, false);

            self.hwnd_settings = Some(hwnd);
            self.sync_prefs_tab();
        }
    }

    pub(super) unsafe fn sync_prefs_tab(&self) {
        let show0 = if self.prefs_tab == 0 { SW_SHOW } else { SW_HIDE };
        let show1 = if self.prefs_tab == 1 { SW_SHOW } else { SW_HIDE };
        let show2 = if self.prefs_tab == 2 { SW_SHOW } else { SW_HIDE };
        for &h in &self.prefs_tab_general {
            let _ = ShowWindow(h, show0);
        }
        for &h in &self.prefs_tab_services {
            let _ = ShowWindow(h, show1);
        }
        for &h in &self.prefs_tab_mail {
            let _ = ShowWindow(h, show2);
        }
    }
}

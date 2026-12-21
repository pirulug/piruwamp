use std::collections::BTreeMap;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, SetTextColor};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Controls::{
    EM_SETSEL, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
    PBM_SETPOS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BS_DEFPUSHBUTTON, BS_ICON, BS_PUSHBUTTON, CBS_DROPDOWNLIST, CB_ADDSTRING,
    CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CheckMenuItem, CreateMenu, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DeleteMenu, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
    GetDlgItem, GetMenuItemCount, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowTextLengthW, HICON, HMENU, ICON_BIG, ICON_SMALL, IDC_ARROW, IDI_APPLICATION, IDYES,
    IMAGE_ICON, IsIconic, LB_GETCURSEL, LR_DEFAULTSIZE, LR_LOADFROMFILE, LoadCursorW, LoadIconW,
    LoadImageW, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO,
    MF_BYPOSITION, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SM_CXICON, SM_CXSCREEN, SM_CXSMICON,
    SM_CYICON, SM_CYSCREEN, SM_CYSMICON, SW_HIDE, SW_RESTORE, SW_SHOW, SendMessageW,
    SetForegroundWindow, SetMenu, SetTimer, SetWindowLongPtrW, SetWindowTextW, ShowWindow,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_PAINT, WM_SETFONT, WM_SETICON, WM_TIMER,
    WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::PCWSTR;

use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{
    is_port_in_use, open_file_in_editor, open_in_vscode, open_path_in_shell, open_terminal_in_dir,
};
use crate::managers::live_monitor::{MonitorEvent, live_monitor};
use crate::managers::php_manager::PHPManager;
use crate::managers::repositories::{ComponentKind, Repository};
use crate::managers::setup_manager::{ServiceOption, SetupManager};
use crate::managers::vhost::VHostManager;
use crate::services::apache::ApacheService;
use crate::services::mailpit::MailpitService;
use crate::services::mariadb::MariaDBService;
use crate::services::postgresql::PostgreSQLService;
use crate::services::redis::RedisService;
use crate::ui::icons::UiIcons;
use crate::ui::ids::*;
use crate::ui::theme::{
    BG_COLOR, PANEL_COLOR, TEXT_COLOR, UiFonts, apply_win11_window_style, to_wide,
};
use crate::ui::tray_icon::{TrayCommand, TrayIconManager, WM_TRAY_WAKE};

pub struct PiruWampApp {
    pub(super) hwnd: HWND,
    pub(super) fonts: UiFonts,
    pub(super) icons: UiIcons,
    pub(super) hicon_big: HICON,
    pub(super) hicon_small: HICON,
    pub(super) in_modal: bool,

    pub(super) apache: Arc<ApacheService>,
    pub(super) mariadb: Arc<MariaDBService>,
    pub(super) postgresql: Arc<PostgreSQLService>,
    pub(super) redis: Arc<RedisService>,
    pub(super) mailpit: Arc<MailpitService>,
    pub(super) apache_running: Arc<AtomicBool>,
    pub(super) mariadb_running: Arc<AtomicBool>,
    pub(super) postgresql_running: Arc<AtomicBool>,
    pub(super) redis_running: Arc<AtomicBool>,
    pub(super) service_busy: Arc<AtomicBool>,
    pub(super) status_refresh_running: Arc<AtomicBool>,
    pub(super) pending_alert: Arc<Mutex<Option<(String, String)>>>,
    pub(super) last_status_check: Instant,
    pub(super) last_ui_state: (bool, bool, bool, bool, bool, bool),

    pub(super) tray: TrayIconManager,
    pub(super) tray_rx: Receiver<TrayCommand>,
    pub(super) tray_notified: bool,
    pub(super) should_quit: bool,

    pub(super) logs: Vec<String>,
    pub(super) projects: Vec<String>,
    pub(super) minimize_to_tray: bool,
    pub(super) start_minimized: bool,

    pub(super) menu_bar: HMENU,
    pub(super) sys_menu: HMENU,
    pub(super) proj_menu: HMENU,
    pub(super) mailpit_menu: HMENU,
    pub(super) btn_hosts: HWND,
    pub(super) btn_about: HWND,
    pub(super) btn_settings: HWND,
    pub(super) btn_apache_toggle: HWND,
    pub(super) btn_apache_restart: HWND,
    pub(super) btn_mariadb_toggle: HWND,
    pub(super) btn_postgres_toggle: HWND,
    pub(super) btn_postgres_web: HWND,
    pub(super) btn_redis_toggle: HWND,
    pub(super) btn_mailpit_toggle: HWND,
    pub(super) btn_mailpit_web: HWND,
    pub(super) btn_qa_both: HWND,
    pub(super) btn_qa_localhost: HWND,
    pub(super) btn_qa_pma: HWND,
    pub(super) btn_qa_root: HWND,
    pub(super) btn_qa_create: HWND,
    pub(super) combo_projects: HWND,
    pub(super) btn_proj_open: HWND,
    pub(super) btn_proj_config: HWND,
    pub(super) edit_console: HWND,

    pub(super) hwnd_create_proj: Option<HWND>,
    pub(super) hwnd_extensions: Option<HWND>,
    pub(super) ext_list: Vec<(String, bool)>,
    pub(super) ext_filtered: Vec<(String, bool)>,

    pub(super) hwnd_insights: Option<HWND>,
    pub(super) insights_filter: String,
    pub(super) insights_events: Vec<MonitorEvent>,

    pub(super) hwnd_repo: Option<HWND>,
    pub(super) repo_kind: Option<ComponentKind>,
    pub(super) repo_items: Vec<(String, String, bool, bool)>,
    pub(super) repo_dl: Arc<Mutex<DownloadState>>,
    pub(super) repo_refresh_done: Arc<AtomicBool>,

    pub(super) hwnd_setup: Option<HWND>,
    pub(super) setup_options: Vec<ServiceOption>,
    pub(super) setup_selections: BTreeMap<String, String>,
    pub(super) setup_dl: Arc<Mutex<DownloadState>>,

    pub(super) hwnd_proj_config: Option<HWND>,
    pub(super) proj_config_target: Option<String>,
    pub(super) hwnd_about: Option<HWND>,
    pub(super) hwnd_ports: Option<HWND>,
    pub(super) hwnd_settings: Option<HWND>,
    pub(super) prefs_tab: u8,
    pub(super) prefs_tab_general: Vec<HWND>,
    pub(super) prefs_tab_services: Vec<HWND>,
    pub(super) prefs_tab_mail: Vec<HWND>,
}

unsafe impl Send for PiruWampApp {}

impl PiruWampApp {
    pub fn run(icon_path: Option<PathBuf>, start_minimized: bool) {
        unsafe {
            let icc = INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_STANDARD_CLASSES | ICC_PROGRESS_CLASS,
            };
            let _ = InitCommonControlsEx(&icc);

            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let class_name = to_wide("PiruWampWin32MainClass");
            let window_title = to_wide("PiruWamp");

            let (hicon_big, hicon_small) = Self::load_window_icons(hinstance, icon_path.as_ref());
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(main_wnd_proc),
                hInstance: hinstance,
                hIcon: hicon_big,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(0 as _),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                hIconSm: hicon_small,
                ..zeroed()
            };
            RegisterClassExW(&wc);

            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            let win_w = 760;
            let win_h = 606;
            let pos_x = ((screen_w - win_w) / 2).max(40);
            let pos_y = ((screen_h - win_h) / 2).max(30);

            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR(window_title.as_ptr()),
                style,
                pos_x,
                pos_y,
                win_w,
                win_h,
                None,
                None,
                Some(hinstance),
                None,
            )
            .expect("No se pudo crear ventana principal Win32");

            apply_win11_window_style(hwnd);
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(hicon_big.0 as isize)));
            let _ = SendMessageW(hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(hicon_small.0 as isize)));

            let mut app = Box::new(Self::new(hwnd, icon_path, hicon_big, hicon_small, start_minimized));
            app.build_menu_bar();
            app.build_controls(hinstance);
            app.update_window_title();
            app.update_console_text();

            let setup_required = app.hwnd_setup.is_some();
            if !setup_required {
                app.post_init_setup();
            }

            let show_initially = !start_minimized && !config().start_minimized() || setup_required;
            let _ = ShowWindow(hwnd, if show_initially { SW_SHOW } else { SW_HIDE });

            let app_ptr = Box::into_raw(app);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, app_ptr as isize);
            let _ = SetTimer(Some(hwnd), TIMER_TICK_ID, 250, None);

            let mut msg: MSG = zeroed();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(app_ptr));
        }
    }

    fn load_window_icons(hinstance: HINSTANCE, icon_path: Option<&PathBuf>) -> (HICON, HICON) {
        unsafe {
            let big_w = GetSystemMetrics(SM_CXICON);
            let big_h = GetSystemMetrics(SM_CYICON);
            let sm_w = GetSystemMetrics(SM_CXSMICON);
            let sm_h = GetSystemMetrics(SM_CYSMICON);

            if let Some(p) = icon_path {
                if p.exists() {
                    let w = to_wide(&p.to_string_lossy());
                    let big = LoadImageW(
                        None,
                        PCWSTR(w.as_ptr()),
                        IMAGE_ICON,
                        big_w,
                        big_h,
                        LR_LOADFROMFILE,
                    )
                    .map(|h| HICON(h.0))
                    .ok();
                    let sm = LoadImageW(
                        None,
                        PCWSTR(w.as_ptr()),
                        IMAGE_ICON,
                        sm_w,
                        sm_h,
                        LR_LOADFROMFILE,
                    )
                    .map(|h| HICON(h.0))
                    .ok();
                    if let (Some(b), Some(s)) = (big, sm) {
                        return (b, s);
                    }
                }
            }

            // Fallback to embedded resource icon (ID 1 from winresource)
            let res_id = PCWSTR(1usize as *const u16);
            let big = LoadImageW(Some(hinstance), res_id, IMAGE_ICON, big_w, big_h, LR_DEFAULTSIZE)
                .map(|h| HICON(h.0))
                .unwrap_or_else(|_| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
            let sm = LoadImageW(Some(hinstance), res_id, IMAGE_ICON, sm_w, sm_h, LR_DEFAULTSIZE)
                .map(|h| HICON(h.0))
                .unwrap_or(big);
            (big, sm)
        }
    }

    fn new(
        hwnd: HWND,
        icon_path: Option<PathBuf>,
        hicon_big: HICON,
        hicon_small: HICON,
        _start_minimized: bool,
    ) -> Self {
        let apache = Arc::new(ApacheService::new());
        let mariadb = Arc::new(MariaDBService::new());
        let postgresql = Arc::new(PostgreSQLService::new());
        let redis = Arc::new(RedisService::new());
        let mailpit = Arc::new(MailpitService::new());

        if apache.is_running() {
            logger().log(
                "Detectado proceso huerfano httpd.exe al iniciar. Deteniendo...",
                "Apache",
            );
            apache.stop();
        }
        if mariadb.is_running() {
            logger().log(
                "Detectado proceso huerfano mysqld.exe al iniciar. Deteniendo...",
                "MariaDB",
            );
            mariadb.stop();
        }
        if mailpit.is_running() {
            logger().log(
                "Detectado proceso huerfano mailpit.exe al iniciar. Deteniendo...",
                "Mailpit",
            );
            mailpit.stop();
        }

        let apache_running = Arc::new(AtomicBool::new(apache.is_running()));
        let mariadb_running = Arc::new(AtomicBool::new(mariadb.is_running()));
        let postgresql_running = Arc::new(AtomicBool::new(postgresql.is_running()));
        let redis_running = Arc::new(AtomicBool::new(redis.is_running()));
        let main_hwnd_shared = Arc::new(AtomicIsize::new(hwnd.0 as isize));

        let (tx, rx) = mpsc::channel::<TrayCommand>();
        let mut tray = TrayIconManager::new(
            icon_path,
            tx.clone(),
            main_hwnd_shared.clone(),
            apache_running.clone(),
            mariadb_running.clone(),
        );
        tray.start();

        let restore_tx = tx;
        let restore_hwnd = main_hwnd_shared;
        thread::spawn(move || unsafe {
            let name = to_wide("PiruWampShowWindowEvent");
            let ev = windows_sys::Win32::System::Threading::CreateEventW(
                std::ptr::null(),
                0,
                0,
                name.as_ptr(),
            );
            if ev.is_null() {
                return;
            }
            loop {
                let res = WaitForSingleObject(
                    windows::Win32::Foundation::HANDLE(ev as _),
                    0xFFFFFFFF,
                );
                if res.0 == 0 {
                    let _ = restore_tx.send(TrayCommand::Show);
                    let target = restore_hwnd.load(Ordering::SeqCst);
                    if target != 0 {
                        let _ = PostMessageW(Some(HWND(target as _)), WM_TRAY_WAKE, WPARAM(0), LPARAM(0));
                    }
                } else {
                    break;
                }
            }
        });

        let setup_required = SetupManager::is_setup_required();
        let setup_options = if setup_required {
            SetupManager::get_service_options()
        } else {
            Vec::new()
        };
        let mut setup_selections = BTreeMap::new();
        for opt in &setup_options {
            setup_selections.insert(opt.id.to_string(), opt.selected.clone());
        }

        let _ = logger().get_messages();
        let mut app = Self {
            hwnd,
            fonts: UiFonts::new(),
            icons: UiIcons::new(),
            hicon_big,
            hicon_small,
            in_modal: false,
            apache,
            mariadb,
            postgresql,
            redis,
            mailpit,
            apache_running,
            mariadb_running,
            postgresql_running,
            redis_running,
            service_busy: Arc::new(AtomicBool::new(false)),
            status_refresh_running: Arc::new(AtomicBool::new(false)),
            pending_alert: Arc::new(Mutex::new(None)),
            last_status_check: Instant::now(),
            last_ui_state: (false, false, false, false, false, false),
            tray,
            tray_rx: rx,
            tray_notified: false,
            should_quit: false,
            logs: logger().get_history(),
            projects: Vec::new(),
            minimize_to_tray: config().minimize_to_tray(),
            start_minimized: config().start_minimized(),
            menu_bar: HMENU::default(),
            sys_menu: HMENU::default(),
            proj_menu: HMENU::default(),
            mailpit_menu: HMENU::default(),
            btn_hosts: HWND::default(),
            btn_about: HWND::default(),
            btn_settings: HWND::default(),
            btn_apache_toggle: HWND::default(),
            btn_apache_restart: HWND::default(),
            btn_mariadb_toggle: HWND::default(),
            btn_postgres_toggle: HWND::default(),
            btn_postgres_web: HWND::default(),
            btn_redis_toggle: HWND::default(),
            btn_mailpit_toggle: HWND::default(),
            btn_mailpit_web: HWND::default(),
            btn_qa_both: HWND::default(),
            btn_qa_localhost: HWND::default(),
            btn_qa_pma: HWND::default(),
            btn_qa_root: HWND::default(),
            btn_qa_create: HWND::default(),
            combo_projects: HWND::default(),
            btn_proj_open: HWND::default(),
            btn_proj_config: HWND::default(),
            edit_console: HWND::default(),
            hwnd_create_proj: None,
            hwnd_extensions: None,
            ext_list: Vec::new(),
            ext_filtered: Vec::new(),
            hwnd_insights: None,
            insights_filter: "ALL".to_string(),
            insights_events: Vec::new(),
            hwnd_repo: None,
            repo_kind: None,
            repo_items: Vec::new(),
            repo_dl: Arc::new(Mutex::new(DownloadState::default())),
            repo_refresh_done: Arc::new(AtomicBool::new(false)),
            hwnd_setup: None,
            setup_options,
            setup_selections,
            setup_dl: Arc::new(Mutex::new(DownloadState::default())),
            hwnd_proj_config: None,
            proj_config_target: None,
            hwnd_about: None,
            hwnd_ports: None,
            hwnd_settings: None,
            prefs_tab: 0,
            prefs_tab_general: Vec::new(),
            prefs_tab_services: Vec::new(),
            prefs_tab_mail: Vec::new(),
        };

        if setup_required {
            app.open_setup_window();
        }
        app
    }

    unsafe fn build_menu_bar(&mut self) {
        let menu_bar = CreateMenu().unwrap_or_default();

        let sys_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING | if self.minimize_to_tray { MF_CHECKED } else { MF_UNCHECKED },
            IDM_MINIMIZE_TRAY,
            PCWSTR(to_wide("Minimizar a bandeja al cerrar").as_ptr()),
        );
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING | if self.start_minimized { MF_CHECKED } else { MF_UNCHECKED },
            IDM_START_MINIMIZED,
            PCWSTR(to_wide("Iniciar minimizado en bandeja").as_ptr()),
        );
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING,
            IDM_HIDE_TRAY,
            PCWSTR(to_wide("Ocultar en bandeja").as_ptr()),
        );
        let _ = AppendMenuW(sys_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let use_npp = config().text_editor().eq_ignore_ascii_case("notepad++");
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING | if !use_npp { MF_CHECKED } else { MF_UNCHECKED },
            IDM_EDITOR_NOTEPAD,
            PCWSTR(to_wide("Editor: Bloc de notas (Notepad)").as_ptr()),
        );
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING | if use_npp { MF_CHECKED } else { MF_UNCHECKED },
            IDM_EDITOR_NPP,
            PCWSTR(to_wide("Editor: Notepad++").as_ptr()),
        );
        let _ = AppendMenuW(sys_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING,
            ID_BTN_SETTINGS,
            PCWSTR(to_wide("Preferencias...").as_ptr()),
        );
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING,
            IDM_PORTS,
            PCWSTR(to_wide("Configurar Puertos (Apache / MariaDB)").as_ptr()),
        );
        let _ = AppendMenuW(sys_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            sys_menu,
            MF_STRING,
            IDM_EXIT,
            PCWSTR(to_wide("Salir de PiruWamp").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            sys_menu.0 as usize,
            PCWSTR(to_wide("Sistema").as_ptr()),
        );

        let proj_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            proj_menu,
            MF_STRING,
            IDM_PROJ_REFRESH,
            PCWSTR(to_wide("Actualizar lista").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            proj_menu.0 as usize,
            PCWSTR(to_wide("Proyectos").as_ptr()),
        );

        let php_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            php_menu,
            MF_STRING,
            IDM_PHP_INI,
            PCWSTR(to_wide("Configurar php.ini").as_ptr()),
        );
        let _ = AppendMenuW(
            php_menu,
            MF_STRING,
            IDM_PHP_EXT,
            PCWSTR(to_wide("Administrar Extensiones").as_ptr()),
        );
        let _ = AppendMenuW(
            php_menu,
            MF_STRING,
            IDM_PHP_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de PHP").as_ptr()),
        );
        let _ = AppendMenuW(
            php_menu,
            MF_STRING,
            IDM_PHP_TERMINAL,
            PCWSTR(to_wide("Abrir Terminal con PHP").as_ptr()),
        );
        let _ = AppendMenuW(
            php_menu,
            MF_STRING,
            ID_LOG_PHP,
            PCWSTR(to_wide("Ver php_errors.log").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            php_menu.0 as usize,
            PCWSTR(to_wide("PHP").as_ptr()),
        );

        let ap_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            ap_menu,
            MF_STRING,
            IDM_APACHE_CONF,
            PCWSTR(to_wide("Configurar httpd.conf").as_ptr()),
        );
        let _ = AppendMenuW(
            ap_menu,
            MF_STRING,
            IDM_APACHE_REWRITE,
            PCWSTR(to_wide("Verificar mod_rewrite").as_ptr()),
        );
        let _ = AppendMenuW(
            ap_menu,
            MF_STRING,
            IDM_APACHE_SSL,
            PCWSTR(to_wide("Habilitar / Regenerar SSL (HTTPS)").as_ptr()),
        );
        let _ = AppendMenuW(
            ap_menu,
            MF_STRING,
            IDM_APACHE_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de Apache").as_ptr()),
        );
        let _ = AppendMenuW(
            ap_menu,
            MF_STRING,
            ID_LOG_APACHE,
            PCWSTR(to_wide("Ver Apache error.log").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            ap_menu.0 as usize,
            PCWSTR(to_wide("Apache").as_ptr()),
        );

        let db_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_MARIADB_INI,
            PCWSTR(to_wide("Configurar my.ini").as_ptr()),
        );
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_MARIADB_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de MariaDB").as_ptr()),
        );
        let _ = AppendMenuW(db_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_PMA_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de phpMyAdmin").as_ptr()),
        );
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_PMA_INSTALL_THEME,
            PCWSTR(to_wide("Instalar Tema Pirulug en phpMyAdmin").as_ptr()),
        );
        let _ = AppendMenuW(db_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_POSTGRES_TOGGLE,
            PCWSTR(to_wide("Iniciar / Detener PostgreSQL").as_ptr()),
        );
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_POSTGRES_WEB,
            PCWSTR(to_wide("Abrir Adminer (PostgreSQL Web)").as_ptr()),
        );
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_POSTGRES_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de PostgreSQL").as_ptr()),
        );
        let _ = AppendMenuW(db_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_REDIS_TOGGLE,
            PCWSTR(to_wide("Iniciar / Detener Redis").as_ptr()),
        );
        let _ = AppendMenuW(
            db_menu,
            MF_STRING,
            IDM_REDIS_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de Redis").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            db_menu.0 as usize,
            PCWSTR(to_wide("Bases de Datos").as_ptr()),
        );

        let loc_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            loc_menu,
            MF_STRING,
            IDM_LOC_TAB,
            PCWSTR(to_wide("Configuracion y Ubicaciones...").as_ptr()),
        );
        let _ = AppendMenuW(
            loc_menu,
            MF_STRING,
            IDM_LOC_WWW,
            PCWSTR(to_wide("Abrir Carpeta www").as_ptr()),
        );
        let _ = AppendMenuW(
            loc_menu,
            MF_STRING,
            IDM_LOC_ROOT,
            PCWSTR(to_wide("Abrir Raiz de PiruWamp").as_ptr()),
        );
        let _ = AppendMenuW(
            loc_menu,
            MF_STRING,
            IDM_LOC_HOSTS,
            PCWSTR(to_wide("Abrir Archivo Hosts").as_ptr()),
        );
        let _ = AppendMenuW(
            loc_menu,
            MF_STRING,
            IDM_LOC_HOSTS_NPP,
            PCWSTR(to_wide("Abrir Archivo Hosts con Notepad++").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            loc_menu.0 as usize,
            PCWSTR(to_wide("Ubicaciones").as_ptr()),
        );

        let mailpit_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            mailpit_menu,
            MF_STRING,
            IDM_MAILPIT_TOGGLE,
            PCWSTR(to_wide("Iniciar / Detener Mailpit").as_ptr()),
        );
        let _ = AppendMenuW(
            mailpit_menu,
            MF_STRING,
            IDM_MAILPIT_WEB,
            PCWSTR(to_wide("Abrir Bandeja Web (127.0.0.1:8025)").as_ptr()),
        );
        let _ = AppendMenuW(mailpit_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            mailpit_menu,
            MF_STRING,
            IDM_MAILPIT_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de Mailpit").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            mailpit_menu.0 as usize,
            PCWSTR(to_wide("Mailpit").as_ptr()),
        );

        let _ = AppendMenuW(
            menu_bar,
            MF_STRING,
            IDM_INSIGHTS,
            PCWSTR(to_wide("Insights").as_ptr()),
        );
        let _ = AppendMenuW(
            menu_bar,
            MF_STRING,
            IDM_ABOUT,
            PCWSTR(to_wide("Acerca de").as_ptr()),
        );

        let _ = SetMenu(self.hwnd, Some(menu_bar));
        self.menu_bar = menu_bar;
        self.sys_menu = sys_menu;
        self.proj_menu = proj_menu;
        self.mailpit_menu = mailpit_menu;
    }

    unsafe fn create_btn(
        &self,
        hinstance: HINSTANCE,
        text: &str,
        id: usize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        default_btn: bool,
    ) -> HWND {
        let cls = to_wide("BUTTON");
        let txt = to_wide(text);
        let style = WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | WINDOW_STYLE(if default_btn {
                BS_DEFPUSHBUTTON as u32
            } else {
                BS_PUSHBUTTON as u32
            });
        let ctrl = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(cls.as_ptr()),
            PCWSTR(txt.as_ptr()),
            style,
            x,
            y,
            w,
            h,
            Some(self.hwnd),
            Some(HMENU(id as _)),
            Some(hinstance),
            None,
        )
        .unwrap_or_default();
        let _ = PostMessageW(
            Some(ctrl),
            WM_SETFONT,
            WPARAM(self.fonts.body.0 as usize),
            LPARAM(1),
        );
        ctrl
    }

    unsafe fn create_icon_btn(
        &self,
        hinstance: HINSTANCE,
        id: usize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        hicon: HICON,
    ) -> HWND {
        let cls = to_wide("BUTTON");
        let ctrl = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(cls.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE((BS_PUSHBUTTON | BS_ICON) as u32),
            x,
            y,
            w,
            h,
            Some(self.hwnd),
            Some(HMENU(id as _)),
            Some(hinstance),
            None,
        )
        .unwrap_or_default();
        UiIcons::set_button_icon_only(ctrl, hicon);
        ctrl
    }

    unsafe fn build_controls(&mut self, hinstance: HINSTANCE) {
        // Header: right-side hosts / help / settings icon buttons
        self.btn_hosts = self.create_icon_btn(hinstance, ID_PROJ_HOSTS, 610, 18, 34, 30, self.icons.ico_hosts);
        self.btn_about = self.create_icon_btn(hinstance, IDM_ABOUT, 650, 18, 34, 30, self.icons.ico_help);
        self.btn_settings = self.create_icon_btn(hinstance, ID_BTN_SETTINGS, 690, 18, 34, 30, self.icons.ico_settings);

        // Service rows (Apache y=88, MariaDB y=128, PostgreSQL y=168, Redis y=208, Mailpit y=248)
        self.btn_apache_toggle = self.create_btn(hinstance, "Iniciar", ID_APACHE_TOGGLE, 522, 88, 98, 28, false);
        self.btn_apache_restart = self.create_btn(hinstance, "Reiniciar", ID_APACHE_RESTART, 626, 88, 98, 28, false);
        self.btn_mariadb_toggle = self.create_btn(hinstance, "Iniciar", ID_MARIADB_TOGGLE, 522, 128, 202, 28, false);
        self.btn_postgres_toggle = self.create_btn(hinstance, "Iniciar", ID_POSTGRES_TOGGLE_BTN, 522, 168, 98, 28, false);
        self.btn_postgres_web = self.create_btn(hinstance, "Web", ID_POSTGRES_WEB_BTN, 626, 168, 98, 28, false);
        self.btn_redis_toggle = self.create_btn(hinstance, "Iniciar", ID_REDIS_TOGGLE_BTN, 522, 208, 202, 28, false);
        self.btn_mailpit_toggle = self.create_btn(hinstance, "Iniciar", ID_MAILPIT_TOGGLE_BTN, 522, 248, 98, 28, false);
        self.btn_mailpit_web = self.create_btn(hinstance, "Web", ID_MAILPIT_WEB_BTN, 626, 248, 98, 28, false);

        UiIcons::set_button_imagelist(self.btn_apache_toggle, self.icons.iml_play);
        UiIcons::set_button_imagelist(self.btn_apache_restart, self.icons.iml_restart);
        UiIcons::set_button_imagelist(self.btn_mariadb_toggle, self.icons.iml_play);
        UiIcons::set_button_imagelist(self.btn_postgres_toggle, self.icons.iml_play);
        UiIcons::set_button_imagelist(self.btn_postgres_web, self.icons.iml_database);
        UiIcons::set_button_imagelist(self.btn_redis_toggle, self.icons.iml_play);
        UiIcons::set_button_imagelist(self.btn_mailpit_toggle, self.icons.iml_play);
        UiIcons::set_button_imagelist(self.btn_mailpit_web, self.icons.iml_mail);

        // Projects row (y=304)
        let combo_cls = to_wide("COMBOBOX");
        self.combo_projects = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(combo_cls.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_VSCROLL,
            108,
            304,
            318,
            200,
            Some(self.hwnd),
            Some(HMENU(ID_PROJ_COMBO as _)),
            Some(hinstance),
            None,
        )
        .unwrap_or_default();
        let _ = PostMessageW(
            Some(self.combo_projects),
            WM_SETFONT,
            WPARAM(self.fonts.body.0 as usize),
            LPARAM(1),
        );
        self.btn_proj_open = self.create_btn(hinstance, "Abrir", ID_PROJ_OPEN, 434, 304, 88, 28, false);
        self.btn_proj_config = self.create_btn(hinstance, "Configurar", ID_PROJ_CONFIG, 528, 304, 102, 28, false);
        self.btn_qa_create = self.create_btn(hinstance, "Nuevo", ID_QA_CREATE_PROJ, 636, 304, 88, 28, false);

        UiIcons::set_button_imagelist(self.btn_proj_open, self.icons.iml_open);
        UiIcons::set_button_imagelist(self.btn_proj_config, self.icons.iml_sliders);
        UiIcons::set_button_imagelist(self.btn_qa_create, self.icons.iml_plus);

        // Console log (y=342..458)
        let edit_cls = to_wide("EDIT");
        self.edit_console = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(edit_cls.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | WINDOW_STYLE(0x0004 | 0x0040 | 0x0800),
            20,
            342,
            704,
            116,
            Some(self.hwnd),
            Some(HMENU(ID_LOG_CONSOLE as _)),
            Some(hinstance),
            None,
        )
        .unwrap_or_default();
        let _ = PostMessageW(
            Some(self.edit_console),
            WM_SETFONT,
            WPARAM(self.fonts.mono.0 as usize),
            LPARAM(1),
        );

        // Bottom 4 action buttons (y=488, h=36, evenly distributed across 704px)
        self.btn_qa_both = self.create_btn(hinstance, "Iniciar Todo", ID_QA_BOTH, 20, 488, 168, 36, true);
        self.btn_qa_localhost = self.create_btn(hinstance, "Web", ID_QA_LOCALHOST, 198, 488, 168, 36, false);
        self.btn_qa_pma = self.create_btn(hinstance, "Base de Datos", ID_QA_PHPMYADMIN, 376, 488, 168, 36, false);
        self.btn_qa_root = self.create_btn(hinstance, "Root", ID_QA_ROOT, 554, 488, 170, 36, false);

        UiIcons::set_button_imagelist(self.btn_qa_both, self.icons.iml_play);
        UiIcons::set_button_imagelist(self.btn_qa_localhost, self.icons.iml_globe);
        UiIcons::set_button_imagelist(self.btn_qa_pma, self.icons.iml_database);
        UiIcons::set_button_imagelist(self.btn_qa_root, self.icons.iml_folder);
    }

    pub(super) unsafe fn update_window_title(&self) {
        let php_ver = config()
            .active_php_version()
            .unwrap_or_else(|| "Sin PHP".to_string());
        let title = format!("PiruWamp  •  {}  •  127.0.0.1", php_ver);
        let w = to_wide(&title);
        let _ = SetWindowTextW(self.hwnd, PCWSTR(w.as_ptr()));
    }

    pub(super) unsafe fn update_service_buttons(&self) {
        let ap_on = self.apache_running.load(Ordering::SeqCst);
        let db_on = self.mariadb_running.load(Ordering::SeqCst);
        let pg_on = self.postgresql_running.load(Ordering::SeqCst);
        let rd_on = self.redis_running.load(Ordering::SeqCst);
        let mp_on = self.mailpit.is_running();

        let ap_txt = to_wide(if ap_on { "Detener" } else { "Iniciar" });
        let _ = SetWindowTextW(self.btn_apache_toggle, PCWSTR(ap_txt.as_ptr()));
        UiIcons::set_button_imagelist(
            self.btn_apache_toggle,
            if ap_on { self.icons.iml_stop } else { self.icons.iml_play },
        );
        let _ = EnableWindow(self.btn_apache_restart, ap_on);

        let db_txt = to_wide(if db_on { "Detener" } else { "Iniciar" });
        let _ = SetWindowTextW(self.btn_mariadb_toggle, PCWSTR(db_txt.as_ptr()));
        UiIcons::set_button_imagelist(
            self.btn_mariadb_toggle,
            if db_on { self.icons.iml_stop } else { self.icons.iml_play },
        );

        let pg_txt = to_wide(if pg_on { "Detener" } else { "Iniciar" });
        let _ = SetWindowTextW(self.btn_postgres_toggle, PCWSTR(pg_txt.as_ptr()));
        UiIcons::set_button_imagelist(
            self.btn_postgres_toggle,
            if pg_on { self.icons.iml_stop } else { self.icons.iml_play },
        );

        let rd_txt = to_wide(if rd_on { "Detener" } else { "Iniciar" });
        let _ = SetWindowTextW(self.btn_redis_toggle, PCWSTR(rd_txt.as_ptr()));
        UiIcons::set_button_imagelist(
            self.btn_redis_toggle,
            if rd_on { self.icons.iml_stop } else { self.icons.iml_play },
        );

        let mp_txt = to_wide(if mp_on { "Detener" } else { "Iniciar" });
        let _ = SetWindowTextW(self.btn_mailpit_toggle, PCWSTR(mp_txt.as_ptr()));
        UiIcons::set_button_imagelist(
            self.btn_mailpit_toggle,
            if mp_on { self.icons.iml_stop } else { self.icons.iml_play },
        );
        let _ = EnableWindow(self.btn_mailpit_web, config().mailpit_exe().is_some());
        CheckMenuItem(
            self.mailpit_menu,
            IDM_MAILPIT_TOGGLE as u32,
            if mp_on { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
        );

        let both_on = ap_on && db_on;
        let both_txt = to_wide(if both_on {
            "Detener Todo"
        } else {
            "Iniciar Todo"
        });
        let _ = SetWindowTextW(self.btn_qa_both, PCWSTR(both_txt.as_ptr()));
        UiIcons::set_button_imagelist(
            self.btn_qa_both,
            if both_on { self.icons.iml_stop } else { self.icons.iml_play },
        );

        let _ = InvalidateRect(Some(self.hwnd), None, false);
    }

    unsafe fn update_projects_ui(&mut self) {
        let _ = SendMessageW(self.combo_projects, CB_RESETCONTENT, None, None);
        for p in &self.projects {
            let w = to_wide(&format!("{}.test", p));
            let _ = SendMessageW(
                self.combo_projects,
                CB_ADDSTRING,
                None,
                Some(LPARAM(w.as_ptr() as isize)),
            );
        }
        if !self.projects.is_empty() {
            let _ = SendMessageW(self.combo_projects, CB_SETCURSEL, Some(WPARAM(0)), None);
        }
        let _ = EnableWindow(self.btn_proj_open, !self.projects.is_empty());
        let _ = EnableWindow(self.btn_proj_config, !self.projects.is_empty());

        let count = GetMenuItemCount(Some(self.proj_menu));
        for _ in 0..count {
            let _ = DeleteMenu(self.proj_menu, 0, MF_BYPOSITION);
        }
        if self.projects.is_empty() {
            let _ = AppendMenuW(
                self.proj_menu,
                MF_STRING,
                0,
                PCWSTR(to_wide("Sin proyectos en www/").as_ptr()),
            );
        } else {
            for (idx, proj) in self.projects.iter().enumerate() {
                let _ = AppendMenuW(
                    self.proj_menu,
                    MF_STRING,
                    IDM_PROJ_BASE + idx,
                    PCWSTR(to_wide(proj).as_ptr()),
                );
            }
        }
        let _ = AppendMenuW(self.proj_menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            self.proj_menu,
            MF_STRING,
            IDM_PROJ_REFRESH,
            PCWSTR(to_wide("Actualizar lista").as_ptr()),
        );
    }

    unsafe fn update_console_text(&self) {
        let joined = if self.logs.is_empty() {
            "Sin eventos registrados.".to_string()
        } else {
            self.logs.join("\r\n")
        };
        let wide = to_wide(&joined);
        let _ = SetWindowTextW(self.edit_console, PCWSTR(wide.as_ptr()));
        let len = GetWindowTextLengthW(self.edit_console);
        let _ = SendMessageW(
            self.edit_console,
            EM_SETSEL,
            Some(WPARAM(len as usize)),
            Some(LPARAM(len as isize)),
        );
    }

    fn post_init_setup(&mut self) {
        PHPManager::update_php_ini();
        self.mariadb.update_config();
        self.apache.update_configs();
        self.apache.ensure_mod_rewrite();
        VHostManager::sync_sites_no_uac();
        self.projects = VHostManager::list_projects();
        self.refresh_service_flags();
        unsafe {
            self.update_projects_ui();
            self.update_service_buttons();
        }
        if config().auto_start_services()
            && (!self.apache_running.load(Ordering::SeqCst)
                || !self.mariadb_running.load(Ordering::SeqCst))
        {
            self.toggle_both();
        }
    }

    fn refresh_service_flags(&mut self) {
        self.apache_running
            .store(self.apache.is_running(), Ordering::SeqCst);
        self.mariadb_running
            .store(self.mariadb.is_running(), Ordering::SeqCst);
        self.postgresql_running
            .store(self.postgresql.is_running(), Ordering::SeqCst);
        self.redis_running
            .store(self.redis.is_running(), Ordering::SeqCst);
    }

    fn refresh_service_flags_async(&self) {
        if self.status_refresh_running.swap(true, Ordering::SeqCst) {
            return;
        }
        let apache = self.apache.clone();
        let mariadb = self.mariadb.clone();
        let postgresql = self.postgresql.clone();
        let redis = self.redis.clone();
        let ap_flag = self.apache_running.clone();
        let db_flag = self.mariadb_running.clone();
        let pg_flag = self.postgresql_running.clone();
        let rd_flag = self.redis_running.clone();
        let running_guard = self.status_refresh_running.clone();
        thread::spawn(move || {
            ap_flag.store(apache.is_running(), Ordering::SeqCst);
            db_flag.store(mariadb.is_running(), Ordering::SeqCst);
            pg_flag.store(postgresql.is_running(), Ordering::SeqCst);
            rd_flag.store(redis.is_running(), Ordering::SeqCst);
            running_guard.store(false, Ordering::SeqCst);
        });
    }

    fn run_service_task<F>(&self, task: F)
    where
        F: FnOnce(&ApacheService, &MariaDBService, &Mutex<Option<(String, String)>>) + Send + 'static,
    {
        if self.service_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let apache = self.apache.clone();
        let mariadb = self.mariadb.clone();
        let ap_flag = self.apache_running.clone();
        let db_flag = self.mariadb_running.clone();
        let busy = self.service_busy.clone();
        let alert = self.pending_alert.clone();
        let hwnd_raw = self.hwnd.0 as isize;
        thread::spawn(move || {
            task(&apache, &mariadb, &alert);
            ap_flag.store(apache.is_running(), Ordering::SeqCst);
            db_flag.store(mariadb.is_running(), Ordering::SeqCst);
            busy.store(false, Ordering::SeqCst);
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd_raw as _)), WM_TRAY_WAKE, WPARAM(0), LPARAM(0));
            }
        });
    }

    fn start_apache_with_check(apache: &ApacheService, alert: &Mutex<Option<(String, String)>>) {
        let port = config().apache_port();
        if !apache.is_running() && is_port_in_use(port) {
            let msg = format!(
                "El puerto {} ya esta en uso por otro programa. Deten ese servicio antes de iniciar Apache.",
                port
            );
            logger().log(&msg, "Apache");
            if let Ok(mut g) = alert.lock() {
                *g = Some((format!("Conflicto de Puerto ({})", port), msg));
            }
            return;
        }
        apache.start();
    }

    fn start_mariadb_with_check(mariadb: &MariaDBService, alert: &Mutex<Option<(String, String)>>) {
        let port = config().mariadb_port();
        if !mariadb.is_running() && is_port_in_use(port) {
            let msg = format!(
                "El puerto {} ya esta en uso por otro programa. Deten ese servicio antes de iniciar MariaDB.",
                port
            );
            logger().log(&msg, "MariaDB");
            if let Ok(mut g) = alert.lock() {
                *g = Some((format!("Conflicto de Puerto ({})", port), msg));
            }
            return;
        }
        mariadb.start();
    }

    fn toggle_apache(&mut self) {
        self.run_service_task(|apache, _mariadb, alert| {
            if apache.is_running() {
                apache.stop();
            } else {
                Self::start_apache_with_check(apache, alert);
            }
        });
    }

    fn restart_apache_if_running(&mut self) {
        if !self.apache_running.load(Ordering::SeqCst) {
            return;
        }
        self.run_service_task(|apache, _mariadb, _alert| {
            if apache.is_running() {
                apache.restart();
            }
        });
    }

    fn toggle_mariadb(&mut self) {
        self.run_service_task(|_apache, mariadb, alert| {
            if mariadb.is_running() {
                mariadb.stop();
            } else {
                Self::start_mariadb_with_check(mariadb, alert);
            }
        });
    }

    fn toggle_both(&mut self) {
        self.run_service_task(|apache, mariadb, alert| {
            if !apache.is_running() && !mariadb.is_running() {
                Self::start_apache_with_check(apache, alert);
                Self::start_mariadb_with_check(mariadb, alert);
            } else {
                apache.stop();
                mariadb.stop();
            }
        });
    }

    fn show_alert(&mut self, title: &str, msg: &str) {
        let t = to_wide(title);
        let m = to_wide(msg);
        self.in_modal = true;
        unsafe {
            MessageBoxW(
                Some(self.hwnd),
                PCWSTR(m.as_ptr()),
                PCWSTR(t.as_ptr()),
                MB_OK | MB_ICONINFORMATION,
            );
        }
        self.in_modal = false;
    }

    fn build_http_url(host: &str, path: &str) -> String {
        let port = config().apache_port();
        if port == 80 {
            format!("http://{}{}", host, path)
        } else {
            format!("http://{}:{}{}", host, port, path)
        }
    }

    fn open_with_selected_editor(&mut self, path: &str) {
        let editor = config().text_editor();
        if let Err(msg) = open_file_in_editor(path, &editor) {
            self.show_alert("Editor de texto", &msg);
        }
    }

    fn open_hosts_file(&mut self) {
        let hosts_path = config().hosts_file();
        if !hosts_path.exists() {
            self.show_alert(
                "Archivo hosts no encontrado",
                &format!("No se encontro el archivo hosts en:\n{}", hosts_path.display()),
            );
            return;
        }
        self.open_with_selected_editor(&hosts_path.to_string_lossy());
    }

    fn open_hosts_with_notepad_pp(&mut self) {
        let hosts_path = config().hosts_file();
        if !hosts_path.exists() {
            self.show_alert(
                "Archivo hosts no encontrado",
                &format!("No se encontro el archivo hosts en:\n{}", hosts_path.display()),
            );
            return;
        }
        if let Err(msg) = open_file_in_editor(&hosts_path.to_string_lossy(), "notepad++") {
            self.show_alert("Notepad++", &msg);
        }
    }

    fn open_localhost(&mut self) {
        let ap_port = config().apache_port();
        if !self.apache.is_running() {
            if is_port_in_use(ap_port) {
                self.show_alert(
                    &format!("Conflicto de Puerto ({})", ap_port),
                    &format!("El puerto {} ya esta en uso por otro programa.", ap_port),
                );
                return;
            }
            self.apache.start();
            self.refresh_service_flags();
            unsafe { self.update_service_buttons() };
        }
        open_path_in_shell(&Self::build_http_url("localhost", ""));
    }

    fn open_phpmyadmin(&mut self) {
        let ap_port = config().apache_port();
        let db_port = config().mariadb_port();
        if !self.apache.is_running() {
            if is_port_in_use(ap_port) {
                self.show_alert(
                    &format!("Conflicto de Puerto ({})", ap_port),
                    &format!("El puerto {} ya esta en uso por otro programa.", ap_port),
                );
                return;
            }
            self.apache.start();
        }
        if !self.mariadb.is_running() {
            if is_port_in_use(db_port) {
                self.show_alert(
                    &format!("Conflicto de Puerto ({})", db_port),
                    &format!("El puerto {} ya esta en uso por otro programa.", db_port),
                );
                return;
            }
            self.mariadb.start();
        }
        self.refresh_service_flags();
        unsafe { self.update_service_buttons() };
        open_path_in_shell(&Self::build_http_url("localhost", "/phpmyadmin"));
    }

    fn hide_to_tray(&mut self, notify: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        if notify && !self.tray_notified {
            self.tray_notified = true;
            self.tray.show_notification(
                "PiruWamp",
                "PiruWamp sigue ejecutandose en segundo plano en los iconos ocultos.",
            );
        }
    }

    fn show_from_tray(&mut self) {
        unsafe {
            if IsIconic(self.hwnd).as_bool() {
                let _ = ShowWindow(self.hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.refresh_service_flags();
        unsafe { self.update_service_buttons() };
    }

    fn shutdown_services(&mut self) {
        if self.should_quit {
            return;
        }
        logger().log("Cerrando PiruWamp y deteniendo servicios...", "System");
        self.should_quit = true;
        self.tray.stop();
        live_monitor().stop();
        self.apache.stop();
        self.mariadb.stop();
        self.postgresql.stop();
        self.redis.stop();
        self.mailpit.stop();
    }

    fn quit_app(&mut self) {
        self.shutdown_services();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    fn process_tray_commands(&mut self) {
        let mut cmds = Vec::new();
        while let Ok(cmd) = self.tray_rx.try_recv() {
            cmds.push(cmd);
        }
        for cmd in cmds {
            match cmd {
                TrayCommand::Show => self.show_from_tray(),
                TrayCommand::ToggleApache => self.toggle_apache(),
                TrayCommand::ToggleMariaDb => self.toggle_mariadb(),
                TrayCommand::OpenLocalhost => self.open_localhost(),
                TrayCommand::OpenPhpMyAdmin => self.open_phpmyadmin(),
                TrayCommand::Exit => self.quit_app(),
            }
        }
    }

    fn on_timer_tick(&mut self) {
        self.process_tray_commands();

        let new_msgs = logger().get_messages();
        if !new_msgs.is_empty() {
            for msg in new_msgs {
                self.logs.push(msg);
                if self.logs.len() > 1000 {
                    self.logs.remove(0);
                }
            }
            unsafe { self.update_console_text() };
        }

        let pending_alert = self.pending_alert.lock().ok().and_then(|mut g| g.take());
        if let Some((t, m)) = pending_alert {
            self.show_alert(&t, &m);
        }

        if self.last_status_check.elapsed() >= Duration::from_secs(2) {
            self.refresh_service_flags_async();
            self.last_status_check = Instant::now();
        }
        let cur_state = (
            self.apache_running.load(Ordering::SeqCst),
            self.mariadb_running.load(Ordering::SeqCst),
            self.postgresql_running.load(Ordering::SeqCst),
            self.redis_running.load(Ordering::SeqCst),
            self.mailpit.is_running(),
            self.service_busy.load(Ordering::SeqCst),
        );
        if cur_state != self.last_ui_state {
            self.last_ui_state = cur_state;
            unsafe { self.update_service_buttons() };
        }

        if let Some(hwnd_s) = self.hwnd_setup {
            let dl = self.setup_dl.lock().unwrap().clone();
            if dl.active || dl.done {
                unsafe {
                    if let Ok(pb) = GetDlgItem(Some(hwnd_s), ID_SETUP_PROGRESS as i32) {
                        let _ = SendMessageW(pb, PBM_SETPOS, Some(WPARAM(dl.progress as usize)), None);
                    }
                    if let Ok(st) = GetDlgItem(Some(hwnd_s), ID_SETUP_STATUS as i32) {
                        let txt = to_wide(&format!("{} {}", dl.status, dl.detail));
                        let _ = SetWindowTextW(st, PCWSTR(txt.as_ptr()));
                    }
                }
            }
            if dl.done {
                let ok = dl.success;
                {
                    let mut g = self.setup_dl.lock().unwrap();
                    g.done = false;
                    g.active = false;
                }
                if ok {
                    unsafe {
                        let _ = DestroyWindow(hwnd_s);
                    }
                    self.hwnd_setup = None;
                    self.post_init_setup();
                }
            }
        }

        if let Some(hwnd_r) = self.hwnd_repo {
            if self.repo_refresh_done.swap(false, Ordering::SeqCst) {
                unsafe {
                    if let Ok(btn) = GetDlgItem(Some(hwnd_r), ID_REPO_REFRESH as i32) {
                        let _ = SetWindowTextW(btn, PCWSTR(to_wide("Actualizar lista").as_ptr()));
                        let _ = EnableWindow(btn, true);
                    }
                }
                self.refresh_repo_list();
            }
            let dl = self.repo_dl.lock().unwrap().clone();
            if dl.active || dl.done {
                unsafe {
                    if let Ok(pb) = GetDlgItem(Some(hwnd_r), ID_REPO_PROGRESS as i32) {
                        let _ = SendMessageW(pb, PBM_SETPOS, Some(WPARAM(dl.progress as usize)), None);
                    }
                    if let Ok(st) = GetDlgItem(Some(hwnd_r), ID_REPO_STATUS as i32) {
                        if !dl.status.is_empty() {
                            let _ = SetWindowTextW(st, PCWSTR(to_wide(&dl.status).as_ptr()));
                        }
                    }
                }
            }
            if dl.done {
                let ok = dl.success;
                let final_status = dl.status.clone();
                let target_name = dl.detail.clone();
                {
                    let mut g = self.repo_dl.lock().unwrap();
                    g.done = false;
                    g.active = false;
                }
                unsafe {
                    if let Ok(b_act) = GetDlgItem(Some(hwnd_r), ID_REPO_ACTION as i32) {
                        let _ = EnableWindow(b_act, true);
                    }
                    if let Ok(b_ref) = GetDlgItem(Some(hwnd_r), ID_REPO_REFRESH as i32) {
                        let _ = EnableWindow(b_ref, true);
                    }
                    if let Ok(st) = GetDlgItem(Some(hwnd_r), ID_REPO_STATUS as i32) {
                        let banner = if ok {
                            format!("Listo: {}", final_status)
                        } else {
                            format!("Error: {}", final_status)
                        };
                        let _ = SetWindowTextW(st, PCWSTR(to_wide(&banner).as_ptr()));
                    }
                }
                if self.repo_kind == Some(ComponentKind::Php) && ok {
                    PHPManager::update_php_ini();
                    self.apache.update_configs();
                    self.restart_apache_if_running();
                    unsafe { self.update_window_title() };
                }
                self.refresh_repo_list();
                if ok {
                    let msg = if target_name.is_empty() {
                        final_status
                    } else {
                        format!("{} se instalo y configuro correctamente.", target_name)
                    };
                    self.show_alert("Instalacion completada", &msg);
                } else {
                    let msg = if final_status.is_empty() {
                        format!("No se pudo instalar {}. Revisa la consola para mas detalles.", target_name)
                    } else {
                        final_status
                    };
                    self.show_alert("Error de instalacion", &msg);
                }
            }
        }

        if self.hwnd_insights.is_some() && live_monitor().is_running() {
            self.refresh_insights_list();
        }
    }

    unsafe fn toggle_selected_extension(&mut self) {
        if let Some(h) = self.hwnd_extensions {
            if let Ok(lb) = GetDlgItem(Some(h), ID_EXT_LIST as i32) {
                let sel = SendMessageW(lb, LB_GETCURSEL, None, None).0;
                if sel >= 0 && (sel as usize) < self.ext_filtered.len() {
                    let ext_name = self.ext_filtered[sel as usize].0.clone();
                    if PHPManager::toggle_extension(&ext_name) {
                        self.ext_list = PHPManager::get_extensions();
                        self.refresh_extensions_list();
                        self.restart_apache_if_running();
                    }
                }
            }
        }
    }

    unsafe fn trigger_selected_repo_action(&mut self) {
        if let (Some(h), Some(kind)) = (self.hwnd_repo, self.repo_kind) {
            if let Ok(lb) = GetDlgItem(Some(h), ID_REPO_LIST as i32) {
                let sel = SendMessageW(lb, LB_GETCURSEL, None, None).0;
                if sel >= 0 && (sel as usize) < self.repo_items.len() {
                    let (name, url, is_inst, is_act) = self.repo_items[sel as usize].clone();
                    if is_act {
                        return;
                    }
                    if is_inst {
                        SetupManager::set_component_version(kind, &name);
                        if kind == ComponentKind::Apache {
                            self.apache.update_configs();
                            self.apache.ensure_mod_rewrite();
                        } else if kind == ComponentKind::Php {
                            PHPManager::update_php_ini();
                            self.apache.update_configs();
                            self.restart_apache_if_running();
                        } else if kind == ComponentKind::MariaDb {
                            self.mariadb.update_config();
                        } else if kind == ComponentKind::Mailpit {
                            PHPManager::update_php_ini();
                            self.restart_apache_if_running();
                        }
                        self.refresh_repo_list();
                    } else if !self.repo_dl.lock().unwrap().active {
                        if let Ok(b_act) = GetDlgItem(Some(h), ID_REPO_ACTION as i32) {
                            let _ = EnableWindow(b_act, false);
                        }
                        if let Ok(b_ref) = GetDlgItem(Some(h), ID_REPO_REFRESH as i32) {
                            let _ = EnableWindow(b_ref, false);
                        }
                        let state = self.repo_dl.clone();
                        {
                            let mut g = state.lock().unwrap();
                            g.active = true;
                            g.done = false;
                            g.progress = 2;
                            g.detail = name.clone();
                            g.status = format!("Iniciando descarga de {}...", name);
                        }
                        thread::spawn(move || {
                            let ok = Repository::download_and_install_with_status(
                                kind,
                                &name,
                                &url,
                                |pct, msg| {
                                    if let Ok(mut g) = state.lock() {
                                        g.progress = pct;
                                        g.status = msg.to_string();
                                    }
                                },
                            );
                            if let Ok(mut g) = state.lock() {
                                g.active = false;
                                g.done = true;
                                g.success = ok;
                            }
                        });
                    }
                }
            }
        }
    }

    pub(super) fn handle_command(&mut self, id: usize, notify_code: u16) {
        match id {
            ID_BTN_SETTINGS | IDM_LOC_TAB => self.open_settings_window(),
            ID_PREF_TAB_GENERAL => unsafe {
                self.prefs_tab = 0;
                self.sync_prefs_tab();
            },
            ID_PREF_TAB_SERVICES => unsafe {
                self.prefs_tab = 1;
                self.sync_prefs_tab();
            },
            ID_PREF_TAB_MAIL => unsafe {
                self.prefs_tab = 2;
                self.sync_prefs_tab();
            },
            ID_PREF_CHK_MINIMIZE_TRAY => unsafe {
                if let Some(h) = self.hwnd_settings {
                    if let Ok(chk) = GetDlgItem(Some(h), ID_PREF_CHK_MINIMIZE_TRAY as i32) {
                        let checked = SendMessageW(chk, 0x00F0, None, None).0 == 1;
                        self.minimize_to_tray = checked;
                        config().set_minimize_to_tray(checked);
                        CheckMenuItem(
                            self.sys_menu,
                            IDM_MINIMIZE_TRAY as u32,
                            if checked { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
                        );
                    }
                }
            },
            ID_PREF_CHK_START_MIN => unsafe {
                if let Some(h) = self.hwnd_settings {
                    if let Ok(chk) = GetDlgItem(Some(h), ID_PREF_CHK_START_MIN as i32) {
                        let checked = SendMessageW(chk, 0x00F0, None, None).0 == 1;
                        self.start_minimized = checked;
                        config().set_start_minimized(checked);
                        CheckMenuItem(
                            self.sys_menu,
                            IDM_START_MINIMIZED as u32,
                            if checked { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
                        );
                    }
                }
            },
            ID_PREF_CHK_AUTO_START => unsafe {
                if let Some(h) = self.hwnd_settings {
                    if let Ok(chk) = GetDlgItem(Some(h), ID_PREF_CHK_AUTO_START as i32) {
                        let checked = SendMessageW(chk, 0x00F0, None, None).0 == 1;
                        config().set_auto_start_services(checked);
                    }
                }
            },
            ID_PREF_PORTS_RESET => unsafe {
                if let Some(h) = self.hwnd_settings {
                    for (cid, val) in [
                        (ID_PREF_APACHE_PORT, "80"),
                        (ID_PREF_MARIADB_PORT, "3306"),
                        (ID_PREF_POSTGRES_PORT, "5432"),
                        (ID_PREF_REDIS_PORT, "6379"),
                        (ID_PREF_MAILPIT_SMTP, "1025"),
                        (ID_PREF_MAILPIT_UI, "8025"),
                    ] {
                        if let Ok(ed) = GetDlgItem(Some(h), cid as i32) {
                            let _ = SetWindowTextW(ed, PCWSTR(to_wide(val).as_ptr()));
                        }
                    }
                }
            },
            ID_PREF_PORTS_SAVE => unsafe {
                if let Some(h) = self.hwnd_settings {
                    let ap = Self::get_child_text(h, ID_PREF_APACHE_PORT as i32)
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|&p| p > 0);
                    let db = Self::get_child_text(h, ID_PREF_MARIADB_PORT as i32)
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|&p| p > 0);
                    let pg = Self::get_child_text(h, ID_PREF_POSTGRES_PORT as i32)
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|&p| p > 0);
                    let rd = Self::get_child_text(h, ID_PREF_REDIS_PORT as i32)
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|&p| p > 0);
                    let smtp = Self::get_child_text(h, ID_PREF_MAILPIT_SMTP as i32)
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|&p| p > 0);
                    let ui = Self::get_child_text(h, ID_PREF_MAILPIT_UI as i32)
                        .trim()
                        .parse::<u16>()
                        .ok()
                        .filter(|&p| p > 0);
                    let (Some(ap), Some(db), Some(pg), Some(rd), Some(smtp), Some(ui)) =
                        (ap, db, pg, rd, smtp, ui)
                    else {
                        self.show_alert(
                            "Puertos invalidos",
                            "Ingresa numeros de puerto validos entre 1 y 65535.",
                        );
                        return;
                    };
                    let ap_changed = ap != config().apache_port();
                    let db_changed = db != config().mariadb_port();
                    let pg_changed = pg != config().postgresql_port();
                    let rd_changed = rd != config().redis_port();
                    let mp_changed =
                        smtp != config().mailpit_smtp_port() || ui != config().mailpit_ui_port();

                    config().set_apache_port(ap);
                    config().set_mariadb_port(db);
                    config().set_postgresql_port(pg);
                    config().set_redis_port(rd);
                    config().set_mailpit_smtp_port(smtp);
                    config().set_mailpit_ui_port(ui);

                    self.apache.update_configs();
                    self.mariadb.update_config();
                    PHPManager::update_php_ini();
                    VHostManager::sync_sites_no_uac();

                    if ap_changed {
                        self.restart_apache_if_running();
                    }
                    if db_changed && self.mariadb_running.load(Ordering::SeqCst) {
                        self.mariadb.stop();
                        self.mariadb.start();
                    }
                    if pg_changed && self.postgresql_running.load(Ordering::SeqCst) {
                        self.postgresql.stop();
                        self.postgresql.start();
                    }
                    if rd_changed && self.redis_running.load(Ordering::SeqCst) {
                        self.redis.stop();
                        self.redis.start();
                    }
                    if mp_changed && self.mailpit.is_running() {
                        self.mailpit.stop();
                        self.mailpit.start();
                    }
                    self.refresh_service_flags();
                    self.update_service_buttons();
                    self.show_alert(
                        "Preferencias guardadas",
                        "Los puertos fueron guardados y aplicados correctamente.",
                    );
                }
            },
            ID_LOC_CLOSE => unsafe {
                if let Some(h) = self.hwnd_settings.take() {
                    let _ = DestroyWindow(h);
                }
            },
            ID_APACHE_TOGGLE => self.toggle_apache(),
            ID_APACHE_RESTART => self.restart_apache_if_running(),
            ID_MARIADB_TOGGLE => self.toggle_mariadb(),
            ID_QA_BOTH => self.toggle_both(),
            ID_QA_LOCALHOST => self.open_localhost(),
            ID_QA_PHPMYADMIN => self.open_phpmyadmin(),
            ID_QA_ROOT => {
                open_path_in_shell(&config().www_path().to_string_lossy());
            }
            ID_QA_CREATE_PROJ => self.open_create_project_window(),
            ID_PROJ_REFRESH | IDM_PROJ_REFRESH => {
                VHostManager::sync_sites();
                self.projects = VHostManager::list_projects();
                unsafe {
                    self.update_projects_ui();
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
            }
            ID_PROJ_OPEN => unsafe {
                let idx = SendMessageW(self.combo_projects, CB_GETCURSEL, None, None).0;
                if idx >= 0 && (idx as usize) < self.projects.len() {
                    let host = format!("{}.test", self.projects[idx as usize]);
                    open_path_in_shell(&Self::build_http_url(&host, ""));
                }
            },
            ID_PROJ_CONFIG => unsafe {
                let idx = SendMessageW(self.combo_projects, CB_GETCURSEL, None, None).0;
                if idx >= 0 && (idx as usize) < self.projects.len() {
                    let proj = self.projects[idx as usize].clone();
                    self.open_project_config_window(&proj);
                }
            },
            ID_LOG_PHP => {
                let log_file = config().tmp_path().join("php_errors.log");
                if log_file.exists() {
                    self.open_with_selected_editor(&log_file.to_string_lossy());
                } else {
                    self.show_alert("Log no encontrado", "Aun no existe php_errors.log.");
                }
            }
            ID_LOG_APACHE => {
                if let Some(ap) = config().apache_path() {
                    let log_file = ap.join("logs").join("error.log");
                    if log_file.exists() {
                        self.open_with_selected_editor(&log_file.to_string_lossy());
                    } else {
                        self.show_alert("Log no encontrado", "Aun no existe Apache error.log.");
                    }
                }
            }
            ID_LOG_CLEAR => {
                self.logs.clear();
                unsafe { self.update_console_text() };
            }
            ID_LOC_WWW_APPLY => unsafe {
                if let Some(h) = self.hwnd_settings {
                    let txt = Self::get_child_text(h, ID_LOC_WWW_EDIT as i32);
                    let p = PathBuf::from(txt.trim());
                    if p.is_dir() {
                        config().set_www_path(Some(&p));
                        self.apache.update_configs();
                        VHostManager::sync_sites();
                        self.projects = VHostManager::list_projects();
                        self.update_projects_ui();
                        self.show_alert("Ubicacion Actualizada", "La carpeta www se actualizo correctamente.");
                    } else {
                        self.show_alert("Ruta invalida", "El directorio especificado no existe.");
                    }
                }
            },
            ID_LOC_WWW_RESTORE => unsafe {
                config().set_www_path(None);
                let w = to_wide(&config().www_path().to_string_lossy());
                if let Some(h) = self.hwnd_settings {
                    if let Ok(ed) = GetDlgItem(Some(h), ID_LOC_WWW_EDIT as i32) {
                        let _ = SetWindowTextW(ed, PCWSTR(w.as_ptr()));
                    }
                }
                self.apache.update_configs();
                VHostManager::sync_sites();
                self.projects = VHostManager::list_projects();
                self.update_projects_ui();
            },
            ID_LOC_WWW_OPEN | IDM_LOC_WWW => {
                open_path_in_shell(&config().www_path().to_string_lossy());
            }
            ID_LOC_OPEN_ROOT | IDM_LOC_ROOT => {
                open_path_in_shell(&config().wamp_root_str());
            }
            ID_PROJ_HOSTS | IDM_LOC_HOSTS | ID_LOC_OPEN_HOSTS => {
                self.open_hosts_file();
            }
            ID_PROJ_HOSTS_NPP | IDM_LOC_HOSTS_NPP => {
                self.open_hosts_with_notepad_pp();
            }
            ID_LOC_OPEN_DATA => {
                open_path_in_shell(&config().data_path().to_string_lossy());
            }
            ID_LOC_OPEN_TMP => {
                open_path_in_shell(&config().tmp_path().to_string_lossy());
            }
            IDM_MINIMIZE_TRAY => {
                self.minimize_to_tray = !self.minimize_to_tray;
                config().set_minimize_to_tray(self.minimize_to_tray);
                unsafe {
                    CheckMenuItem(
                        self.sys_menu,
                        IDM_MINIMIZE_TRAY as u32,
                        if self.minimize_to_tray { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
                    );
                }
            }
            IDM_START_MINIMIZED => {
                self.start_minimized = !self.start_minimized;
                config().set_start_minimized(self.start_minimized);
                unsafe {
                    CheckMenuItem(
                        self.sys_menu,
                        IDM_START_MINIMIZED as u32,
                        if self.start_minimized { MF_CHECKED.0 } else { MF_UNCHECKED.0 },
                    );
                }
            }
            IDM_HIDE_TRAY => self.hide_to_tray(true),
            IDM_EDITOR_NOTEPAD | ID_LOC_EDITOR_NOTEPAD => {
                config().set_text_editor("notepad");
                unsafe {
                    CheckMenuItem(self.sys_menu, IDM_EDITOR_NOTEPAD as u32, MF_CHECKED.0);
                    CheckMenuItem(self.sys_menu, IDM_EDITOR_NPP as u32, MF_UNCHECKED.0);
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
            }
            IDM_EDITOR_NPP | ID_LOC_EDITOR_NPP => {
                config().set_text_editor("notepad++");
                unsafe {
                    CheckMenuItem(self.sys_menu, IDM_EDITOR_NOTEPAD as u32, MF_UNCHECKED.0);
                    CheckMenuItem(self.sys_menu, IDM_EDITOR_NPP as u32, MF_CHECKED.0);
                    let _ = InvalidateRect(Some(self.hwnd), None, false);
                }
            }
            IDM_PORTS => self.open_ports_window(),
            ID_PORTS_RESET => unsafe {
                if let Some(h) = self.hwnd_ports {
                    if let Ok(e_ap) = GetDlgItem(Some(h), ID_PORTS_APACHE as i32) {
                        let _ = SetWindowTextW(e_ap, PCWSTR(to_wide("80").as_ptr()));
                    }
                    if let Ok(e_db) = GetDlgItem(Some(h), ID_PORTS_MARIADB as i32) {
                        let _ = SetWindowTextW(e_db, PCWSTR(to_wide("3306").as_ptr()));
                    }
                }
            },
            ID_PORTS_SAVE => unsafe {
                if let Some(h) = self.hwnd_ports {
                    let ap_raw = Self::get_child_text(h, ID_PORTS_APACHE as i32);
                    let db_raw = Self::get_child_text(h, ID_PORTS_MARIADB as i32);
                    let Ok(ap_port) = ap_raw.trim().parse::<u16>().map(|p| p).and_then(|p| if p > 0 { Ok(p) } else { Err("".parse::<u16>().unwrap_err()) }) else {
                        self.show_alert("Puerto invalido", "El puerto de Apache debe estar entre 1 y 65535.");
                        return;
                    };
                    let Ok(db_port) = db_raw.trim().parse::<u16>().and_then(|p| if p > 0 { Ok(p) } else { Err("".parse::<u16>().unwrap_err()) }) else {
                        self.show_alert("Puerto invalido", "El puerto de MariaDB debe estar entre 1 y 65535.");
                        return;
                    };
                    if ap_port == db_port {
                        self.show_alert("Puertos iguales", "Apache y MariaDB deben usar puertos distintos.");
                        return;
                    }

                    config().set_apache_port(ap_port);
                    config().set_mariadb_port(db_port);
                    self.apache.update_configs();
                    VHostManager::sync_sites_no_uac();
                    self.mariadb.update_config();

                    if self.apache_running.load(Ordering::SeqCst) {
                        self.restart_apache_if_running();
                    }
                    if self.mariadb_running.load(Ordering::SeqCst) {
                        self.mariadb.stop();
                        self.mariadb.start();
                    }
                    self.refresh_service_flags();
                    self.update_service_buttons();

                    let _ = DestroyWindow(h);
                    self.hwnd_ports = None;
                    self.show_alert(
                        "Puertos Actualizados",
                        &format!("Puertos configurados:\nApache: {}\nMariaDB: {}", ap_port, db_port),
                    );
                }
            },
            ID_PORTS_CANCEL => unsafe {
                if let Some(h) = self.hwnd_ports.take() {
                    let _ = DestroyWindow(h);
                }
            },
            IDM_EXIT => self.quit_app(),
            IDM_PHP_INI => {
                if let Some(ini) = config().php_ini() {
                    self.open_with_selected_editor(&ini.to_string_lossy());
                }
            }
            IDM_PHP_EXT => self.open_extensions_window(),
            IDM_PHP_VERSIONS => self.open_repo_window(ComponentKind::Php),
            IDM_PHP_TERMINAL => {
                open_terminal_in_dir(&config().www_path(), config().php_path().as_deref());
            }
            IDM_APACHE_CONF => {
                if let Some(ap) = config().apache_path() {
                    self.open_with_selected_editor(&ap.join("conf").join("httpd.conf").to_string_lossy());
                }
            }
            IDM_APACHE_REWRITE => {
                if self.apache.ensure_mod_rewrite() {
                    self.show_alert(
                        "Apache mod_rewrite",
                        "El modulo mod_rewrite se encuentra activo y verificado en Apache.",
                    );
                } else {
                    self.show_alert(
                        "Apache mod_rewrite",
                        "No se pudo verificar mod_rewrite. Asegurate de tener Apache instalado.",
                    );
                }
            }
            IDM_APACHE_SSL => {
                let ssl_dir = config().wamp_root.join("etc").join("ssl");
                let _ = std::fs::remove_file(ssl_dir.join("piruwamp.crt"));
                let _ = std::fs::remove_file(ssl_dir.join("piruwamp.key"));
                if self.apache.ensure_ssl_certs() {
                    self.apache.update_configs();
                    VHostManager::sync_sites_no_uac();
                    self.restart_apache_if_running();
                    self.show_alert(
                        "SSL (HTTPS) Habilitado",
                        "Se genero el certificado SSL local para localhost y *.test.\nLos sitios ya responden por https://",
                    );
                } else {
                    self.show_alert(
                        "Error SSL",
                        "No se pudo generar el certificado SSL. Verifica que Apache este instalado con openssl.exe.",
                    );
                }
            }
            IDM_APACHE_VERSIONS => self.open_repo_window(ComponentKind::Apache),
            IDM_MARIADB_INI => {
                let my_ini = config().wamp_root.join("etc").join("mariadb").join("my.ini");
                self.open_with_selected_editor(&my_ini.to_string_lossy());
            }
            IDM_MARIADB_VERSIONS => self.open_repo_window(ComponentKind::MariaDb),
            IDM_PMA_VERSIONS => self.open_repo_window(ComponentKind::PhpMyAdmin),
            IDM_PMA_INSTALL_THEME => {
                if let Some(pma_dir) = config().phpmyadmin_path() {
                    let alert = self.pending_alert.clone();
                    let hwnd_raw = self.hwnd.0 as isize;
                    thread::spawn(move || {
                        let res = Repository::install_phpmyadmin_theme(&pma_dir);
                        let msg = match res {
                            Ok(_) => (
                                "Tema phpMyAdmin".to_string(),
                                "Tema Pirulug instalado y activado correctamente en phpMyAdmin."
                                    .to_string(),
                            ),
                            Err(e) => ("Error instalando tema".to_string(), e),
                        };
                        if let Ok(mut g) = alert.lock() {
                            *g = Some(msg);
                        }
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd_raw as _)),
                                WM_TRAY_WAKE,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
                } else {
                    self.show_alert(
                        "phpMyAdmin no configurado",
                        "Primero instala o activa una version de phpMyAdmin.",
                    );
                }
            }
            IDM_INSIGHTS => self.open_insights_window(),
            IDM_MAILPIT_TOGGLE | ID_MAILPIT_TOGGLE_BTN => {
                if self.mailpit.is_running() {
                    self.mailpit.stop();
                } else if self.mailpit.start() {
                    PHPManager::update_php_ini();
                    self.restart_apache_if_running();
                } else {
                    self.show_alert(
                        "Mailpit",
                        "No se pudo iniciar Mailpit. Instala una version desde Menu -> Mailpit -> Administrar Versiones.",
                    );
                }
                unsafe { self.update_service_buttons() };
            }
            IDM_MAILPIT_WEB | ID_MAILPIT_WEB_BTN => {
                let ui_port = config().mailpit_ui_port();
                if !self.mailpit.is_running() {
                    if !self.mailpit.start() {
                        self.show_alert(
                            "Mailpit",
                            "No se pudo iniciar Mailpit. Instala una version desde Menu -> Mailpit -> Administrar Versiones.",
                        );
                        return;
                    }
                    for _ in 0..16 {
                        if std::net::TcpStream::connect(("127.0.0.1", ui_port)).is_ok() {
                            break;
                        }
                        thread::sleep(Duration::from_millis(150));
                    }
                }
                unsafe { self.update_service_buttons() };
                open_path_in_shell(&format!("http://127.0.0.1:{}", ui_port));
            }
            IDM_MAILPIT_VERSIONS => self.open_repo_window(ComponentKind::Mailpit),
            IDM_POSTGRES_TOGGLE | ID_POSTGRES_TOGGLE_BTN => {
                if self.service_busy.swap(true, Ordering::SeqCst) {
                    return;
                }
                let pg = self.postgresql.clone();
                let pg_flag = self.postgresql_running.clone();
                let busy = self.service_busy.clone();
                let alert = self.pending_alert.clone();
                let hwnd_raw = self.hwnd.0 as isize;
                thread::spawn(move || {
                    if pg.is_running() {
                        pg.stop();
                    } else if !pg.start() {
                        if let Ok(mut g) = alert.lock() {
                            *g = Some((
                                "PostgreSQL".to_string(),
                                "No se pudo iniciar PostgreSQL. Verifica que este instalado desde Bases de Datos -> Administrar Versiones de PostgreSQL o revisa tmp/postgresql.log.".to_string(),
                            ));
                        }
                    }
                    pg_flag.store(pg.is_running(), Ordering::SeqCst);
                    busy.store(false, Ordering::SeqCst);
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as _)),
                            WM_TRAY_WAKE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                });
            }
            IDM_POSTGRES_WEB | ID_POSTGRES_WEB_BTN => {
                if self.service_busy.swap(true, Ordering::SeqCst) {
                    return;
                }
                let ap = self.apache.clone();
                let pg = self.postgresql.clone();
                let ap_flag = self.apache_running.clone();
                let pg_flag = self.postgresql_running.clone();
                let busy = self.service_busy.clone();
                let alert = self.pending_alert.clone();
                let hwnd_raw = self.hwnd.0 as isize;
                thread::spawn(move || {
                    if let Err(e) = PostgreSQLService::ensure_adminer_installed() {
                        if let Ok(mut g) = alert.lock() {
                            *g = Some(("Adminer".to_string(), e));
                        }
                    } else {
                        // Asegurar extensiones pgsql y pdo_pgsql en php.ini
                        let mut changed_ext = false;
                        for ext in ["pgsql", "pdo_pgsql"] {
                            if PHPManager::add_extension(ext) {
                                changed_ext = true;
                            }
                        }
                        ap.update_configs();
                        if !ap.is_running() {
                            ap.start();
                        } else if changed_ext {
                            ap.stop();
                            ap.start();
                        }
                        if !pg.is_running() {
                            let _ = pg.start();
                        }
                        let pg_port = config().postgresql_port();
                        let url = Self::build_http_url(
                            "localhost",
                            &format!("/adminer/?pgsql=127.0.0.1%3A{}&username=postgres", pg_port),
                        );
                        open_path_in_shell(&url);
                    }
                    ap_flag.store(ap.is_running(), Ordering::SeqCst);
                    pg_flag.store(pg.is_running(), Ordering::SeqCst);
                    busy.store(false, Ordering::SeqCst);
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as _)),
                            WM_TRAY_WAKE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                });
            }
            IDM_POSTGRES_VERSIONS => self.open_repo_window(ComponentKind::PostgreSql),
            IDM_REDIS_TOGGLE | ID_REDIS_TOGGLE_BTN => {
                if self.service_busy.swap(true, Ordering::SeqCst) {
                    return;
                }
                let rd = self.redis.clone();
                let rd_flag = self.redis_running.clone();
                let busy = self.service_busy.clone();
                let alert = self.pending_alert.clone();
                let hwnd_raw = self.hwnd.0 as isize;
                thread::spawn(move || {
                    if rd.is_running() {
                        rd.stop();
                    } else if !rd.start() {
                        if let Ok(mut g) = alert.lock() {
                            *g = Some((
                                "Redis".to_string(),
                                "No se pudo iniciar Redis. Instala una version desde Bases de Datos -> Administrar Versiones de Redis.".to_string(),
                            ));
                        }
                    }
                    rd_flag.store(rd.is_running(), Ordering::SeqCst);
                    busy.store(false, Ordering::SeqCst);
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(hwnd_raw as _)),
                            WM_TRAY_WAKE,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                });
            }
            IDM_REDIS_VERSIONS => self.open_repo_window(ComponentKind::Redis),
            IDM_ABOUT => self.open_about_window(),
            ID_ABOUT_CLOSE => unsafe {
                if let Some(h) = self.hwnd_about.take() {
                    let _ = DestroyWindow(h);
                }
            },
            ID_CREATE_PROJ_OK => unsafe {
                if let Some(h) = self.hwnd_create_proj {
                    let name = Self::get_child_text(h, ID_CREATE_PROJ_EDIT as i32);
                    match VHostManager::create_project(&name) {
                        Ok(_) => {
                            let clean_name = name.trim().to_string();
                            let db_res = self.mariadb.create_database(&clean_name);
                            self.projects = VHostManager::list_projects();
                            self.update_projects_ui();
                            let restarted = self.apache_running.load(Ordering::SeqCst);
                            self.restart_apache_if_running();
                            self.refresh_service_flags();
                            self.update_service_buttons();
                            let _ = DestroyWindow(h);
                            self.hwnd_create_proj = None;
                            let mut msg = if restarted {
                                format!(
                                    "Proyecto '{}' creado correctamente. Apache se ha reiniciado para aplicar el virtual host.",
                                    clean_name
                                )
                            } else {
                                format!("Proyecto '{}' creado correctamente.", clean_name)
                            };
                            match db_res {
                                Ok(_) => msg.push_str(&format!(
                                    "\nBase de datos '{}' creada en MariaDB.",
                                    clean_name
                                )),
                                Err(e) => msg.push_str(&format!(
                                    "\nAviso: no se pudo crear la base de datos ({}).",
                                    e
                                )),
                            }
                            self.show_alert("Proyecto Creado", &msg);
                        }
                        Err(e) => self.show_alert("Error", &e),
                    }
                }
            },
            ID_CREATE_PROJ_CANCEL => unsafe {
                if let Some(h) = self.hwnd_create_proj.take() {
                    let _ = DestroyWindow(h);
                }
            },
            ID_PROJ_CFG_PRESET_ROOT | ID_PROJ_CFG_PRESET_PUBLIC | ID_PROJ_CFG_PRESET_WEB => unsafe {
                if let Some(h) = self.hwnd_proj_config {
                    let val = match id {
                        ID_PROJ_CFG_PRESET_PUBLIC => "public",
                        ID_PROJ_CFG_PRESET_WEB => "web",
                        _ => "",
                    };
                    if let Ok(edit) = GetDlgItem(Some(h), ID_PROJ_CFG_SUBPATH as i32) {
                        let w = to_wide(val);
                        let _ = SetWindowTextW(edit, PCWSTR(w.as_ptr()));
                    }
                }
            },
            ID_PROJ_CFG_SAVE => unsafe {
                if let (Some(h), Some(proj)) = (self.hwnd_proj_config, self.proj_config_target.clone()) {
                    let raw = Self::get_child_text(h, ID_PROJ_CFG_SUBPATH as i32);
                    let clean = raw
                        .trim()
                        .trim_matches(|c| c == '/' || c == '\\')
                        .replace('\\', "/");
                    if clean.split('/').any(|p| p == "..") {
                        self.show_alert("Ruta invalida", "No se permite usar '..' en la subcarpeta.");
                        return;
                    }
                    let mut target_path = config().www_path().join(&proj);
                    if !clean.is_empty() {
                        for part in clean.split('/').filter(|s| !s.is_empty() && *s != ".") {
                            target_path = target_path.join(part);
                        }
                    }
                    if !target_path.is_dir() {
                        self.show_alert(
                            "Carpeta no encontrada",
                            &format!(
                                "La carpeta no existe:\n{}\nCrea la carpeta antes de asignarla como DocumentRoot.",
                                target_path.display()
                            ),
                        );
                        return;
                    }
                    config().set_project_docroot(&proj, &clean);
                    VHostManager::sync_sites();
                    let restarted = self.apache_running.load(Ordering::SeqCst);
                    self.restart_apache_if_running();
                    let _ = DestroyWindow(h);
                    self.hwnd_proj_config = None;
                    self.proj_config_target = None;
                    let msg = if restarted {
                        format!(
                            "DocumentRoot de '{}.test' actualizado a:\n{}\nApache se ha reiniciado para aplicar el cambio.",
                            proj,
                            target_path.display()
                        )
                    } else {
                        format!(
                            "DocumentRoot de '{}.test' actualizado a:\n{}",
                            proj,
                            target_path.display()
                        )
                    };
                    self.show_alert("Proyecto Configurado", &msg);
                }
            },
            ID_PROJ_CFG_CANCEL => unsafe {
                if let Some(h) = self.hwnd_proj_config.take() {
                    self.proj_config_target = None;
                    let _ = DestroyWindow(h);
                }
            },
            ID_PROJ_CFG_OPEN_DIR => {
                if let Some(ref proj) = self.proj_config_target {
                    open_path_in_shell(&config().www_path().join(proj).to_string_lossy());
                }
            }
            ID_PROJ_CFG_TERMINAL => {
                if let Some(ref proj) = self.proj_config_target {
                    let dir = config().www_path().join(proj);
                    open_terminal_in_dir(&dir, config().php_path().as_deref());
                }
            }
            ID_PROJ_CFG_VSCODE => {
                if let Some(ref proj) = self.proj_config_target {
                    let dir = config().www_path().join(proj);
                    if let Err(e) = open_in_vscode(&dir) {
                        self.show_alert("VS Code", &e);
                    }
                }
            }
            ID_PROJ_CFG_HTTPS => {
                if let Some(ref proj) = self.proj_config_target {
                    open_path_in_shell(&format!("https://{}.test", proj));
                }
            }
            ID_PROJ_CFG_BACKUP_SQL => {
                if let Some(proj) = self.proj_config_target.clone() {
                    let ts = chrono::Local::now().format("%Y%m%d_%H%M%S");
                    let backups_dir = config().wamp_root.join("etc").join("backups");
                    let dest = backups_dir.join(format!("{}_{}.sql", proj, ts));
                    match self.mariadb.export_database(&proj, &dest) {
                        Ok(_) => {
                            self.refresh_service_flags();
                            unsafe { self.update_service_buttons() };
                            self.show_alert(
                                "Backup SQL Creado",
                                &format!("Base de datos '{}' exportada en:\n{}", proj, dest.display()),
                            );
                        }
                        Err(e) => self.show_alert("Error en Backup SQL", &e),
                    }
                }
            }
            ID_PROJ_CFG_RESTORE_SQL => unsafe {
                if let Some(proj) = self.proj_config_target.clone() {
                    let mut buf = vec![0u16; 512];
                    let filter = to_wide("Archivos SQL (*.sql)\0*.sql\0Todos (*.*)\0*.*\0\0");
                    let mut ofn: OPENFILENAMEW = zeroed();
                    ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
                    ofn.hwndOwner = self.hwnd_proj_config.unwrap_or(self.hwnd);
                    ofn.lpstrFilter = PCWSTR(filter.as_ptr());
                    ofn.lpstrFile = windows::core::PWSTR(buf.as_mut_ptr());
                    ofn.nMaxFile = buf.len() as u32;
                    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST;
                    self.in_modal = true;
                    let picked = GetOpenFileNameW(&mut ofn).as_bool();
                    self.in_modal = false;
                    if picked {
                        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                        let sql_path = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
                        match self.mariadb.import_database(&proj, &sql_path) {
                            Ok(_) => {
                                self.refresh_service_flags();
                                self.update_service_buttons();
                                self.show_alert(
                                    "SQL Restaurado",
                                    &format!("Archivo importado correctamente en la base de datos '{}'.", proj),
                                );
                            }
                            Err(e) => self.show_alert("Error restaurando SQL", &e),
                        }
                    }
                }
            },
            ID_PROJ_CFG_DELETE => unsafe {
                if let Some(proj) = self.proj_config_target.clone() {
                    self.in_modal = true;
                    let confirm = MessageBoxW(
                        Some(self.hwnd_proj_config.unwrap_or(self.hwnd)),
                        PCWSTR(
                            to_wide(&format!(
                                "¿Seguro que deseas eliminar el proyecto '{}'?\nSe borrara la carpeta www/{} y su VirtualHost.",
                                proj, proj
                            ))
                            .as_ptr(),
                        ),
                        PCWSTR(to_wide("Confirmar Eliminacion").as_ptr()),
                        MB_YESNO | MB_ICONWARNING,
                    );
                    self.in_modal = false;
                    if confirm == IDYES {
                        self.in_modal = true;
                        let drop_db = MessageBoxW(
                            Some(self.hwnd_proj_config.unwrap_or(self.hwnd)),
                            PCWSTR(
                                to_wide(&format!(
                                    "¿Deseas eliminar tambien la base de datos '{}' en MariaDB?",
                                    proj
                                ))
                                .as_ptr(),
                            ),
                            PCWSTR(to_wide("Eliminar Base de Datos").as_ptr()),
                            MB_YESNO | MB_ICONQUESTION,
                        );
                        self.in_modal = false;

                        match VHostManager::delete_project(&proj) {
                            Ok(_) => {
                                if drop_db == IDYES {
                                    let _ = self.mariadb.drop_database(&proj);
                                }
                                self.projects = VHostManager::list_projects();
                                self.update_projects_ui();
                                self.restart_apache_if_running();
                                self.refresh_service_flags();
                                self.update_service_buttons();
                                if let Some(h) = self.hwnd_proj_config.take() {
                                    self.proj_config_target = None;
                                    let _ = DestroyWindow(h);
                                }
                                self.show_alert(
                                    "Proyecto Eliminado",
                                    &format!("El proyecto '{}' fue eliminado correctamente.", proj),
                                );
                            }
                            Err(e) => self.show_alert("Error eliminando proyecto", &e),
                        }
                    }
                }
            },
            ID_EXT_FILTER if notify_code == 0x0300 => {
                self.refresh_extensions_list();
            }
            ID_EXT_RELOAD => {
                self.ext_list = PHPManager::get_extensions();
                self.refresh_extensions_list();
            }
            ID_EXT_TOGGLE => unsafe {
                self.toggle_selected_extension();
            },
            ID_EXT_LIST if notify_code == 2 => unsafe {
                self.toggle_selected_extension();
            },
            ID_INS_ALL | ID_INS_HTTP | ID_INS_LOG | ID_INS_QUERY | ID_INS_DUMP => {
                self.insights_filter = match id {
                    ID_INS_HTTP => "HTTP",
                    ID_INS_LOG => "LOG",
                    ID_INS_QUERY => "QUERY",
                    ID_INS_DUMP => "DUMP",
                    _ => "ALL",
                }
                .to_string();
                self.refresh_insights_list();
            }
            ID_INS_CLEAR => {
                live_monitor().clear();
                self.refresh_insights_list();
            }
            ID_INS_TOGGLE => unsafe {
                if live_monitor().is_running() {
                    live_monitor().stop();
                } else {
                    live_monitor().start();
                }
                if let Some(h) = self.hwnd_insights {
                    if let Ok(b) = GetDlgItem(Some(h), ID_INS_TOGGLE as i32) {
                        let txt = to_wide(if live_monitor().is_running() {
                            "Detener Monitor"
                        } else {
                            "Iniciar Monitor"
                        });
                        let _ = SetWindowTextW(b, PCWSTR(txt.as_ptr()));
                    }
                }
            },
            ID_INS_LIST if notify_code == 1 => unsafe {
                if let Some(h) = self.hwnd_insights {
                    if let Ok(lb) = GetDlgItem(Some(h), ID_INS_LIST as i32) {
                        let sel = SendMessageW(lb, LB_GETCURSEL, None, None).0;
                        if sel >= 0 && (sel as usize) < self.insights_events.len() {
                            let evt = &self.insights_events[sel as usize];
                            if let Ok(det) = GetDlgItem(Some(h), ID_INS_DETAILS as i32) {
                                let detail_text = if evt.subtitle.is_empty() {
                                    evt.details.clone()
                                } else {
                                    format!("{}\r\n{}", evt.subtitle, evt.details)
                                };
                                let txt = to_wide(&detail_text);
                                let _ = SetWindowTextW(det, PCWSTR(txt.as_ptr()));
                            }
                        }
                    }
                }
            },
            ID_REPO_REFRESH => {
                if let (Some(h), Some(kind)) = (self.hwnd_repo, self.repo_kind) {
                    unsafe {
                        if let Ok(btn) = GetDlgItem(Some(h), ID_REPO_REFRESH as i32) {
                            let _ = SetWindowTextW(btn, PCWSTR(to_wide("Actualizando...").as_ptr()));
                            let _ = EnableWindow(btn, false);
                        }
                    }
                    let done_flag = self.repo_refresh_done.clone();
                    let alert = self.pending_alert.clone();
                    let hwnd_raw = self.hwnd.0 as isize;
                    thread::spawn(move || {
                        if let Err(err) = Repository::refresh_available_versions(kind) {
                            if let Ok(mut g) = alert.lock() {
                                *g = Some(("Actualizar lista".to_string(), err));
                            }
                        }
                        done_flag.store(true, Ordering::SeqCst);
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd_raw as _)),
                                WM_TRAY_WAKE,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
                }
            }
            ID_REPO_ACTION => unsafe {
                self.trigger_selected_repo_action();
            },
            ID_REPO_LIST if notify_code == 2 => unsafe {
                self.trigger_selected_repo_action();
            },
            ID_REPO_PHP_SAVE => unsafe {
                if let Some(h) = self.hwnd_repo {
                    let up: i32 = Self::get_child_text(h, ID_REPO_PHP_UP as i32).trim().parse().unwrap_or(128);
                    let mem: i32 = Self::get_child_text(h, ID_REPO_PHP_MEM as i32).trim().parse().unwrap_or(512);
                    PHPManager::set_php_limits(up, mem);
                    self.restart_apache_if_running();
                    self.show_alert("Limites PHP", "Limites guardados correctamente.");
                }
            },
            ID_REPO_PHP_IMAGICK => {
                if !self.repo_dl.lock().unwrap().active {
                    let state = self.repo_dl.clone();
                    {
                        let mut g = state.lock().unwrap();
                        g.active = true;
                        g.done = false;
                        g.progress = 0;
                    }
                    thread::spawn(move || {
                        let ok = PHPManager::install_imagick(|pct| {
                            if let Ok(mut g) = state.lock() {
                                g.progress = pct;
                            }
                        });
                        if let Ok(mut g) = state.lock() {
                            g.active = false;
                            g.done = true;
                            g.success = ok;
                        }
                    });
                }
            }
            ID_SETUP_INSTALL => unsafe {
                if let Some(h) = self.hwnd_setup {
                    for (idx, opt) in self.setup_options.iter().enumerate() {
                        if let Ok(cb) = GetDlgItem(Some(h), (ID_SETUP_COMBO_BASE + idx) as i32) {
                            let sel = SendMessageW(cb, CB_GETCURSEL, None, None).0;
                            if sel >= 0 && (sel as usize) < opt.versions.len() {
                                self.setup_selections
                                    .insert(opt.id.to_string(), opt.versions[sel as usize].clone());
                            }
                        }
                    }
                    let selections = self.setup_selections.clone();
                    let state = self.setup_dl.clone();
                    {
                        let mut g = state.lock().unwrap();
                        g.active = true;
                        g.done = false;
                        g.progress = 0;
                        g.status = "Iniciando...".to_string();
                    }
                    thread::spawn(move || {
                        let res = SetupManager::install_selected_components(
                            &selections,
                            |_step, _total, title, pct| {
                                if let Ok(mut g) = state.lock() {
                                    g.status = format!("Instalando {}...", title);
                                    g.progress = pct;
                                }
                            },
                            |status, detail| {
                                if let Ok(mut g) = state.lock() {
                                    g.status = status.to_string();
                                    g.detail = detail.to_string();
                                }
                            },
                        );
                        if let Ok(mut g) = state.lock() {
                            g.done = true;
                            g.success = res.is_ok();
                            if let Err(e) = res {
                                g.status = e;
                            }
                        }
                    });
                }
            },
            _ if id >= IDM_PROJ_BASE && id < IDM_PROJ_BASE + 500 => {
                let idx = id - IDM_PROJ_BASE;
                if idx < self.projects.len() {
                    let host = format!("{}.test", self.projects[idx]);
                    open_path_in_shell(&Self::build_http_url(&host, ""));
                }
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PiruWampApp;
    if !ptr.is_null() {
        let app = &mut *ptr;
        match msg {
            WM_ERASEBKGND => {
                return LRESULT(1);
            }
            WM_PAINT => {
                app.paint();
                return LRESULT(0);
            }
            WM_TIMER if wparam.0 == TIMER_TICK_ID => {
                if !app.in_modal {
                    app.on_timer_tick();
                }
                return LRESULT(0);
            }
            WM_TRAY_WAKE => {
                if !app.in_modal {
                    app.process_tray_commands();
                    app.update_service_buttons();
                }
                return LRESULT(0);
            }
            WM_COMMAND => {
                let id = wparam.0 & 0xFFFF;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u16;
                app.handle_command(id, code);
                return LRESULT(0);
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as _);
                let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
                let _ = windows::Win32::Graphics::Gdi::SetBkColor(hdc, COLORREF(PANEL_COLOR));
                return LRESULT(app.fonts.panel_brush.0 as isize);
            }
            WM_CLOSE => {
                if !app.should_quit
                    && app.hwnd_setup.is_none()
                    && config().minimize_to_tray()
                    && app.tray.is_active()
                {
                    app.hide_to_tray(true);
                    return LRESULT(0);
                }
                app.shutdown_services();
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            WM_DESTROY => {
                app.shutdown_services();
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub(super) unsafe extern "system" fn sub_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PiruWampApp;
    if !ptr.is_null() {
        let app = &mut *ptr;
        match msg {
            WM_COMMAND => {
                let id = wparam.0 & 0xFFFF;
                let code = ((wparam.0 >> 16) & 0xFFFF) as u16;
                app.handle_command(id, code);
                return LRESULT(0);
            }
            WM_CTLCOLORSTATIC => {
                let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as _);
                let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
                let _ = windows::Win32::Graphics::Gdi::SetBkColor(hdc, COLORREF(BG_COLOR));
                return LRESULT(app.fonts.bg_brush.0 as isize);
            }
            WM_CLOSE => {
                if app.hwnd_create_proj == Some(hwnd) {
                    app.hwnd_create_proj = None;
                } else if app.hwnd_proj_config == Some(hwnd) {
                    app.hwnd_proj_config = None;
                    app.proj_config_target = None;
                } else if app.hwnd_about == Some(hwnd) {
                    app.hwnd_about = None;
                } else if app.hwnd_ports == Some(hwnd) {
                    app.hwnd_ports = None;
                } else if app.hwnd_settings == Some(hwnd) {
                    app.hwnd_settings = None;
                } else if app.hwnd_extensions == Some(hwnd) {
                    app.hwnd_extensions = None;
                } else if app.hwnd_insights == Some(hwnd) {
                    app.hwnd_insights = None;
                } else if app.hwnd_repo == Some(hwnd) {
                    app.hwnd_repo = None;
                } else if app.hwnd_setup == Some(hwnd) {
                    return LRESULT(0);
                }
                let _ = DestroyWindow(hwnd);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

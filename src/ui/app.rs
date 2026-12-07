use std::collections::BTreeMap;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, DT_END_ELLIPSIS, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, Ellipse, EndPaint, FillRect, HBRUSH, InvalidateRect, PAINTSTRUCT,
    PS_SOLID, RoundRect, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Controls::{
    EM_SETSEL, ICC_PROGRESS_CLASS, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
    PBM_SETPOS, PBM_SETRANGE32, PROGRESS_CLASSW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL,
    CB_SETCURSEL, CheckMenuItem, CreateMenu, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyWindow, DispatchMessageW, GWLP_USERDATA, GetClientRect, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, HICON, HMENU,
    IDC_ARROW, IDI_APPLICATION, IMAGE_ICON, IsIconic, IsWindow, LBS_NOTIFY, LB_ADDSTRING,
    LB_GETCURSEL, LB_RESETCONTENT, LR_DEFAULTSIZE, LR_LOADFROMFILE, LoadCursorW, LoadIconW,
    LoadImageW, MB_ICONINFORMATION, MB_OK, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    MF_UNCHECKED, MSG, MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassExW, SM_CXSCREEN,
    SM_CYSCREEN, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, SetMenu, SetTimer,
    SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DESTROY, WM_PAINT,
    WM_SETFONT, WM_TIMER, WNDCLASSEXW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_CLIENTEDGE, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
};
use windows::core::PCWSTR;

use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{is_port_in_use, open_file_in_editor, open_path_in_shell};
use crate::managers::live_monitor::{MonitorEvent, live_monitor};
use crate::managers::php_manager::PHPManager;
use crate::managers::repositories::{ComponentKind, Repository};
use crate::managers::setup_manager::{ServiceOption, SetupManager};
use crate::managers::vhost::VHostManager;
use crate::services::apache::ApacheService;
use crate::services::mariadb::MariaDBService;
use crate::ui::theme::{
    ACCENT_COLOR, ACCENT_SOFT, BG_COLOR, BORDER_COLOR, MUTED_TEXT, PANEL_COLOR, SUCCESS_COLOR,
    SUCCESS_SOFT, TEXT_COLOR, UiFonts, apply_win11_window_style, to_wide,
};
use crate::ui::tray_icon::{TrayCommand, TrayIconManager, WM_TRAY_WAKE};

const TIMER_TICK_ID: usize = 1;

// Control IDs - Main Window
const ID_TAB_CONTROL: usize = 101;
const ID_TAB_LOCATIONS: usize = 102;

const ID_APACHE_TOGGLE: usize = 201;
const ID_APACHE_RESTART: usize = 202;
const ID_MARIADB_TOGGLE: usize = 203;

const ID_QA_BOTH: usize = 210;
const ID_QA_LOCALHOST: usize = 211;
const ID_QA_PHPMYADMIN: usize = 212;
const ID_QA_CREATE_PROJ: usize = 213;

const ID_PROJ_REFRESH: usize = 220;
const ID_PROJ_OPEN: usize = 221;
const ID_PROJ_COMBO: usize = 222;
const ID_PROJ_HOSTS: usize = 223;
const ID_PROJ_CONFIG: usize = 224;
const ID_PROJ_HOSTS_NPP: usize = 225;

const ID_LOG_PHP: usize = 230;
const ID_LOG_APACHE: usize = 231;
const ID_LOG_CLEAR: usize = 232;
const ID_LOG_CONSOLE: usize = 233;

// Locations Tab IDs
const ID_LOC_WWW_EDIT: usize = 301;
const ID_LOC_WWW_APPLY: usize = 302;
const ID_LOC_WWW_RESTORE: usize = 303;
const ID_LOC_WWW_OPEN: usize = 304;
const ID_LOC_OPEN_ROOT: usize = 305;
const ID_LOC_OPEN_DATA: usize = 306;
const ID_LOC_OPEN_TMP: usize = 307;
const ID_LOC_EDITOR_NOTEPAD: usize = 308;
const ID_LOC_EDITOR_NPP: usize = 309;
const ID_LOC_OPEN_HOSTS: usize = 310;

// Menu IDs
const IDM_MINIMIZE_TRAY: usize = 1001;
const IDM_START_MINIMIZED: usize = 1002;
const IDM_HIDE_TRAY: usize = 1003;
const IDM_EXIT: usize = 1004;
const IDM_EDITOR_NOTEPAD: usize = 1005;
const IDM_EDITOR_NPP: usize = 1006;
const IDM_PROJ_REFRESH: usize = 1010;
const IDM_PHP_INI: usize = 1020;
const IDM_PHP_EXT: usize = 1021;
const IDM_PHP_VERSIONS: usize = 1022;
const IDM_APACHE_CONF: usize = 1030;
const IDM_APACHE_REWRITE: usize = 1031;
const IDM_APACHE_VERSIONS: usize = 1032;
const IDM_MARIADB_INI: usize = 1040;
const IDM_MARIADB_VERSIONS: usize = 1041;
const IDM_PMA_VERSIONS: usize = 1042;
const IDM_PMA_INSTALL_THEME: usize = 1043;
const IDM_LOC_TAB: usize = 1050;
const IDM_LOC_WWW: usize = 1051;
const IDM_LOC_ROOT: usize = 1052;
const IDM_LOC_HOSTS: usize = 1053;
const IDM_LOC_HOSTS_NPP: usize = 1054;
const IDM_INSIGHTS: usize = 1060;
const IDM_ABOUT: usize = 1070;
const IDM_PROJ_BASE: usize = 2000;

// Secondary Windows IDs
const ID_CREATE_PROJ_EDIT: usize = 3001;
const ID_CREATE_PROJ_OK: usize = 3002;
const ID_CREATE_PROJ_CANCEL: usize = 3003;

const ID_EXT_FILTER: usize = 3101;
const ID_EXT_RELOAD: usize = 3102;
const ID_EXT_LIST: usize = 3103;
const ID_EXT_TOGGLE: usize = 3104;

const ID_INS_ALL: usize = 3201;
const ID_INS_HTTP: usize = 3202;
const ID_INS_LOG: usize = 3203;
const ID_INS_QUERY: usize = 3204;
const ID_INS_DUMP: usize = 3205;
const ID_INS_CLEAR: usize = 3206;
const ID_INS_TOGGLE: usize = 3207;
const ID_INS_LIST: usize = 3208;
const ID_INS_DETAILS: usize = 3209;

const ID_REPO_REFRESH: usize = 3301;
const ID_REPO_LIST: usize = 3302;
const ID_REPO_ACTION: usize = 3303;
const ID_REPO_PROGRESS: usize = 3304;
const ID_REPO_PHP_UP: usize = 3305;
const ID_REPO_PHP_MEM: usize = 3306;
const ID_REPO_PHP_SAVE: usize = 3307;
const ID_REPO_PHP_IMAGICK: usize = 3308;

const ID_SETUP_COMBO_BASE: usize = 3400;
const ID_SETUP_INSTALL: usize = 3450;
const ID_SETUP_PROGRESS: usize = 3451;
const ID_SETUP_STATUS: usize = 3452;

const ID_PROJ_CFG_SUBPATH: usize = 3501;
const ID_PROJ_CFG_PRESET_ROOT: usize = 3502;
const ID_PROJ_CFG_PRESET_PUBLIC: usize = 3503;
const ID_PROJ_CFG_PRESET_WEB: usize = 3504;
const ID_PROJ_CFG_SAVE: usize = 3505;
const ID_PROJ_CFG_CANCEL: usize = 3506;
const ID_ABOUT_CLOSE: usize = 3510;

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainTab {
    Control,
    Locations,
}

#[derive(Clone, Default)]
struct DownloadState {
    active: bool,
    status: String,
    detail: String,
    progress: u8,
    done: bool,
    success: bool,
}

pub struct PiruWampApp {
    hwnd: HWND,
    fonts: UiFonts,
    in_modal: bool,

    apache: Arc<ApacheService>,
    mariadb: Arc<MariaDBService>,
    apache_running: Arc<AtomicBool>,
    mariadb_running: Arc<AtomicBool>,
    service_busy: Arc<AtomicBool>,
    status_refresh_running: Arc<AtomicBool>,
    pending_alert: Arc<Mutex<Option<(String, String)>>>,
    last_status_check: Instant,

    tray: TrayIconManager,
    tray_rx: Receiver<TrayCommand>,
    tray_notified: bool,
    should_quit: bool,

    active_tab: MainTab,
    logs: Vec<String>,
    projects: Vec<String>,
    minimize_to_tray: bool,
    start_minimized: bool,

    // Main controls
    menu_bar: HMENU,
    sys_menu: HMENU,
    proj_menu: HMENU,
    btn_tab_control: HWND,
    btn_tab_locations: HWND,
    btn_apache_toggle: HWND,
    btn_apache_restart: HWND,
    btn_mariadb_toggle: HWND,
    btn_qa_both: HWND,
    btn_qa_localhost: HWND,
    btn_qa_pma: HWND,
    btn_qa_create: HWND,
    combo_projects: HWND,
    btn_proj_open: HWND,
    btn_proj_config: HWND,
    btn_proj_refresh: HWND,
    btn_proj_hosts: HWND,
    btn_proj_hosts_npp: HWND,
    btn_log_php: HWND,
    btn_log_apache: HWND,
    btn_log_clear: HWND,
    edit_console: HWND,

    // Locations controls
    edit_www: HWND,
    btn_www_apply: HWND,
    btn_www_restore: HWND,
    btn_www_open: HWND,
    btn_open_root: HWND,
    btn_open_data: HWND,
    btn_open_tmp: HWND,
    btn_loc_notepad: HWND,
    btn_loc_npp: HWND,
    btn_loc_hosts: HWND,

    // Secondary windows
    hwnd_create_proj: Option<HWND>,
    hwnd_extensions: Option<HWND>,
    ext_list: Vec<(String, bool)>,
    ext_filtered: Vec<(String, bool)>,

    hwnd_insights: Option<HWND>,
    insights_filter: String,
    insights_events: Vec<MonitorEvent>,

    hwnd_repo: Option<HWND>,
    repo_kind: Option<ComponentKind>,
    repo_items: Vec<(String, String, bool, bool)>,
    repo_dl: Arc<Mutex<DownloadState>>,
    repo_refresh_done: Arc<AtomicBool>,

    hwnd_setup: Option<HWND>,
    setup_options: Vec<ServiceOption>,
    setup_selections: BTreeMap<String, String>,
    setup_dl: Arc<Mutex<DownloadState>>,

    hwnd_proj_config: Option<HWND>,
    proj_config_target: Option<String>,
    hwnd_about: Option<HWND>,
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

            let hicon = Self::load_window_icon(icon_path.as_ref());
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(main_wnd_proc),
                hInstance: hinstance,
                hIcon: hicon,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH(0 as _),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                hIconSm: hicon,
                ..zeroed()
            };
            RegisterClassExW(&wc);

            let screen_w = GetSystemMetrics(SM_CXSCREEN);
            let screen_h = GetSystemMetrics(SM_CYSCREEN);
            let win_w = 720;
            let win_h = 676;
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

            let mut app = Box::new(Self::new(hwnd, icon_path, start_minimized));
            app.build_menu_bar();
            app.build_controls(hinstance);
            app.sync_tab_visibility();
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

    fn load_window_icon(icon_path: Option<&PathBuf>) -> HICON {
        unsafe {
            if let Some(p) = icon_path {
                if p.exists() {
                    let w = to_wide(&p.to_string_lossy());
                    if let Ok(h) =
                        LoadImageW(None, PCWSTR(w.as_ptr()), IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE)
                    {
                        return HICON(h.0);
                    }
                }
            }
            LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
        }
    }

    fn new(hwnd: HWND, icon_path: Option<PathBuf>, _start_minimized: bool) -> Self {
        let apache = Arc::new(ApacheService::new());
        let mariadb = Arc::new(MariaDBService::new());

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

        let apache_running = Arc::new(AtomicBool::new(apache.is_running()));
        let mariadb_running = Arc::new(AtomicBool::new(mariadb.is_running()));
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
            in_modal: false,
            apache,
            mariadb,
            apache_running,
            mariadb_running,
            service_busy: Arc::new(AtomicBool::new(false)),
            status_refresh_running: Arc::new(AtomicBool::new(false)),
            pending_alert: Arc::new(Mutex::new(None)),
            last_status_check: Instant::now(),
            tray,
            tray_rx: rx,
            tray_notified: false,
            should_quit: false,
            active_tab: MainTab::Control,
            logs: logger().get_history(),
            projects: Vec::new(),
            minimize_to_tray: config().minimize_to_tray(),
            start_minimized: config().start_minimized(),
            menu_bar: HMENU::default(),
            sys_menu: HMENU::default(),
            proj_menu: HMENU::default(),
            btn_tab_control: HWND::default(),
            btn_tab_locations: HWND::default(),
            btn_apache_toggle: HWND::default(),
            btn_apache_restart: HWND::default(),
            btn_mariadb_toggle: HWND::default(),
            btn_qa_both: HWND::default(),
            btn_qa_localhost: HWND::default(),
            btn_qa_pma: HWND::default(),
            btn_qa_create: HWND::default(),
            combo_projects: HWND::default(),
            btn_proj_open: HWND::default(),
            btn_proj_config: HWND::default(),
            btn_proj_refresh: HWND::default(),
            btn_proj_hosts: HWND::default(),
            btn_proj_hosts_npp: HWND::default(),
            btn_log_php: HWND::default(),
            btn_log_apache: HWND::default(),
            btn_log_clear: HWND::default(),
            edit_console: HWND::default(),
            edit_www: HWND::default(),
            btn_www_apply: HWND::default(),
            btn_www_restore: HWND::default(),
            btn_www_open: HWND::default(),
            btn_open_root: HWND::default(),
            btn_open_data: HWND::default(),
            btn_open_tmp: HWND::default(),
            btn_loc_notepad: HWND::default(),
            btn_loc_npp: HWND::default(),
            btn_loc_hosts: HWND::default(),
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
            IDM_APACHE_VERSIONS,
            PCWSTR(to_wide("Administrar Versiones de Apache").as_ptr()),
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
        let _ = AppendMenuW(
            menu_bar,
            MF_POPUP,
            db_menu.0 as usize,
            PCWSTR(to_wide("MariaDB").as_ptr()),
        );

        let loc_menu = CreatePopupMenu().unwrap_or_default();
        let _ = AppendMenuW(
            loc_menu,
            MF_STRING,
            IDM_LOC_TAB,
            PCWSTR(to_wide("Ver Pestana de Ubicaciones").as_ptr()),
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

    unsafe fn build_controls(&mut self, hinstance: HINSTANCE) {
        self.btn_tab_control = self.create_btn(hinstance, "Control", ID_TAB_CONTROL, 500, 22, 86, 30, true);
        self.btn_tab_locations = self.create_btn(hinstance, "Ubicaciones", ID_TAB_LOCATIONS, 594, 22, 94, 30, false);

        // Control Tab: Service Cards
        self.btn_apache_toggle = self.create_btn(hinstance, "Iniciar", ID_APACHE_TOGGLE, 30, 142, 200, 30, true);
        self.btn_apache_restart = self.create_btn(hinstance, "Reiniciar", ID_APACHE_RESTART, 238, 142, 92, 30, false);
        self.btn_mariadb_toggle = self.create_btn(hinstance, "Iniciar", ID_MARIADB_TOGGLE, 374, 142, 300, 30, true);

        // Quick Actions
        self.btn_qa_both = self.create_btn(hinstance, "Iniciar Ambos", ID_QA_BOTH, 30, 230, 152, 30, false);
        self.btn_qa_localhost = self.create_btn(hinstance, "Localhost", ID_QA_LOCALHOST, 190, 230, 152, 30, false);
        self.btn_qa_pma = self.create_btn(hinstance, "phpMyAdmin", ID_QA_PHPMYADMIN, 350, 230, 152, 30, false);
        self.btn_qa_create = self.create_btn(hinstance, "Crear Proyecto", ID_QA_CREATE_PROJ, 510, 230, 164, 30, true);

        // Projects card (2 balanced rows)
        self.btn_proj_refresh = self.create_btn(hinstance, "Refrescar", ID_PROJ_REFRESH, 434, 290, 78, 24, false);
        self.btn_proj_hosts = self.create_btn(hinstance, "Hosts", ID_PROJ_HOSTS, 518, 290, 68, 24, false);
        self.btn_proj_hosts_npp = self.create_btn(hinstance, "Hosts N++", ID_PROJ_HOSTS_NPP, 592, 290, 82, 24, false);

        let combo_cls = to_wide("COMBOBOX");
        self.combo_projects = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(combo_cls.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_VSCROLL,
            30,
            324,
            452,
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
        self.btn_proj_open = self.create_btn(hinstance, "Abrir Sitio", ID_PROJ_OPEN, 490, 322, 90, 28, false);
        self.btn_proj_config = self.create_btn(hinstance, "Configurar", ID_PROJ_CONFIG, 586, 322, 88, 28, false);

        // Console header buttons + multiline edit
        self.btn_log_php = self.create_btn(hinstance, "php_errors.log", ID_LOG_PHP, 386, 380, 102, 24, false);
        self.btn_log_apache = self.create_btn(hinstance, "Apache error.log", ID_LOG_APACHE, 494, 380, 114, 24, false);
        self.btn_log_clear = self.create_btn(hinstance, "Limpiar", ID_LOG_CLEAR, 614, 380, 74, 24, false);

        let edit_cls = to_wide("EDIT");
        self.edit_console = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(edit_cls.as_ptr()),
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_VSCROLL | WINDOW_STYLE(0x0004 | 0x0040 | 0x0800),
            16,
            410,
            672,
            196,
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

        // Locations Tab controls
        let www_val = to_wide(&config().www_path().to_string_lossy());
        self.edit_www = CreateWindowExW(
            WS_EX_CLIENTEDGE,
            PCWSTR(edit_cls.as_ptr()),
            PCWSTR(www_val.as_ptr()),
            WS_CHILD | WS_TABSTOP | WINDOW_STYLE(0x0080),
            30,
            122,
            400,
            26,
            Some(self.hwnd),
            Some(HMENU(ID_LOC_WWW_EDIT as _)),
            Some(hinstance),
            None,
        )
        .unwrap_or_default();
        let _ = PostMessageW(
            Some(self.edit_www),
            WM_SETFONT,
            WPARAM(self.fonts.body.0 as usize),
            LPARAM(1),
        );

        self.btn_www_apply = self.create_btn(hinstance, "Aplicar", ID_LOC_WWW_APPLY, 438, 120, 74, 28, true);
        self.btn_www_restore = self.create_btn(hinstance, "Restaurar", ID_LOC_WWW_RESTORE, 518, 120, 82, 28, false);
        self.btn_www_open = self.create_btn(hinstance, "Abrir", ID_LOC_WWW_OPEN, 606, 120, 68, 28, false);

        self.btn_open_root = self.create_btn(hinstance, "Abrir", ID_LOC_OPEN_ROOT, 606, 214, 68, 26, false);
        self.btn_open_data = self.create_btn(hinstance, "Abrir", ID_LOC_OPEN_DATA, 606, 248, 68, 26, false);
        self.btn_open_tmp = self.create_btn(hinstance, "Abrir", ID_LOC_OPEN_TMP, 606, 282, 68, 26, false);

        self.btn_loc_notepad = self.create_btn(hinstance, "Usar Notepad", ID_LOC_EDITOR_NOTEPAD, 356, 526, 106, 28, false);
        self.btn_loc_npp = self.create_btn(hinstance, "Usar Notepad++", ID_LOC_EDITOR_NPP, 468, 526, 114, 28, false);
        self.btn_loc_hosts = self.create_btn(hinstance, "Abrir Hosts", ID_LOC_OPEN_HOSTS, 588, 526, 86, 28, false);
    }

    unsafe fn sync_tab_visibility(&self) {
        let is_ctrl = self.active_tab == MainTab::Control;
        let show_ctrl = if is_ctrl { SW_SHOW } else { SW_HIDE };
        let show_loc = if is_ctrl { SW_HIDE } else { SW_SHOW };

        for h in [
            self.btn_apache_toggle,
            self.btn_apache_restart,
            self.btn_mariadb_toggle,
            self.btn_qa_both,
            self.btn_qa_localhost,
            self.btn_qa_pma,
            self.btn_qa_create,
            self.combo_projects,
            self.btn_proj_open,
            self.btn_proj_config,
            self.btn_proj_refresh,
            self.btn_proj_hosts,
            self.btn_proj_hosts_npp,
            self.btn_log_php,
            self.btn_log_apache,
            self.btn_log_clear,
            self.edit_console,
        ] {
            let _ = ShowWindow(h, show_ctrl);
        }

        for h in [
            self.edit_www,
            self.btn_www_apply,
            self.btn_www_restore,
            self.btn_www_open,
            self.btn_open_root,
            self.btn_open_data,
            self.btn_open_tmp,
            self.btn_loc_notepad,
            self.btn_loc_npp,
            self.btn_loc_hosts,
        ] {
            let _ = ShowWindow(h, show_loc);
        }

        let _ = InvalidateRect(Some(self.hwnd), None, true);
    }

    unsafe fn update_service_buttons(&self) {
        let ap_on = self.apache_running.load(Ordering::SeqCst);
        let db_on = self.mariadb_running.load(Ordering::SeqCst);

        let ap_txt = to_wide(if ap_on { "Detener" } else { "Iniciar" });
        let _ = SetWindowTextW(self.btn_apache_toggle, PCWSTR(ap_txt.as_ptr()));
        let _ = EnableWindow(self.btn_apache_restart, ap_on);

        let db_txt = to_wide(if db_on { "Detener" } else { "Iniciar" });
        let _ = SetWindowTextW(self.btn_mariadb_toggle, PCWSTR(db_txt.as_ptr()));

        let both_txt = to_wide(if ap_on && db_on {
            "Detener Ambos"
        } else {
            "Iniciar Ambos"
        });
        let _ = SetWindowTextW(self.btn_qa_both, PCWSTR(both_txt.as_ptr()));

        let _ = InvalidateRect(Some(self.hwnd), None, false);
    }

    unsafe fn update_projects_ui(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{
            CB_RESETCONTENT, DeleteMenu, GetMenuItemCount, MF_BYPOSITION,
        };

        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            self.combo_projects,
            CB_RESETCONTENT,
            None,
            None,
        );
        for p in &self.projects {
            let w = to_wide(&format!("{}.test", p));
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                self.combo_projects,
                CB_ADDSTRING,
                None,
                Some(LPARAM(w.as_ptr() as isize)),
            );
        }
        if !self.projects.is_empty() {
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                self.combo_projects,
                CB_SETCURSEL,
                Some(WPARAM(0)),
                None,
            );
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
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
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
    }

    fn refresh_service_flags(&mut self) {
        self.apache_running
            .store(self.apache.is_running(), Ordering::SeqCst);
        self.mariadb_running
            .store(self.mariadb.is_running(), Ordering::SeqCst);
    }

    fn refresh_service_flags_async(&self) {
        if self.status_refresh_running.swap(true, Ordering::SeqCst) {
            return;
        }
        let apache = self.apache.clone();
        let mariadb = self.mariadb.clone();
        let ap_flag = self.apache_running.clone();
        let db_flag = self.mariadb_running.clone();
        let running_guard = self.status_refresh_running.clone();
        thread::spawn(move || {
            ap_flag.store(apache.is_running(), Ordering::SeqCst);
            db_flag.store(mariadb.is_running(), Ordering::SeqCst);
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
        if !apache.is_running() && is_port_in_use(80) {
            let msg = "El puerto 80 ya esta en uso por otro programa. Deten ese servicio antes de iniciar Apache.".to_string();
            logger().log(&msg, "Apache");
            if let Ok(mut g) = alert.lock() {
                *g = Some(("Conflicto de Puerto (80)".to_string(), msg));
            }
            return;
        }
        apache.start();
    }

    fn start_mariadb_with_check(mariadb: &MariaDBService, alert: &Mutex<Option<(String, String)>>) {
        if !mariadb.is_running() && is_port_in_use(3306) {
            let msg = "El puerto 3306 ya esta en uso por otro programa. Deten ese servicio antes de iniciar MariaDB.".to_string();
            logger().log(&msg, "MariaDB");
            if let Ok(mut g) = alert.lock() {
                *g = Some(("Conflicto de Puerto (3306)".to_string(), msg));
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
        if !self.apache.is_running() {
            if is_port_in_use(80) {
                self.show_alert(
                    "Conflicto de Puerto (80)",
                    "El puerto 80 ya esta en uso por otro programa.",
                );
                return;
            }
            self.apache.start();
            self.refresh_service_flags();
            unsafe { self.update_service_buttons() };
        }
        open_path_in_shell("http://localhost");
    }

    fn open_phpmyadmin(&mut self) {
        if !self.apache.is_running() {
            if is_port_in_use(80) {
                self.show_alert(
                    "Conflicto de Puerto (80)",
                    "El puerto 80 ya esta en uso por otro programa.",
                );
                return;
            }
            self.apache.start();
        }
        if !self.mariadb.is_running() {
            if is_port_in_use(3306) {
                self.show_alert(
                    "Conflicto de Puerto (3306)",
                    "El puerto 3306 ya esta en uso por otro programa.",
                );
                return;
            }
            self.mariadb.start();
        }
        self.refresh_service_flags();
        unsafe { self.update_service_buttons() };
        open_path_in_shell("http://localhost/phpmyadmin");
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
            unsafe { self.update_service_buttons() };
        }

        if let Some(hwnd_s) = self.hwnd_setup {
            let dl = self.setup_dl.lock().unwrap().clone();
            if dl.active || dl.done {
                unsafe {
                    if let Ok(pb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                        Some(hwnd_s),
                        ID_SETUP_PROGRESS as i32,
                    ) {
                        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                            pb,
                            PBM_SETPOS,
                            Some(WPARAM(dl.progress as usize)),
                            None,
                        );
                    }
                    if let Ok(st) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                        Some(hwnd_s),
                        ID_SETUP_STATUS as i32,
                    ) {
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
                    if let Ok(btn) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                        Some(hwnd_r),
                        ID_REPO_REFRESH as i32,
                    ) {
                        let _ = SetWindowTextW(btn, PCWSTR(to_wide("Actualizar lista").as_ptr()));
                        let _ = EnableWindow(btn, true);
                    }
                }
                self.refresh_repo_list();
            }
            let dl = self.repo_dl.lock().unwrap().clone();
            if dl.active || dl.done {
                unsafe {
                    if let Ok(pb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                        Some(hwnd_r),
                        ID_REPO_PROGRESS as i32,
                    ) {
                        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                            pb,
                            PBM_SETPOS,
                            Some(WPARAM(dl.progress as usize)),
                            None,
                        );
                    }
                }
            }
            if dl.done {
                let ok = dl.success;
                {
                    let mut g = self.repo_dl.lock().unwrap();
                    g.done = false;
                    g.active = false;
                }
                if self.repo_kind == Some(ComponentKind::Php) && ok {
                    self.restart_apache_if_running();
                }
                self.refresh_repo_list();
            }
        }

        if self.hwnd_insights.is_some() && live_monitor().is_running() {
            self.refresh_insights_list();
        }
    }

    unsafe fn paint(&self) {
        let mut ps: PAINTSTRUCT = zeroed();
        let hdc = BeginPaint(self.hwnd, &mut ps);
        let mut rc: RECT = zeroed();
        let _ = GetClientRect(self.hwnd, &mut rc);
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
        let _ = windows::Win32::Graphics::Gdi::MoveToEx(hdc, 16, 66, None);
        let _ = windows::Win32::Graphics::Gdi::LineTo(hdc, 688, 66);

        // Active tab indicator bar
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

            draw_svc_header(16, "Apache", config().active_apache_version(), "Puerto 80", ap_on);
            draw_svc_header(360, "MariaDB", config().active_mariadb_version(), "Puerto 3306", db_on);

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
                ("Apache", config().active_apache_version(), 378),
                ("PHP", config().active_php_version(), 402),
                ("MariaDB", config().active_mariadb_version(), 426),
                ("phpMyAdmin", config().active_phpmyadmin_version(), 450),
            ];
            for (svc, ver, y) in versions {
                let _ = SelectObject(hdc, self.fonts.body.into());
                let _ = SetTextColor(hdc, COLORREF(TEXT_COLOR));
                let mut rs = RECT { left: 30, top: y, right: 180, bottom: y + 20 };
                let mut ts = to_wide(svc);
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

    fn center_over_main(&self, w: i32, h: i32) -> (i32, i32) {
        let mut rc: RECT = unsafe { zeroed() };
        if unsafe { GetWindowRect(self.hwnd, &mut rc) }.is_ok() {
            let cx = (rc.left + rc.right) / 2;
            let cy = (rc.top + rc.bottom) / 2;
            return ((cx - w / 2).max(20), (cy - h / 2).max(20));
        }
        (220, 160)
    }

    fn open_about_window(&mut self) {
        unsafe {
            if let Some(h) = self.hwnd_about {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            Self::register_sub_class(hinstance, &cls);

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
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut PiruWampApp as isize);
            apply_win11_window_style(hwnd);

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

    fn open_create_project_window(&mut self) {
        unsafe {
            if let Some(h) = self.hwnd_create_proj {
                if IsWindow(Some(h)).as_bool() {
                    let _ = SetForegroundWindow(h);
                    return;
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            Self::register_sub_class(hinstance, &cls);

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
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut PiruWampApp as isize);
            apply_win11_window_style(hwnd);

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

    fn open_project_config_window(&mut self, project_name: &str) {
        self.proj_config_target = Some(project_name.to_string());
        unsafe {
            if let Some(h) = self.hwnd_proj_config {
                if IsWindow(Some(h)).as_bool() {
                    let _ = DestroyWindow(h);
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            Self::register_sub_class(hinstance, &cls);

            let (px, py) = self.center_over_main(440, 215);
            let title = to_wide(&format!("Configurar Proyecto: {}", project_name));
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                px,
                py,
                440,
                215,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut PiruWampApp as isize);
            apply_win11_window_style(hwnd);

            let lbl_cls = to_wide("STATIC");
            let lbl_txt = to_wide("Subcarpeta DocumentRoot (ej. public para Laravel, vacio = raiz):");
            let lbl = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(lbl_cls.as_ptr()),
                PCWSTR(lbl_txt.as_ptr()),
                WS_CHILD | WS_VISIBLE,
                16,
                14,
                396,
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
                392,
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
                    78,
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
                PCWSTR(to_wide("Guardar y Aplicar").as_ptr()),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
                172,
                130,
                140,
                28,
                Some(hwnd),
                Some(HMENU(ID_PROJ_CFG_SAVE as _)),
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
                320,
                130,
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

    fn open_extensions_window(&mut self) {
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
            Self::register_sub_class(hinstance, &cls);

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
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut PiruWampApp as isize);
            apply_win11_window_style(hwnd);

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

    fn refresh_extensions_list(&mut self) {
        let Some(hwnd) = self.hwnd_extensions else { return };
        unsafe {
            let filter = Self::get_child_text(hwnd, ID_EXT_FILTER as i32).to_lowercase();
            let Ok(lb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(hwnd), ID_EXT_LIST as i32) else {
                return;
            };
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(lb, LB_RESETCONTENT, None, None);
            self.ext_filtered.clear();
            for (name, enabled) in &self.ext_list {
                if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                    continue;
                }
                self.ext_filtered.push((name.clone(), *enabled));
                let mark = if *enabled { "[Activa] " } else { "[Inactiva] " };
                let w = to_wide(&format!("{}{}", mark, name));
                let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    lb,
                    LB_ADDSTRING,
                    None,
                    Some(LPARAM(w.as_ptr() as isize)),
                );
            }
        }
    }

    fn open_insights_window(&mut self) {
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
            Self::register_sub_class(hinstance, &cls);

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
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut PiruWampApp as isize);
            apply_win11_window_style(hwnd);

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

    fn refresh_insights_list(&mut self) {
        let Some(hwnd) = self.hwnd_insights else { return };
        unsafe {
            let Ok(lb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(hwnd), ID_INS_LIST as i32) else {
                return;
            };
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(lb, LB_RESETCONTENT, None, None);
            let events = live_monitor().get_events();
            self.insights_events.clear();
            for evt in events.into_iter().rev() {
                if self.insights_filter != "ALL" && evt.event_type != self.insights_filter {
                    continue;
                }
                let line = format!("[{}] [{}] {}", evt.time, evt.badge, evt.title);
                self.insights_events.push(evt);
                let w = to_wide(&line);
                let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    lb,
                    LB_ADDSTRING,
                    None,
                    Some(LPARAM(w.as_ptr() as isize)),
                );
            }
        }
    }

    fn open_repo_window(&mut self, kind: ComponentKind) {
        self.repo_kind = Some(kind);
        let title = match kind {
            ComponentKind::Apache => "Gestor de Versiones de Apache",
            ComponentKind::Php => "Gestor de Versiones de PHP",
            ComponentKind::MariaDb => "Gestor de Versiones de MariaDB",
            ComponentKind::PhpMyAdmin => "Gestor de Versiones de phpMyAdmin",
        };
        unsafe {
            if let Some(h) = self.hwnd_repo {
                if IsWindow(Some(h)).as_bool() {
                    let _ = DestroyWindow(h);
                }
            }
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            Self::register_sub_class(hinstance, &cls);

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
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut PiruWampApp as isize);
            apply_win11_window_style(hwnd);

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
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                pb,
                PBM_SETRANGE32,
                Some(WPARAM(0)),
                Some(LPARAM(100)),
            );

            if kind == ComponentKind::Php {
                let (up, mem) = PHPManager::get_php_limits();
                let lbl_cls = to_wide("STATIC");
                let l_up = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(lbl_cls.as_ptr()),
                    PCWSTR(to_wide("upload_max (MB):").as_ptr()),
                    WS_CHILD | WS_VISIBLE,
                    14,
                    290,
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
                    288,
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
                    290,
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
                    288,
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
                    326,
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
                    326,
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

    fn refresh_repo_list(&mut self) {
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
            ComponentKind::PhpMyAdmin => config().active_phpmyadmin_version(),
        };

        self.repo_items.clear();
        unsafe {
            let Ok(lb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(hwnd), ID_REPO_LIST as i32) else {
                return;
            };
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(lb, LB_RESETCONTENT, None, None);
            for (name, url) in available {
                let is_inst = installed.contains(&name);
                let is_act = active.as_deref() == Some(name.as_str());
                let tag = if is_act {
                    "[Activo]"
                } else if is_inst {
                    "[Instalado]"
                } else {
                    "[Disponible]"
                };
                let line = format!("{}  {}", name, tag);
                self.repo_items.push((name, url, is_inst, is_act));
                let w = to_wide(&line);
                let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    lb,
                    LB_ADDSTRING,
                    None,
                    Some(LPARAM(w.as_ptr() as isize)),
                );
            }
        }
    }

    fn open_setup_window(&mut self) {
        unsafe {
            let hinstance: HINSTANCE = GetModuleHandleW(PCWSTR::null()).unwrap_or_default().into();
            let cls = to_wide("PiruWampSubWinClass");
            Self::register_sub_class(hinstance, &cls);

            let height = 140 + (self.setup_options.len() as i32 * 36);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(cls.as_ptr()),
                PCWSTR(to_wide("Asistente de Configuracion Inicial").as_ptr()),
                WS_OVERLAPPED | WS_CAPTION | WS_VISIBLE,
                220,
                160,
                460,
                height,
                Some(self.hwnd),
                None,
                Some(hinstance),
                None,
            )
            .unwrap_or_default();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut PiruWampApp as isize);
            apply_win11_window_style(hwnd);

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
                    let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                        cb,
                        CB_ADDSTRING,
                        None,
                        Some(LPARAM(w.as_ptr() as isize)),
                    );
                }
                let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    cb,
                    CB_SETCURSEL,
                    Some(WPARAM(sel_idx)),
                    None,
                );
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
            let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                pb,
                PBM_SETRANGE32,
                Some(WPARAM(0)),
                Some(LPARAM(100)),
            );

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

    unsafe fn register_sub_class(hinstance: HINSTANCE, cls: &[u16]) {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(sub_wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: CreateSolidBrush(COLORREF(BG_COLOR)),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..zeroed()
        };
        RegisterClassExW(&wc);
    }

    unsafe fn get_child_text(parent: HWND, id: i32) -> String {
        let Ok(ctrl) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(parent), id) else {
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

    unsafe fn toggle_selected_extension(&mut self) {
        if let Some(h) = self.hwnd_extensions {
            if let Ok(lb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), ID_EXT_LIST as i32) {
                let sel = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    lb,
                    LB_GETCURSEL,
                    None,
                    None,
                )
                .0;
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
            if let Ok(lb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), ID_REPO_LIST as i32) {
                let sel = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    lb,
                    LB_GETCURSEL,
                    None,
                    None,
                )
                .0;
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
                        }
                        self.refresh_repo_list();
                    } else if !self.repo_dl.lock().unwrap().active {
                        let state = self.repo_dl.clone();
                        {
                            let mut g = state.lock().unwrap();
                            g.active = true;
                            g.done = false;
                            g.progress = 0;
                        }
                        thread::spawn(move || {
                            let ok = Repository::download_and_install(kind, &name, &url, |pct| {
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
            }
        }
    }

    fn handle_command(&mut self, id: usize, notify_code: u16) {
        match id {
            ID_TAB_CONTROL => {
                self.active_tab = MainTab::Control;
                unsafe { self.sync_tab_visibility() };
            }
            ID_TAB_LOCATIONS | IDM_LOC_TAB => {
                self.active_tab = MainTab::Locations;
                unsafe { self.sync_tab_visibility() };
            }
            ID_APACHE_TOGGLE => self.toggle_apache(),
            ID_APACHE_RESTART => self.restart_apache_if_running(),
            ID_MARIADB_TOGGLE => self.toggle_mariadb(),
            ID_QA_BOTH => self.toggle_both(),
            ID_QA_LOCALHOST => self.open_localhost(),
            ID_QA_PHPMYADMIN => self.open_phpmyadmin(),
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
                let idx = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    self.combo_projects,
                    CB_GETCURSEL,
                    None,
                    None,
                )
                .0;
                if idx >= 0 && (idx as usize) < self.projects.len() {
                    let url = format!("http://{}.test", self.projects[idx as usize]);
                    open_path_in_shell(&url);
                }
            },
            ID_PROJ_CONFIG => unsafe {
                let idx = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                    self.combo_projects,
                    CB_GETCURSEL,
                    None,
                    None,
                )
                .0;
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
                let txt = Self::get_child_text(self.hwnd, ID_LOC_WWW_EDIT as i32);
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
            },
            ID_LOC_WWW_RESTORE => unsafe {
                config().set_www_path(None);
                let w = to_wide(&config().www_path().to_string_lossy());
                let _ = SetWindowTextW(self.edit_www, PCWSTR(w.as_ptr()));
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
            ID_PROJ_HOSTS | IDM_LOC_HOSTS => {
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
            ID_LOC_OPEN_HOSTS => {
                self.open_hosts_file();
            }
            IDM_EXIT => self.quit_app(),
            IDM_PHP_INI => {
                if let Some(ini) = config().php_ini() {
                    self.open_with_selected_editor(&ini.to_string_lossy());
                }
            }
            IDM_PHP_EXT => self.open_extensions_window(),
            IDM_PHP_VERSIONS => self.open_repo_window(ComponentKind::Php),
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
                    if let Ok(edit) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                        Some(h),
                        ID_PROJ_CFG_SUBPATH as i32,
                    ) {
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
                    if let Ok(b) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), ID_INS_TOGGLE as i32) {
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
                    if let Ok(lb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), ID_INS_LIST as i32) {
                        let sel = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                            lb,
                            LB_GETCURSEL,
                            None,
                            None,
                        )
                        .0;
                        if sel >= 0 && (sel as usize) < self.insights_events.len() {
                            let evt = &self.insights_events[sel as usize];
                            if let Ok(det) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(Some(h), ID_INS_DETAILS as i32) {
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
                        if let Ok(btn) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                            Some(h),
                            ID_REPO_REFRESH as i32,
                        ) {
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
                        if let Ok(cb) = windows::Win32::UI::WindowsAndMessaging::GetDlgItem(
                            Some(h),
                            (ID_SETUP_COMBO_BASE + idx) as i32,
                        ) {
                            let sel = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                                cb,
                                CB_GETCURSEL,
                                None,
                                None,
                            )
                            .0;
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
                    open_path_in_shell(&format!("http://{}.test", self.projects[idx]));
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

unsafe extern "system" fn sub_wnd_proc(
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

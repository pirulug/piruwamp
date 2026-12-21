pub const TIMER_TICK_ID: usize = 1;

// Main Window Controls (Laragon-style layout)
pub const ID_BTN_SETTINGS: usize = 102;

pub const ID_APACHE_TOGGLE: usize = 201;
pub const ID_APACHE_RESTART: usize = 202;
pub const ID_MARIADB_TOGGLE: usize = 203;
pub const ID_MAILPIT_TOGGLE_BTN: usize = 204;
pub const ID_MAILPIT_WEB_BTN: usize = 205;
pub const ID_POSTGRES_TOGGLE_BTN: usize = 206;
pub const ID_POSTGRES_WEB_BTN: usize = 208;
pub const ID_REDIS_TOGGLE_BTN: usize = 207;

pub const ID_QA_BOTH: usize = 210;
pub const ID_QA_LOCALHOST: usize = 211;
pub const ID_QA_PHPMYADMIN: usize = 212;
pub const ID_QA_ROOT: usize = 214;
pub const ID_QA_CREATE_PROJ: usize = 215;

pub const ID_PROJ_REFRESH: usize = 220;
pub const ID_PROJ_OPEN: usize = 221;
pub const ID_PROJ_COMBO: usize = 222;
pub const ID_PROJ_HOSTS: usize = 223;
pub const ID_PROJ_CONFIG: usize = 224;
pub const ID_PROJ_HOSTS_NPP: usize = 225;

pub const ID_LOG_PHP: usize = 230;
pub const ID_LOG_APACHE: usize = 231;
pub const ID_LOG_CLEAR: usize = 232;
pub const ID_LOG_CONSOLE: usize = 233;

// Settings / Locations Window IDs
pub const ID_LOC_WWW_EDIT: usize = 301;
pub const ID_LOC_WWW_APPLY: usize = 302;
pub const ID_LOC_WWW_RESTORE: usize = 303;
pub const ID_LOC_WWW_OPEN: usize = 304;
pub const ID_LOC_OPEN_ROOT: usize = 305;
pub const ID_LOC_OPEN_DATA: usize = 306;
pub const ID_LOC_OPEN_TMP: usize = 307;
pub const ID_LOC_EDITOR_NOTEPAD: usize = 308;
pub const ID_LOC_EDITOR_NPP: usize = 309;
pub const ID_LOC_OPEN_HOSTS: usize = 310;
pub const ID_LOC_CLOSE: usize = 311;

// Menu IDs
pub const IDM_MINIMIZE_TRAY: usize = 1001;
pub const IDM_START_MINIMIZED: usize = 1002;
pub const IDM_HIDE_TRAY: usize = 1003;
pub const IDM_EXIT: usize = 1004;
pub const IDM_EDITOR_NOTEPAD: usize = 1005;
pub const IDM_EDITOR_NPP: usize = 1006;
pub const IDM_PORTS: usize = 1007;
pub const IDM_PROJ_REFRESH: usize = 1010;
pub const IDM_PHP_INI: usize = 1020;
pub const IDM_PHP_EXT: usize = 1021;
pub const IDM_PHP_VERSIONS: usize = 1022;
pub const IDM_PHP_TERMINAL: usize = 1023;
pub const IDM_APACHE_CONF: usize = 1030;
pub const IDM_APACHE_REWRITE: usize = 1031;
pub const IDM_APACHE_VERSIONS: usize = 1032;
pub const IDM_APACHE_SSL: usize = 1033;
pub const IDM_MARIADB_INI: usize = 1040;
pub const IDM_MARIADB_VERSIONS: usize = 1041;
pub const IDM_PMA_VERSIONS: usize = 1042;
pub const IDM_PMA_INSTALL_THEME: usize = 1043;
pub const IDM_LOC_TAB: usize = 1050;
pub const IDM_LOC_WWW: usize = 1051;
pub const IDM_LOC_ROOT: usize = 1052;
pub const IDM_LOC_HOSTS: usize = 1053;
pub const IDM_LOC_HOSTS_NPP: usize = 1054;
pub const IDM_MAILPIT_TOGGLE: usize = 1055;
pub const IDM_MAILPIT_WEB: usize = 1056;
pub const IDM_MAILPIT_VERSIONS: usize = 1057;
pub const IDM_POSTGRES_TOGGLE: usize = 1058;
pub const IDM_POSTGRES_WEB: usize = 1063;
pub const IDM_POSTGRES_VERSIONS: usize = 1059;
pub const IDM_REDIS_TOGGLE: usize = 1061;
pub const IDM_REDIS_VERSIONS: usize = 1062;
pub const IDM_INSIGHTS: usize = 1060;
pub const IDM_ABOUT: usize = 1070;
pub const IDM_PROJ_BASE: usize = 2000;

// Secondary Windows IDs
pub const ID_CREATE_PROJ_EDIT: usize = 3001;
pub const ID_CREATE_PROJ_OK: usize = 3002;
pub const ID_CREATE_PROJ_CANCEL: usize = 3003;

pub const ID_EXT_FILTER: usize = 3101;
pub const ID_EXT_RELOAD: usize = 3102;
pub const ID_EXT_LIST: usize = 3103;
pub const ID_EXT_TOGGLE: usize = 3104;

pub const ID_INS_ALL: usize = 3201;
pub const ID_INS_HTTP: usize = 3202;
pub const ID_INS_LOG: usize = 3203;
pub const ID_INS_QUERY: usize = 3204;
pub const ID_INS_DUMP: usize = 3205;
pub const ID_INS_CLEAR: usize = 3206;
pub const ID_INS_TOGGLE: usize = 3207;
pub const ID_INS_LIST: usize = 3208;
pub const ID_INS_DETAILS: usize = 3209;

pub const ID_REPO_REFRESH: usize = 3301;
pub const ID_REPO_LIST: usize = 3302;
pub const ID_REPO_ACTION: usize = 3303;
pub const ID_REPO_PROGRESS: usize = 3304;
pub const ID_REPO_PHP_UP: usize = 3305;
pub const ID_REPO_PHP_MEM: usize = 3306;
pub const ID_REPO_PHP_SAVE: usize = 3307;
pub const ID_REPO_PHP_IMAGICK: usize = 3308;
pub const ID_REPO_STATUS: usize = 3309;

pub const ID_SETUP_COMBO_BASE: usize = 3400;
pub const ID_SETUP_INSTALL: usize = 3450;
pub const ID_SETUP_PROGRESS: usize = 3451;
pub const ID_SETUP_STATUS: usize = 3452;

pub const ID_PROJ_CFG_SUBPATH: usize = 3501;
pub const ID_PROJ_CFG_PRESET_ROOT: usize = 3502;
pub const ID_PROJ_CFG_PRESET_PUBLIC: usize = 3503;
pub const ID_PROJ_CFG_PRESET_WEB: usize = 3504;
pub const ID_PROJ_CFG_SAVE: usize = 3505;
pub const ID_PROJ_CFG_CANCEL: usize = 3506;
pub const ID_PROJ_CFG_OPEN_DIR: usize = 3507;
pub const ID_PROJ_CFG_TERMINAL: usize = 3508;
pub const ID_PROJ_CFG_VSCODE: usize = 3509;
pub const ID_ABOUT_CLOSE: usize = 3510;
pub const ID_PROJ_CFG_HTTPS: usize = 3511;
pub const ID_PROJ_CFG_BACKUP_SQL: usize = 3512;
pub const ID_PROJ_CFG_RESTORE_SQL: usize = 3513;
pub const ID_PROJ_CFG_DELETE: usize = 3514;

pub const ID_PORTS_APACHE: usize = 3601;
pub const ID_PORTS_MARIADB: usize = 3602;
pub const ID_PORTS_SAVE: usize = 3603;
pub const ID_PORTS_RESET: usize = 3604;
pub const ID_PORTS_CANCEL: usize = 3605;

pub const ID_PREF_TAB_GENERAL: usize = 3701;
pub const ID_PREF_TAB_SERVICES: usize = 3702;
pub const ID_PREF_TAB_MAIL: usize = 3703;
pub const ID_PREF_CHK_MINIMIZE_TRAY: usize = 3710;
pub const ID_PREF_CHK_START_MIN: usize = 3711;
pub const ID_PREF_CHK_AUTO_START: usize = 3712;
pub const ID_PREF_APACHE_PORT: usize = 3720;
pub const ID_PREF_MARIADB_PORT: usize = 3721;
pub const ID_PREF_MAILPIT_SMTP: usize = 3722;
pub const ID_PREF_MAILPIT_UI: usize = 3723;
pub const ID_PREF_POSTGRES_PORT: usize = 3726;
pub const ID_PREF_REDIS_PORT: usize = 3727;
pub const ID_PREF_PORTS_SAVE: usize = 3724;
pub const ID_PREF_PORTS_RESET: usize = 3725;

#[derive(Clone, Default)]
pub struct DownloadState {
    pub active: bool,
    pub status: String,
    pub detail: String,
    pub progress: u8,
    pub done: bool,
    pub success: bool,
}

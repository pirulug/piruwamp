use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

const CONFIG_REL_PATH: &str = "etc/config.conf";

#[derive(Clone, Debug)]
pub struct ConfigData {
    pub values: BTreeMap<String, String>,
    pub php_extensions: Vec<String>,
}

impl Default for ConfigData {
    fn default() -> Self {
        Self {
            values: BTreeMap::new(),
            php_extensions: Vec::new(),
        }
    }
}

pub struct Config {
    pub wamp_root: PathBuf,
    pub data: RwLock<ConfigData>,
}

impl Config {
    fn detect_root_path() -> PathBuf {
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                // Si se ejecuta desde target/debug o target/release dentro del proyecto Cargo, usar la carpeta del proyecto (_rust)
                if let Some(target_dir) = exe_dir.parent() {
                    if target_dir.file_name().and_then(|n| n.to_str()) == Some("target") {
                        if let Some(project_dir) = target_dir.parent() {
                            if project_dir.join("Cargo.toml").exists() {
                                return project_dir.to_path_buf();
                            }
                        }
                    }
                }
                return exe_dir.to_path_buf();
            }
        }

        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    fn new() -> Self {
        let wamp_root = Self::detect_root_path();
        let cfg = Self {
            wamp_root,
            data: RwLock::new(ConfigData::default()),
        };
        cfg.ensure_required_paths();
        cfg.load_config();
        cfg
    }

    pub fn wamp_root_str(&self) -> String {
        self.wamp_root.to_string_lossy().to_string()
    }

    pub fn wamp_root_unix(&self) -> String {
        self.wamp_root_str().replace('\\', "/")
    }

    pub fn ensure_required_paths(&self) {
        let dirs = [
            self.wamp_root.join("bin").join("apache"),
            self.wamp_root.join("bin").join("php"),
            self.wamp_root.join("bin").join("mariadb"),
            self.wamp_root.join("bin").join("phpmyadmin"),
            self.wamp_root.join("etc").join("apache2").join("alias"),
            self.wamp_root.join("etc").join("apache2").join("sites-enabled"),
            self.wamp_root.join("etc").join("mariadb"),
            self.wamp_root.join("etc").join("temp"),
            self.wamp_root.join("data"),
            self.wamp_root.join("tmp"),
            self.wamp_root.join("www"),
        ];
        for dir in &dirs {
            let _ = fs::create_dir_all(dir);
        }

        let default_files: Vec<(PathBuf, &str)> = vec![
            (
                self.wamp_root.join("etc").join("apache.conf"),
                "# Apache Versions Repository\n\
                 apache-2.4.70 = https://www.apachelounge.com/download/VS18/binaries/httpd-2.4.70-261106-Win64-VS18.zip\n\
                 apache-2.4.68 = https://www.apachelounge.com/download/VS18/binaries/httpd-2.4.68-260617-Win64-VS18.zip\n",
            ),
            (
                self.wamp_root.join("etc").join("php.conf"),
                "# PHP Versions Repository\n\
                 php-8.5.9 = https://windows.php.net/downloads/releases/php-8.5.9-Win32-vs17-x64.zip\n\
                 php-8.4.11 = https://windows.php.net/downloads/releases/php-8.4.11-Win32-vs17-x64.zip\n\
                 php-8.3.16 = https://windows.php.net/downloads/releases/php-8.3.16-Win32-vs16-x64.zip\n",
            ),
            (
                self.wamp_root.join("etc").join("mariadb.conf"),
                "# MariaDB Versions Repository\n\
                 MariaDB-11.4.5 = https://archive.mariadb.org/mariadb-11.4.5/winx64-packages/mariadb-11.4.5-winx64.zip\n",
            ),
            (
                self.wamp_root.join("etc").join("phpmyadmin.conf"),
                "# phpMyAdmin Versions Repository\n\
                 phpMyAdmin-5.2.2 = https://files.phpmyadmin.net/phpMyAdmin/5.2.2/phpMyAdmin-5.2.2-all-languages.zip\n\
                 phpMyAdmin-latest = https://www.phpmyadmin.net/downloads/phpMyAdmin-latest-all-languages.zip\n",
            ),
        ];

        for (path, content) in default_files {
            if !path.exists() {
                let _ = fs::write(&path, content);
            }
        }
    }

    pub fn load_config(&self) {
        let config_path = self.wamp_root.join(CONFIG_REL_PATH);
        let mut parsed = ConfigData::default();
        parsed.values.insert("wamp_root".to_string(), self.wamp_root_str());

        if let Ok(content) = fs::read_to_string(&config_path) {
            for raw_line in content.lines() {
                let line = raw_line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    let key = k.trim().to_string();
                    let val = v.trim().to_string();
                    if key == "php_extensions" {
                        parsed.php_extensions = val
                            .split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty() && s != "iconv")
                            .collect();
                    } else {
                        parsed.values.insert(key, val);
                    }
                }
            }

            let root_changed = parsed.values.get("wamp_root").map(|s| s.as_str()) != Some(&self.wamp_root_str());
            if root_changed {
                parsed.values.insert("wamp_root".to_string(), self.wamp_root_str());
            }

            if let Ok(mut guard) = self.data.write() {
                *guard = parsed;
            }
            if root_changed {
                self.save_config();
            }
        } else {
            if let Ok(mut guard) = self.data.write() {
                *guard = parsed;
            }
            self.save_config();
        }
    }

    pub fn save_config(&self) {
        let config_path = self.wamp_root.join(CONFIG_REL_PATH);
        if let Some(parent) = config_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let mut out = String::from("# PiruWamp Configuration\n");
        if let Ok(guard) = self.data.read() {
            for (k, v) in &guard.values {
                out.push_str(&format!("{} = {}\n", k, v));
            }
            if !guard.php_extensions.is_empty() {
                out.push_str(&format!("php_extensions = {}\n", guard.php_extensions.join(",")));
            }
        }
        let _ = fs::write(config_path, out);
    }

    fn get_value(&self, key: &str) -> Option<String> {
        self.data
            .read()
            .ok()
            .and_then(|g| g.values.get(key).cloned())
            .filter(|v| !v.is_empty())
    }

    fn set_value(&self, key: &str, value: &str) {
        if let Ok(mut g) = self.data.write() {
            g.values.insert(key.to_string(), value.to_string());
        }
        self.save_config();
    }

    pub fn bin_apache_path(&self) -> PathBuf {
        let p = self.wamp_root.join("bin").join("apache");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn bin_php_path(&self) -> PathBuf {
        let p = self.wamp_root.join("bin").join("php");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn bin_mariadb_path(&self) -> PathBuf {
        let p = self.wamp_root.join("bin").join("mariadb");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn bin_phpmyadmin_path(&self) -> PathBuf {
        let p = self.wamp_root.join("bin").join("phpmyadmin");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn bin_mailpit_path(&self) -> PathBuf {
        let p = self.wamp_root.join("bin").join("mailpit");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn bin_postgresql_path(&self) -> PathBuf {
        let p = self.wamp_root.join("bin").join("postgresql");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn bin_redis_path(&self) -> PathBuf {
        let p = self.wamp_root.join("bin").join("redis");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn active_apache_version(&self) -> Option<String> {
        self.get_value("apache_version")
    }

    pub fn set_apache_version(&self, version: &str) {
        self.set_value("apache_version", version);
    }

    pub fn apache_path(&self) -> Option<PathBuf> {
        let bin = self.bin_apache_path();
        if let Some(ver) = self.active_apache_version() {
            let p = bin.join(&ver);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("bin").join("httpd.exe").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn apache_exe(&self) -> Option<PathBuf> {
        self.apache_path().map(|p| p.join("bin").join("httpd.exe"))
    }

    pub fn active_php_version(&self) -> Option<String> {
        self.get_value("php_version")
    }

    pub fn set_php_version(&self, version: &str) {
        self.set_value("php_version", version);
    }

    pub fn php_path(&self) -> Option<PathBuf> {
        let bin = self.bin_php_path();
        if let Some(ver) = self.active_php_version() {
            let p = bin.join(&ver);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("php.exe").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn php_ini(&self) -> Option<PathBuf> {
        self.php_path().map(|p| p.join("php.ini"))
    }

    pub fn php_extensions(&self) -> Vec<String> {
        self.data
            .read()
            .map(|g| g.php_extensions.clone())
            .unwrap_or_default()
    }

    pub fn set_php_extensions(&self, exts: Vec<String>) {
        if let Ok(mut g) = self.data.write() {
            g.php_extensions = exts;
        }
        self.save_config();
    }

    pub fn active_mariadb_version(&self) -> Option<String> {
        self.get_value("mariadb_version")
    }

    pub fn set_mariadb_version(&self, version: &str) {
        self.set_value("mariadb_version", version);
    }

    pub fn mariadb_path(&self) -> Option<PathBuf> {
        let bin = self.bin_mariadb_path();
        if let Some(ver) = self.active_mariadb_version() {
            let p = bin.join(&ver);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("bin").join("mysqld.exe").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn mariadb_exe(&self) -> Option<PathBuf> {
        self.mariadb_path().map(|p| p.join("bin").join("mysqld.exe"))
    }

    pub fn active_phpmyadmin_version(&self) -> Option<String> {
        self.get_value("phpmyadmin_version")
    }

    pub fn set_phpmyadmin_version(&self, version: &str) {
        self.set_value("phpmyadmin_version", version);
    }

    pub fn phpmyadmin_path(&self) -> Option<PathBuf> {
        let bin = self.bin_phpmyadmin_path();
        if let Some(ver) = self.active_phpmyadmin_version() {
            let p = bin.join(&ver);
            if p.exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("index.php").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn www_path(&self) -> PathBuf {
        if let Some(custom) = self.get_value("www_path") {
            let p = PathBuf::from(&custom);
            if p.exists() {
                return p;
            }
        }
        self.wamp_root.join("www")
    }

    pub fn set_www_path(&self, new_path: Option<&Path>) {
        let default_www = self.wamp_root.join("www");
        if let Ok(mut g) = self.data.write() {
            match new_path {
                Some(p) if p != default_www => {
                    g.values.insert("www_path".to_string(), p.to_string_lossy().to_string());
                }
                _ => {
                    g.values.remove("www_path");
                }
            }
        }
        self.save_config();
    }

    pub fn data_path(&self) -> PathBuf {
        self.wamp_root.join("data")
    }

    pub fn tmp_path(&self) -> PathBuf {
        self.wamp_root.join("tmp")
    }

    pub fn hosts_file(&self) -> PathBuf {
        PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
    }

    pub fn minimize_to_tray(&self) -> bool {
        self.get_value("minimize_to_tray")
            .map(|v| matches!(v.trim().to_lowercase().as_str(), "true" | "1" | "yes" | "si"))
            .unwrap_or(true)
    }

    pub fn set_minimize_to_tray(&self, enabled: bool) {
        self.set_value("minimize_to_tray", if enabled { "true" } else { "false" });
    }

    pub fn start_minimized(&self) -> bool {
        self.get_value("start_minimized")
            .map(|v| matches!(v.trim().to_lowercase().as_str(), "true" | "1" | "yes" | "si"))
            .unwrap_or(false)
    }

    pub fn set_start_minimized(&self, enabled: bool) {
        self.set_value("start_minimized", if enabled { "true" } else { "false" });
    }

    pub fn auto_start_services(&self) -> bool {
        self.get_value("auto_start_services")
            .map(|v| matches!(v.trim().to_lowercase().as_str(), "true" | "1" | "yes" | "si"))
            .unwrap_or(false)
    }

    pub fn set_auto_start_services(&self, enabled: bool) {
        self.set_value("auto_start_services", if enabled { "true" } else { "false" });
    }

    pub fn text_editor(&self) -> String {
        self.get_value("text_editor")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "notepad".to_string())
    }

    pub fn set_text_editor(&self, editor: &str) {
        self.set_value("text_editor", editor.trim());
    }

    pub fn get_project_docroot(&self, project_name: &str) -> String {
        let key = format!("project_docroot_{}", project_name.trim());
        self.get_value(&key)
            .map(|v| {
                v.trim()
                    .trim_matches(|c| c == '/' || c == '\\')
                    .to_string()
            })
            .unwrap_or_default()
    }

    pub fn set_project_docroot(&self, project_name: &str, subpath: &str) {
        let key = format!("project_docroot_{}", project_name.trim());
        let clean = subpath
            .trim()
            .trim_matches(|c| c == '/' || c == '\\')
            .replace('\\', "/");
        self.set_value(&key, &clean);
    }

    pub fn apache_port(&self) -> u16 {
        self.get_value("apache_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
            .unwrap_or(80)
    }

    pub fn set_apache_port(&self, port: u16) {
        if port > 0 {
            self.set_value("apache_port", &port.to_string());
        }
    }

    pub fn mariadb_port(&self) -> u16 {
        self.get_value("mariadb_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
            .unwrap_or(3306)
    }

    pub fn set_mariadb_port(&self, port: u16) {
        if port > 0 {
            self.set_value("mariadb_port", &port.to_string());
        }
    }

    pub fn active_mailpit_version(&self) -> Option<String> {
        self.get_value("mailpit_version")
    }

    pub fn set_mailpit_version(&self, version: &str) {
        self.set_value("mailpit_version", version);
    }

    pub fn mailpit_path(&self) -> Option<PathBuf> {
        let bin = self.bin_mailpit_path();
        if let Some(ver) = self.active_mailpit_version() {
            let p = bin.join(&ver);
            if p.join("mailpit.exe").exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("mailpit.exe").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn mailpit_exe(&self) -> Option<PathBuf> {
        self.mailpit_path().map(|p| p.join("mailpit.exe"))
    }

    pub fn mailpit_smtp_port(&self) -> u16 {
        self.get_value("mailpit_smtp_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
            .unwrap_or(1025)
    }

    pub fn set_mailpit_smtp_port(&self, port: u16) {
        if port > 0 {
            self.set_value("mailpit_smtp_port", &port.to_string());
        }
    }

    pub fn mailpit_ui_port(&self) -> u16 {
        self.get_value("mailpit_ui_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
            .unwrap_or(8025)
    }

    pub fn set_mailpit_ui_port(&self, port: u16) {
        if port > 0 {
            self.set_value("mailpit_ui_port", &port.to_string());
        }
    }

    pub fn active_postgresql_version(&self) -> Option<String> {
        self.get_value("postgresql_version")
    }

    pub fn set_postgresql_version(&self, version: &str) {
        self.set_value("postgresql_version", version);
    }

    pub fn postgresql_path(&self) -> Option<PathBuf> {
        let bin = self.bin_postgresql_path();
        if let Some(ver) = self.active_postgresql_version() {
            let p = bin.join(&ver);
            if p.join("bin").join("postgres.exe").exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("bin").join("postgres.exe").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn postgresql_data_path(&self) -> PathBuf {
        let p = self.data_path().join("postgresql");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn postgresql_port(&self) -> u16 {
        self.get_value("postgresql_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
            .unwrap_or(5432)
    }

    pub fn set_postgresql_port(&self, port: u16) {
        if port > 0 {
            self.set_value("postgresql_port", &port.to_string());
        }
    }

    pub fn active_redis_version(&self) -> Option<String> {
        self.get_value("redis_version")
    }

    pub fn set_redis_version(&self, version: &str) {
        self.set_value("redis_version", version);
    }

    pub fn redis_path(&self) -> Option<PathBuf> {
        let bin = self.bin_redis_path();
        if let Some(ver) = self.active_redis_version() {
            let p = bin.join(&ver);
            if p.join("redis-server.exe").exists() {
                return Some(p);
            }
        }
        if let Ok(entries) = fs::read_dir(&bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("redis-server.exe").exists() {
                    return Some(p);
                }
            }
        }
        None
    }

    pub fn redis_exe(&self) -> Option<PathBuf> {
        self.redis_path().map(|p| p.join("redis-server.exe"))
    }

    pub fn redis_data_path(&self) -> PathBuf {
        let p = self.data_path().join("redis");
        let _ = fs::create_dir_all(&p);
        p
    }

    pub fn redis_port(&self) -> u16 {
        self.get_value("redis_port")
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|&p| p > 0)
            .unwrap_or(6379)
    }

    pub fn set_redis_port(&self, port: u16) {
        if port > 0 {
            self.set_value("redis_port", &port.to_string());
        }
    }
}

static CONFIG: OnceLock<Config> = OnceLock::new();

pub fn config() -> &'static Config {
    CONFIG.get_or_init(Config::new)
}

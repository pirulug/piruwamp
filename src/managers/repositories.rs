use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use crate::core::config::config;
use crate::core::logger::logger;
use crate::managers::php_manager::copy_dir_all;

static VERSIONS_CACHE: OnceLock<Mutex<BTreeMap<ComponentKind, (Instant, BTreeMap<String, String>)>>> =
    OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ComponentKind {
    Apache,
    Php,
    MariaDb,
    PhpMyAdmin,
    Mailpit,
}

impl ComponentKind {
    pub fn conf_file_name(&self) -> &'static str {
        match self {
            ComponentKind::Apache => "apache.conf",
            ComponentKind::Php => "php.conf",
            ComponentKind::MariaDb => "mariadb.conf",
            ComponentKind::PhpMyAdmin => "phpmyadmin.conf",
            ComponentKind::Mailpit => "mailpit.conf",
        }
    }

    pub fn bin_dir(&self) -> PathBuf {
        match self {
            ComponentKind::Apache => config().bin_apache_path(),
            ComponentKind::Php => config().bin_php_path(),
            ComponentKind::MariaDb => config().bin_mariadb_path(),
            ComponentKind::PhpMyAdmin => config().bin_phpmyadmin_path(),
            ComponentKind::Mailpit => config().bin_mailpit_path(),
        }
    }

    pub fn is_valid_install_dir(&self, dir: &Path) -> bool {
        if !dir.is_dir() {
            return false;
        }
        match self {
            ComponentKind::Apache => dir.join("bin").join("httpd.exe").exists(),
            ComponentKind::Php => dir.join("php.exe").exists(),
            ComponentKind::MariaDb => dir.join("bin").join("mysqld.exe").exists(),
            ComponentKind::PhpMyAdmin => dir.join("index.php").exists(),
            ComponentKind::Mailpit => dir.join("mailpit.exe").exists(),
        }
    }
}

pub struct Repository;

impl Repository {
    pub fn load_available_versions(kind: ComponentKind) -> BTreeMap<String, String> {
        let cache = VERSIONS_CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
        if let Ok(guard) = cache.lock() {
            if let Some((_ts, cached)) = guard.get(&kind) {
                if !cached.is_empty() {
                    return cached.clone();
                }
            }
        }

        let local = Self::load_versions_from_conf(kind);
        if !local.is_empty() {
            if let Ok(mut guard) = cache.lock() {
                guard.insert(kind, (Instant::now(), local.clone()));
            }
            return local;
        }

        Self::refresh_available_versions(kind).unwrap_or_default()
    }

    pub fn refresh_available_versions(kind: ComponentKind) -> Result<BTreeMap<String, String>, String> {
        let fetched = match kind {
            ComponentKind::Php => Self::fetch_php_versions_from_api(),
            ComponentKind::Apache => Self::fetch_apache_versions_from_api(),
            ComponentKind::MariaDb => Self::fetch_mariadb_versions_from_api(),
            ComponentKind::PhpMyAdmin => Self::fetch_phpmyadmin_versions_from_api(),
            ComponentKind::Mailpit => Self::fetch_mailpit_versions_from_api(),
        };

        if let Some(api_versions) = fetched {
            if !api_versions.is_empty() {
                Self::save_versions_to_conf(kind, &api_versions);
                let cache = VERSIONS_CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
                if let Ok(mut guard) = cache.lock() {
                    guard.insert(kind, (Instant::now(), api_versions.clone()));
                }
                return Ok(api_versions);
            }
        }

        Err("No se pudieron obtener nuevas versiones desde la API. Se mantiene la lista local.".to_string())
    }

    fn save_versions_to_conf(kind: ComponentKind, versions: &BTreeMap<String, String>) {
        let conf_path = config().wamp_root.join("etc").join(kind.conf_file_name());
        if let Some(parent) = conf_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut out = String::new();
        for (name, url) in versions {
            out.push_str(&format!("{} = {}\n", name, url));
        }
        if let Err(e) = fs::write(&conf_path, out) {
            logger().log(&format!("Error guardando {}: {}", kind.conf_file_name(), e), "Repo");
        }
    }

    fn load_versions_from_conf(kind: ComponentKind) -> BTreeMap<String, String> {
        let mut versions = BTreeMap::new();
        let conf_path = config().wamp_root.join("etc").join(kind.conf_file_name());
        if let Ok(content) = fs::read_to_string(conf_path) {
            for raw in content.lines() {
                let line = raw.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((name, url)) = line.split_once('=') {
                    versions.insert(name.trim().to_string(), url.trim().to_string());
                }
            }
        }
        versions
    }

    fn fetch_json(url: &str) -> Option<Value> {
        let resp = ureq::get(url)
            .timeout(Duration::from_secs(6))
            .set("User-Agent", "PiruWamp/1.0")
            .set("Accept", "application/json")
            .call()
            .ok()?;
        let body = resp.into_string().ok()?;
        serde_json::from_str::<Value>(&body).ok()
    }

    /// Consulta la API oficial de php.net (?json) y resuelve los binarios Thread-Safe x64 para Windows.
    fn fetch_php_versions_from_api() -> Option<BTreeMap<String, String>> {
        let mut supported_branches: Vec<String> = Vec::new();
        if let Some(official) = Self::fetch_json("https://www.php.net/releases/index.php?json") {
            if let Some(arr) = official
                .get("8")
                .and_then(|v| v.get("supported_versions"))
                .and_then(|v| v.as_array())
            {
                for item in arr {
                    if let Some(s) = item.as_str() {
                        supported_branches.push(s.to_string());
                    }
                }
            }
            // Incluir tambien las ultimas ramas de PHP 7 y 8 si estan presentes
            for major in ["7", "8"] {
                if let Some(ver) = official
                    .get(major)
                    .and_then(|v| v.get("version"))
                    .and_then(|v| v.as_str())
                {
                    let mut parts = ver.split('.');
                    if let (Some(maj), Some(min)) = (parts.next(), parts.next()) {
                        let branch = format!("{}.{}", maj, min);
                        if !supported_branches.contains(&branch) {
                            supported_branches.push(branch);
                        }
                    }
                }
            }
        }

        let win_releases =
            Self::fetch_json("https://downloads.php.net/~windows/releases/releases.json")?;
        let mut versions = Self::parse_windows_php_releases(&win_releases);

        // Verificar con la API oficial de php.net si alguna rama soportada no vino en releases.json
        for branch in supported_branches {
            let prefix = format!("php-{}.", branch);
            if !versions.keys().any(|k| k.starts_with(&prefix)) {
                let branch_url = format!("https://www.php.net/releases/index.php?json&version={}", branch);
                if let Some(info) = Self::fetch_json(&branch_url) {
                    if let Some(ver) = info.get("version").and_then(|v| v.as_str()) {
                        let compiler = if branch.starts_with("8.4") || branch.starts_with("8.5") {
                            "vs17"
                        } else if branch.starts_with("8.") {
                            "vs16"
                        } else {
                            "vc15"
                        };
                        let name = format!("php-{}", ver);
                        let url = format!(
                            "https://downloads.php.net/~windows/releases/php-{}-Win32-{}-x64.zip",
                            ver, compiler
                        );
                        versions.insert(name, url);
                    }
                }
            }
        }

        if !versions.is_empty() {
            logger().log(
                &format!(
                    "Versiones PHP obtenidas desde API oficial ({} disponibles)",
                    versions.len()
                ),
                "Repo",
            );
        }

        Some(versions)
    }

    fn parse_windows_php_releases(win_releases: &Value) -> BTreeMap<String, String> {
        let mut versions = BTreeMap::new();
        let Some(obj) = win_releases.as_object() else {
            return versions;
        };
        for (_branch, entry) in obj {
            let Some(ver_raw) = entry.get("version").and_then(|v| v.as_str()) else {
                continue;
            };
            let zip_path = entry.as_object().and_then(|m| {
                m.iter()
                    .find(|(k, _)| k.starts_with("ts-") && k.ends_with("-x64"))
                    .and_then(|(_, v)| v.get("zip"))
                    .and_then(|z| z.get("path"))
                    .and_then(|p| p.as_str())
            });

            let Some(zip_file) = zip_path else {
                continue;
            };

            let clean_ver = ver_raw.split('-').next().unwrap_or(ver_raw);
            let name = format!("php-{}", clean_ver);
            let url = format!("https://downloads.php.net/~windows/releases/{}", zip_file);
            versions.insert(name, url);
        }
        versions
    }

    fn fetch_apache_versions_from_api() -> Option<BTreeMap<String, String>> {
        let resp = ureq::get("https://www.apachelounge.com/download/")
            .timeout(Duration::from_secs(6))
            .set(
                "User-Agent",
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            )
            .call()
            .ok()?;
        let html = resp.into_string().ok()?;
        let versions = Self::parse_apache_lounge_html(&html);
        if !versions.is_empty() {
            logger().log(
                &format!(
                    "Versiones Apache obtenidas desde Apache Lounge ({} disponibles)",
                    versions.len()
                ),
                "Repo",
            );
        }
        Some(versions)
    }

    fn parse_apache_lounge_html(html: &str) -> BTreeMap<String, String> {
        let mut versions = BTreeMap::new();
        let re = Regex::new(r#"(/download/VS\d+/binaries/httpd-(\d+\.\d+\.\d+)-\d+-Win64-VS\d+\.zip)"#)
            .unwrap();
        for cap in re.captures_iter(html) {
            let path = &cap[1];
            let ver = &cap[2];
            let name = format!("apache-{}", ver);
            let url = format!("https://www.apachelounge.com{}", path);
            versions.insert(name, url);
        }
        versions
    }

    fn parse_semver_tuple(ver: &str) -> (u32, u32, u32) {
        let mut parts = ver.split('.');
        let maj = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let min = parts
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let pat = parts
            .next()
            .and_then(|s| s.split('-').next())
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        (maj, min, pat)
    }

    fn fetch_mariadb_versions_from_api() -> Option<BTreeMap<String, String>> {
        let root = Self::fetch_json("https://downloads.mariadb.org/rest-api/mariadb/")?;
        let majors = root.get("major_releases")?.as_array()?;

        // Agrupar por version mayor (10, 11, 12, ...) conservando solo la ultima version estable
        let mut by_major: BTreeMap<u32, (String, String)> = BTreeMap::new();
        for entry in majors {
            let status = entry
                .get("release_status")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if status != "Stable" {
                continue;
            }
            let Some(rel_id) = entry.get("release_id").and_then(|v| v.as_str()) else {
                continue;
            };
            let branch_url = format!("https://downloads.mariadb.org/rest-api/mariadb/{}/", rel_id);
            if let Some(branch_json) = Self::fetch_json(&branch_url) {
                if let Some((ver, url)) = Self::parse_mariadb_branch_json(&branch_json) {
                    let tuple = Self::parse_semver_tuple(&ver);
                    let replace = by_major
                        .get(&tuple.0)
                        .map(|(cur_ver, _)| tuple > Self::parse_semver_tuple(cur_ver))
                        .unwrap_or(true);
                    if replace {
                        by_major.insert(tuple.0, (ver, url));
                    }
                }
            }
        }

        let mut versions = BTreeMap::new();
        for (_maj, (ver, url)) in by_major {
            versions.insert(format!("MariaDB-{}", ver), url);
        }

        if !versions.is_empty() {
            logger().log(
                &format!(
                    "Versiones MariaDB obtenidas desde REST API oficial ({} disponibles)",
                    versions.len()
                ),
                "Repo",
            );
        }
        Some(versions)
    }

    fn parse_mariadb_branch_json(branch_json: &Value) -> Option<(String, String)> {
        let releases = branch_json.get("releases")?.as_object()?;
        let mut best: Option<(String, String)> = None;
        for (ver, rel_obj) in releases {
            let Some(files) = rel_obj.get("files").and_then(|v| v.as_array()) else {
                continue;
            };
            let win_url = files.iter().find_map(|f| {
                let fname = f.get("file_name").and_then(|v| v.as_str()).unwrap_or("");
                if fname.ends_with("winx64.zip") {
                    f.get("file_download_url")
                        .and_then(|v| v.as_str())
                        .map(|u| u.replacen("http://", "https://", 1))
                } else {
                    None
                }
            });
            if let Some(url) = win_url {
                let is_newer = best
                    .as_ref()
                    .map(|(b_ver, _)| Self::parse_semver_tuple(ver) > Self::parse_semver_tuple(b_ver))
                    .unwrap_or(true);
                if is_newer {
                    best = Some((ver.clone(), url));
                }
            }
        }
        best
    }

    fn fetch_phpmyadmin_versions_from_api() -> Option<BTreeMap<String, String>> {
        let json = Self::fetch_json("https://www.phpmyadmin.net/home_page/version.json")?;
        let versions = Self::parse_phpmyadmin_version_json(&json);
        if !versions.is_empty() {
            logger().log(
                &format!(
                    "Versiones phpMyAdmin obtenidas desde API oficial ({} disponibles)",
                    versions.len()
                ),
                "Repo",
            );
        }
        Some(versions)
    }

    fn parse_phpmyadmin_version_json(json: &Value) -> BTreeMap<String, String> {
        let mut versions = BTreeMap::new();
        if let Some(arr) = json.get("releases").and_then(|v| v.as_array()) {
            for rel in arr {
                if let Some(ver) = rel.get("version").and_then(|v| v.as_str()) {
                    let name = format!("phpMyAdmin-{}", ver);
                    let url = format!(
                        "https://files.phpmyadmin.net/phpMyAdmin/{}/phpMyAdmin-{}-all-languages.zip",
                        ver, ver
                    );
                    versions.insert(name, url);
                }
            }
        } else if let Some(ver) = json.get("version").and_then(|v| v.as_str()) {
            let name = format!("phpMyAdmin-{}", ver);
            let url = format!(
                "https://files.phpmyadmin.net/phpMyAdmin/{}/phpMyAdmin-{}-all-languages.zip",
                ver, ver
            );
            versions.insert(name, url);
        }
        versions.insert(
            "phpMyAdmin-latest".to_string(),
            "https://www.phpmyadmin.net/downloads/phpMyAdmin-latest-all-languages.zip".to_string(),
        );
        versions.insert(
            "phpMyAdmin-snapshot".to_string(),
            "https://files.phpmyadmin.net/snapshots/phpMyAdmin-6.0+snapshot-all-languages.zip"
                .to_string(),
        );
        versions
    }

    fn fetch_mailpit_versions_from_api() -> Option<BTreeMap<String, String>> {
        let json = Self::fetch_json("https://api.github.com/repos/axllent/mailpit/releases?per_page=10")?;
        let versions = Self::parse_mailpit_releases_json(&json);
        if !versions.is_empty() {
            logger().log(
                &format!("Versiones Mailpit obtenidas desde GitHub ({} disponibles)", versions.len()),
                "Repo",
            );
            return Some(versions);
        }
        None
    }

    pub fn parse_mailpit_releases_json(json: &Value) -> BTreeMap<String, String> {
        let mut versions = BTreeMap::new();
        if let Some(arr) = json.as_array() {
            for rel in arr {
                let tag = match rel.get("tag_name").and_then(|v| v.as_str()) {
                    Some(t) => t.trim(),
                    None => continue,
                };
                if let Some(assets) = rel.get("assets").and_then(|v| v.as_array()) {
                    for asset in assets {
                        let name = asset.get("name").and_then(|v| v.as_str()).unwrap_or("");
                        let url = asset
                            .get("browser_download_url")
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        if name.eq_ignore_ascii_case("mailpit-windows-amd64.zip") && !url.is_empty() {
                            versions.insert(format!("mailpit-{}", tag), url.to_string());
                            break;
                        }
                    }
                }
            }
        }
        versions
    }

    pub fn get_installed_versions(kind: ComponentKind) -> Vec<String> {
        let mut installed = Vec::new();
        let bin = kind.bin_dir();
        if let Ok(entries) = fs::read_dir(bin) {
            for entry in entries.flatten() {
                let p = entry.path();
                if kind.is_valid_install_dir(&p) {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        installed.push(name.to_string());
                    }
                }
            }
        }
        installed.sort();
        installed
    }

    pub fn download_and_install<F: Fn(u8)>(
        kind: ComponentKind,
        version_name: &str,
        url: &str,
        progress_cb: F,
    ) -> bool {
        logger().log(&format!("Iniciando descarga de {}...", version_name), "Repo");
        let target_dir = kind.bin_dir().join(version_name);
        let tmp_dir = config().tmp_path().join(format!("repo_dl_{}", version_name));
        let _ = fs::remove_dir_all(&tmp_dir);
        if fs::create_dir_all(&tmp_dir).is_err() {
            return false;
        }

        let call_url = |target_url: &str| {
            let mut req = ureq::get(target_url)
                .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
                .set("Accept", "*/*");
            if kind == ComponentKind::Apache {
                req = req.set("Referer", "https://www.apachelounge.com/download/");
            }
            req.call()
        };

        let resp = match call_url(url) {
            Ok(r) => r,
            Err(first_err) => {
                let archive_url = if kind == ComponentKind::Php && !url.contains("/archives/") {
                    url.replace("/releases/", "/releases/archives/")
                } else {
                    String::new()
                };
                if !archive_url.is_empty() {
                    match call_url(&archive_url) {
                        Ok(r) => r,
                        Err(e) => {
                            logger().log(&format!("Error descargando {}: {}", version_name, e), "Repo");
                            let _ = fs::remove_dir_all(&tmp_dir);
                            return false;
                        }
                    }
                } else {
                    logger().log(&format!("Error descargando {}: {}", version_name, first_err), "Repo");
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return false;
                }
            }
        };

        let content_type = resp.header("Content-Type").unwrap_or("").to_lowercase();
        if content_type.contains("text/html") {
            logger().log(
                &format!("Error: El servidor devolvio HTML para {} ({})", version_name, url),
                "Repo",
            );
            let _ = fs::remove_dir_all(&tmp_dir);
            return false;
        }

        let total_size: usize = resp
            .header("Content-Length")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        let zip_path = tmp_dir.join(format!("{}.zip", version_name));
        let mut reader = resp.into_reader();
        let mut out_file = match fs::File::create(&zip_path) {
            Ok(f) => f,
            Err(e) => {
                logger().log(&format!("Error creando archivo temporal: {}", e), "Repo");
                let _ = fs::remove_dir_all(&tmp_dir);
                return false;
            }
        };

        let mut buf = [0u8; 8192];
        let mut downloaded = 0usize;
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if out_file.write_all(&buf[..n]).is_err() {
                        let _ = fs::remove_dir_all(&tmp_dir);
                        return false;
                    }
                    downloaded += n;
                    if total_size > 0 {
                        let pct = ((downloaded * 100) / total_size).min(100) as u8;
                        progress_cb(pct);
                    }
                }
                Err(e) => {
                    logger().log(&format!("Error leyendo stream de {}: {}", version_name, e), "Repo");
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return false;
                }
            }
        }
        drop(out_file);

        logger().log(&format!("Extrayendo {}...", version_name), "Repo");
        let extract_dir = tmp_dir.join("extracted");
        let _ = fs::create_dir_all(&extract_dir);

        let zf = match fs::File::open(&zip_path) {
            Ok(f) => f,
            Err(e) => {
                logger().log(&format!("Error abriendo zip {}: {}", version_name, e), "Repo");
                let _ = fs::remove_dir_all(&tmp_dir);
                return false;
            }
        };
        let mut archive = match zip::ZipArchive::new(zf) {
            Ok(a) => a,
            Err(e) => {
                logger().log(&format!("Archivo zip invalido {}: {}", version_name, e), "Repo");
                let _ = fs::remove_dir_all(&tmp_dir);
                return false;
            }
        };

        if let Err(e) = archive.extract(&extract_dir) {
            logger().log(&format!("Error extrayendo {}: {}", version_name, e), "Repo");
            let _ = fs::remove_dir_all(&tmp_dir);
            return false;
        }

        let source_dir = Self::resolve_extracted_root(kind, &extract_dir);
        if target_dir.exists() {
            let _ = fs::remove_dir_all(&target_dir);
        }
        if let Err(e) = copy_dir_all(&source_dir, &target_dir) {
            logger().log(&format!("Error moviendo archivos de {}: {}", version_name, e), "Repo");
            let _ = fs::remove_dir_all(&tmp_dir);
            return false;
        }

        if kind == ComponentKind::PhpMyAdmin {
            Self::configure_phpmyadmin_autologin(&target_dir);
            if let Err(e) = Self::install_phpmyadmin_theme(&target_dir) {
                logger().log(
                    &format!("Aviso instalando tema Pirulug en phpMyAdmin: {}", e),
                    "Repo",
                );
            }
        }

        if kind == ComponentKind::Php {
            Self::replace_older_php_in_same_branch(version_name);
        }

        let _ = fs::remove_dir_all(&tmp_dir);
        logger().log(
            &format!("{} instalado correctamente en {}", version_name, target_dir.display()),
            "Repo",
        );
        true
    }

    pub fn php_branch(version_name: &str) -> Option<String> {
        let re = Regex::new(r"(\d+)\.(\d+)").unwrap();
        re.captures(version_name)
            .map(|c| format!("{}.{}", &c[1], &c[2]))
    }

    fn replace_older_php_in_same_branch(new_version: &str) {
        let Some(new_branch) = Self::php_branch(new_version) else {
            return;
        };
        let bin_dir = ComponentKind::Php.bin_dir();
        let active_php = config().active_php_version();
        let mut active_was_replaced = false;

        if let Ok(entries) = fs::read_dir(&bin_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().to_string();
                if name == new_version {
                    continue;
                }
                if Self::php_branch(&name).as_deref() == Some(new_branch.as_str()) {
                    if active_php.as_deref() == Some(name.as_str()) {
                        active_was_replaced = true;
                    }
                    if fs::remove_dir_all(&path).is_ok() {
                        logger().log(
                            &format!(
                                "Version anterior {} reemplazada por {} (rama {})",
                                name, new_version, new_branch
                            ),
                            "Repo",
                        );
                    } else {
                        logger().log(
                            &format!(
                                "Aviso: no se pudo eliminar carpeta anterior {} (puede estar en uso por Apache)",
                                name
                            ),
                            "Repo",
                        );
                    }
                }
            }
        }

        if active_was_replaced {
            config().set_php_version(new_version);
            crate::managers::php_manager::PHPManager::update_php_ini();
        }
    }

    fn resolve_extracted_root(kind: ComponentKind, extract_dir: &Path) -> PathBuf {
        match kind {
            ComponentKind::Apache => {
                let apache24 = extract_dir.join("Apache24");
                if apache24.is_dir() {
                    return apache24;
                }
            }
            ComponentKind::MariaDb | ComponentKind::PhpMyAdmin => {
                if let Ok(entries) = fs::read_dir(extract_dir) {
                    let items: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
                    if items.len() == 1 && items[0].is_dir() {
                        return items[0].clone();
                    }
                    if kind == ComponentKind::PhpMyAdmin {
                        for p in items {
                            if p.is_dir() && p.join("index.php").exists() {
                                return p;
                            }
                        }
                    }
                }
            }
            ComponentKind::Php | ComponentKind::Mailpit => {}
        }
        extract_dir.to_path_buf()
    }

    pub fn configure_phpmyadmin_autologin(target_dir: &Path) {
        let mut pma_path = target_dir.to_path_buf();
        if !pma_path.join("index.php").exists() {
            if let Ok(entries) = fs::read_dir(target_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p.join("index.php").exists() {
                        pma_path = p;
                        break;
                    }
                }
            }
        }

        let config_file = pma_path.join("config.inc.php");
        let sample_file = pma_path.join("config.sample.inc.php");
        if !config_file.exists() && sample_file.exists() {
            let _ = fs::copy(&sample_file, &config_file);
        }

        if config_file.exists() {
            if let Ok(content) = fs::read_to_string(&config_file) {
                let updated = Self::patch_phpmyadmin_config_content(&content);
                if let Err(e) = fs::write(&config_file, updated) {
                    logger().log(&format!("Error configurando auto-login en phpMyAdmin: {}", e), "Repo");
                }
            }
        }
    }

    fn patch_phpmyadmin_config_content(raw: &str) -> String {
        let mut content = Regex::new(r"\['host'\]\s*=\s*'localhost'")
            .unwrap()
            .replace_all(raw, "['host'] = '127.0.0.1'")
            .to_string();
        content = Regex::new(r"\['auth_type'\]\s*=\s*'cookie'")
            .unwrap()
            .replace_all(&content, "['auth_type'] = 'config'")
            .to_string();
        if !content.contains("['user']") {
            content = Regex::new(r"(\['auth_type'\]\s*=\s*'config';)")
                .unwrap()
                .replace_all(
                    &content,
                    "$1\n$$cfg['Servers'][$$i]['user'] = 'root';\n$$cfg['Servers'][$$i]['password'] = '';",
                )
                .to_string();
        }
        Regex::new(r"\['AllowNoPassword'\]\s*=\s*false")
            .unwrap()
            .replace_all(&content, "['AllowNoPassword'] = true")
            .to_string()
    }

    pub fn install_phpmyadmin_theme(target_dir: &Path) -> Result<(), String> {
        const THEME_ZIP_URL: &str =
            "https://github.com/pirulug/pma-pirulug-theme/archive/refs/heads/master.zip";

        let mut pma_path = target_dir.to_path_buf();
        if !pma_path.join("index.php").exists() {
            if let Ok(entries) = fs::read_dir(target_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p.join("index.php").exists() {
                        pma_path = p;
                        break;
                    }
                }
            }
        }

        if !pma_path.join("index.php").exists() {
            return Err("No se encontro una instalacion valida de phpMyAdmin".to_string());
        }

        let themes_dir = if pma_path.join("public").join("themes").exists() {
            pma_path.join("public").join("themes")
        } else {
            pma_path.join("themes")
        };
        fs::create_dir_all(&themes_dir)
            .map_err(|e| format!("Error creando carpeta themes: {}", e))?;

        let tmp_dir = config()
            .wamp_root
            .join("etc")
            .join("temp")
            .join("pma_theme_dl");
        if tmp_dir.exists() {
            let _ = fs::remove_dir_all(&tmp_dir);
        }
        fs::create_dir_all(&tmp_dir)
            .map_err(|e| format!("Error creando carpeta temporal: {}", e))?;

        let zip_path = tmp_dir.join("pma-pirulug-theme.zip");
        let extract_dir = tmp_dir.join("extracted");

        logger().log("Descargando tema Pirulug para phpMyAdmin...", "Repo");
        let resp = ureq::get(THEME_ZIP_URL)
            .timeout(Duration::from_secs(30))
            .set("User-Agent", "PiruWamp/1.0")
            .call()
            .map_err(|e| format!("Error descargando tema: {}", e))?;

        let mut reader = resp.into_reader();
        let mut out =
            fs::File::create(&zip_path).map_err(|e| format!("Error creando ZIP: {}", e))?;
        let mut buf = [0u8; 65536];
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Error leyendo descarga: {}", e))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])
                .map_err(|e| format!("Error escribiendo ZIP: {}", e))?;
        }
        drop(out);

        let file = fs::File::open(&zip_path).map_err(|e| format!("Error abriendo ZIP: {}", e))?;
        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| format!("ZIP de tema invalido: {}", e))?;
        archive
            .extract(&extract_dir)
            .map_err(|e| format!("Error extrayendo tema: {}", e))?;

        let mut source_dir = extract_dir.clone();
        if let Ok(entries) = fs::read_dir(&extract_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() && p.join("theme.json").exists() {
                    source_dir = p;
                    break;
                }
            }
        }
        if !source_dir.join("theme.json").exists() {
            let _ = fs::remove_dir_all(&tmp_dir);
            return Err("No se encontro theme.json en el repositorio descargado".to_string());
        }

        let dest_dir = themes_dir.join("pirulug");
        if dest_dir.exists() {
            let _ = fs::remove_dir_all(&dest_dir);
        }
        copy_dir_all(&source_dir, &dest_dir)
            .map_err(|e| format!("Error instalando tema en {}: {}", dest_dir.display(), e))?;

        let _ = fs::remove_dir_all(&tmp_dir);

        let config_file = pma_path.join("config.inc.php");
        let sample_file = pma_path.join("config.sample.inc.php");
        if !config_file.exists() && sample_file.exists() {
            let _ = fs::copy(&sample_file, &config_file);
        }
        if config_file.exists() {
            if let Ok(content) = fs::read_to_string(&config_file) {
                let updated = Self::set_phpmyadmin_theme_default(&content, "pirulug");
                let _ = fs::write(&config_file, updated);
            }
        }

        logger().log(
            &format!("Tema Pirulug instalado y activado en {}", dest_dir.display()),
            "Repo",
        );
        Ok(())
    }

    fn set_phpmyadmin_theme_default(raw: &str, theme_name: &str) -> String {
        let re = Regex::new(r"\$cfg\['ThemeDefault'\]\s*=\s*'[^']*';").unwrap();
        let replacement = format!("$cfg['ThemeDefault'] = '{}';", theme_name);
        if re.is_match(raw) {
            re.replace_all(raw, replacement.as_str()).to_string()
        } else {
            let mut out = raw.to_string();
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&replacement);
            out.push('\n');
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Repository;
    use serde_json::json;

    #[test]
    fn test_parse_windows_php_releases() {
        let payload = json!({
            "8.4": {
                "version": "8.4.27-1",
                "ts-vs17-x64": {
                    "zip": { "path": "php-8.4.27-1-Win32-vs17-x64.zip" }
                }
            }
        });
        let map = Repository::parse_windows_php_releases(&payload);
        assert_eq!(
            map.get("php-8.4.27").map(String::as_str),
            Some("https://downloads.php.net/~windows/releases/php-8.4.27-1-Win32-vs17-x64.zip")
        );
    }

    #[test]
    fn test_patch_phpmyadmin_config_preserves_vars() {
        let sample = "$cfg['Servers'][$i]['auth_type'] = 'cookie';\n$cfg['Servers'][$i]['host'] = 'localhost';\n$cfg['Servers'][$i]['AllowNoPassword'] = false;";
        let patched = Repository::patch_phpmyadmin_config_content(sample);
        assert!(patched.contains("$cfg['Servers'][$i]['user'] = 'root';"));
        assert!(patched.contains("$cfg['Servers'][$i]['password'] = '';"));
        assert!(patched.contains("['host'] = '127.0.0.1'"));
        assert!(patched.contains("['AllowNoPassword'] = true"));
    }

    #[test]
    fn test_parse_apache_lounge_html() {
        let html = r#"<a href="/download/VS18/binaries/httpd-2.4.71-261112-Win64-VS18.zip">dl</a>"#;
        let map = Repository::parse_apache_lounge_html(html);
        assert_eq!(
            map.get("apache-2.4.71").map(String::as_str),
            Some("https://www.apachelounge.com/download/VS18/binaries/httpd-2.4.71-261112-Win64-VS18.zip")
        );
    }

    #[test]
    fn test_parse_mariadb_branch_json() {
        let payload = json!({
            "releases": {
                "12.3.0": {
                    "files": [
                        {
                            "file_name": "mariadb-12.3.0-winx64.zip",
                            "file_download_url": "http://downloads.mariadb.org/rest-api/mariadb/12.3.0/mariadb-12.3.0-winx64.zip"
                        }
                    ]
                },
                "12.3.3": {
                    "files": [
                        {
                            "file_name": "mariadb-12.3.3-winx64.zip",
                            "file_download_url": "http://downloads.mariadb.org/rest-api/mariadb/12.3.3/mariadb-12.3.3-winx64.zip"
                        }
                    ]
                }
            }
        });
        let parsed = Repository::parse_mariadb_branch_json(&payload).unwrap();
        assert_eq!(parsed.0, "12.3.3");
        assert_eq!(
            parsed.1,
            "https://downloads.mariadb.org/rest-api/mariadb/12.3.3/mariadb-12.3.3-winx64.zip"
        );
    }

    #[test]
    fn test_parse_phpmyadmin_version_json() {
        let payload = json!({
            "version": "5.2.3",
            "releases": [{ "version": "5.2.3" }]
        });
        let map = Repository::parse_phpmyadmin_version_json(&payload);
        assert_eq!(
            map.get("phpMyAdmin-5.2.3").map(String::as_str),
            Some("https://files.phpmyadmin.net/phpMyAdmin/5.2.3/phpMyAdmin-5.2.3-all-languages.zip")
        );
        assert!(map.contains_key("phpMyAdmin-snapshot"));
    }

    #[test]
    fn test_php_branch() {
        assert_eq!(Repository::php_branch("php-8.5.13").as_deref(), Some("8.5"));
        assert_eq!(Repository::php_branch("php-8.5.12").as_deref(), Some("8.5"));
        assert_eq!(Repository::php_branch("php-8.6.0").as_deref(), Some("8.6"));
        assert_eq!(Repository::php_branch("php-7.4.33").as_deref(), Some("7.4"));
    }

    #[test]
    fn test_parse_mailpit_releases_json() {
        let payload = json!([
            {
                "tag_name": "v1.34.1",
                "assets": [
                    {
                        "name": "mailpit-windows-amd64.zip",
                        "browser_download_url": "https://github.com/axllent/mailpit/releases/download/v1.34.1/mailpit-windows-amd64.zip"
                    }
                ]
            }
        ]);
        let map = Repository::parse_mailpit_releases_json(&payload);
        assert_eq!(
            map.get("mailpit-v1.34.1").map(String::as_str),
            Some("https://github.com/axllent/mailpit/releases/download/v1.34.1/mailpit-windows-amd64.zip")
        );
    }
}

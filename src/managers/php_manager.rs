use regex::Regex;
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use crate::core::config::config;
use crate::core::logger::logger;
use crate::managers::setup_manager::DEFAULT_EXTENSIONS;

pub struct PHPManager;

impl PHPManager {
    pub fn update_php_ini() {
        let php_path = match config().php_path() {
            Some(p) => p,
            None => return,
        };
        Self::configure_php_dir(&php_path);
    }

    pub fn configure_php_dir(php_path: &Path) {
        let php_ini_path = php_path.join("php.ini");
        if !php_ini_path.exists() {
            let php_dev = php_path.join("php.ini-development");
            let php_prod = php_path.join("php.ini-production");
            let src = if php_dev.exists() {
                Some(php_dev)
            } else if php_prod.exists() {
                Some(php_prod)
            } else {
                None
            };
            if let Some(tpl) = src {
                if let Err(e) = fs::copy(&tpl, &php_ini_path) {
                    logger().log(&format!("Error creando php.ini: {}", e), "PHP");
                    return;
                }
                logger().log("php.ini creado desde plantilla oficial", "PHP");
            } else {
                return;
            }
        }

        let mut content = match fs::read_to_string(&php_ini_path) {
            Ok(c) => c,
            Err(e) => {
                logger().log(&format!("Error leyendo php.ini: {}", e), "PHP");
                return;
            }
        };

        let new_ext_dir = php_path.join("ext").to_string_lossy().replace('\\', "/");

        let re_ext_active = Regex::new(r"(?m)^extension_dir\s*=.*$").unwrap();
        let re_ext_ext = Regex::new(r#"(?m)^;?extension_dir\s*=\s*"ext".*$"#).unwrap();
        let re_ext_dot = Regex::new(r#"(?m)^;?extension_dir\s*=\s*"\./".*$"#).unwrap();

        if re_ext_active.is_match(&content) {
            content = re_ext_active
                .replace_all(&content, format!("extension_dir = \"{}\"", new_ext_dir))
                .to_string();
        } else if re_ext_ext.is_match(&content) {
            content = re_ext_ext
                .replace_all(&content, format!("extension_dir = \"{}\"", new_ext_dir))
                .to_string();
        } else if re_ext_dot.is_match(&content) {
            content = re_ext_dot
                .replace_all(&content, format!("extension_dir = \"{}\"", new_ext_dir))
                .to_string();
        } else {
            content = content.replace("[PHP]", &format!("[PHP]\nextension_dir = \"{}\"", new_ext_dir));
        }

        let re_mem_active = Regex::new(r"(?m)^\s*memory_limit\s*=").unwrap();
        if !re_mem_active.is_match(&content) {
            let re_mem = Regex::new(r"(?m)^\s*;?\s*memory_limit\s*=.*").unwrap();
            content = re_mem.replace_all(&content, "memory_limit = 512M").to_string();
        }

        let re_exec = Regex::new(r"(?m)^\s*;?\s*max_execution_time\s*=.*").unwrap();
        content = re_exec.replace_all(&content, "max_execution_time = 120").to_string();

        let re_up_active = Regex::new(r"(?m)^\s*upload_max_filesize\s*=").unwrap();
        if !re_up_active.is_match(&content) {
            let re_up = Regex::new(r"(?m)^\s*;?\s*upload_max_filesize\s*=.*").unwrap();
            content = re_up.replace_all(&content, "upload_max_filesize = 128M").to_string();
        }

        let re_post_active = Regex::new(r"(?m)^\s*post_max_size\s*=").unwrap();
        if !re_post_active.is_match(&content) {
            let re_post = Regex::new(r"(?m)^\s*;?\s*post_max_size\s*=.*").unwrap();
            content = re_post.replace_all(&content, "post_max_size = 128M").to_string();
        }

        content = Regex::new(r"(?m)^;?realpath_cache_size\s*=.*")
            .unwrap()
            .replace_all(&content, "realpath_cache_size = 4096k")
            .to_string();
        content = Regex::new(r"(?m)^;?realpath_cache_ttl\s*=.*")
            .unwrap()
            .replace_all(&content, "realpath_cache_ttl = 600")
            .to_string();
        content = Regex::new(r"(?m)^;?default_socket_timeout\s*=.*")
            .unwrap()
            .replace_all(&content, "default_socket_timeout = 60")
            .to_string();

        if let Some(mp_exe) = config().mailpit_exe() {
            let smtp_port = config().mailpit_smtp_port();
            let mp_unix = mp_exe.to_string_lossy().replace('\\', "/");
            content = Regex::new(r"(?m)^;?\s*SMTP\s*=.*")
                .unwrap()
                .replace_all(&content, "SMTP = 127.0.0.1")
                .to_string();
            content = Regex::new(r"(?m)^;?\s*smtp_port\s*=.*")
                .unwrap()
                .replace_all(&content, format!("smtp_port = {}", smtp_port))
                .to_string();
            content = Regex::new(r"(?m)^;?\s*sendmail_path\s*=.*")
                .unwrap()
                .replace_all(
                    &content,
                    format!("sendmail_path = \"\\\"{}\\\" sendmail --smtp-addr 127.0.0.1:{}\"", mp_unix, smtp_port),
                )
                .to_string();
        }

        content = Self::disable_opcache_in_ini(&content);

        let re_iconv = Regex::new(r"(?m)^;?\s*extension\s*=\s*iconv(\.dll)?\s*[\r\n]+").unwrap();
        content = re_iconv.replace_all(&content, "").to_string();

        let php_errors_log = config()
            .tmp_path()
            .join("php_errors.log")
            .to_string_lossy()
            .replace('\\', "/");
        let _ = fs::create_dir_all(config().tmp_path());

        let re_err = Regex::new(r"(?m)^\s*;?\s*error_log\s*=.*").unwrap();
        if re_err.is_match(&content) {
            content = re_err
                .replace_all(&content, format!("error_log = \"{}\"", php_errors_log))
                .to_string();
        } else {
            content.push_str(&format!("\nerror_log = \"{}\"\n", php_errors_log));
        }

        let dump_helper = config().wamp_root.join("etc").join("php_dump_helper.php");
        if dump_helper.exists() {
            let helper_unix = dump_helper.to_string_lossy().replace('\\', "/");
            let re_auto_comment = Regex::new(r"(?m)^\s*;\s*auto_prepend_file\s*=").unwrap();
            let re_auto_empty = Regex::new(r#"(?m)^\s*auto_prepend_file\s*=\s*(""|'')\s*$"#).unwrap();
            if re_auto_comment.is_match(&content) || re_auto_empty.is_match(&content) {
                let re_auto_any = Regex::new(r"(?m)^\s*;?\s*auto_prepend_file\s*=.*").unwrap();
                content = re_auto_any
                    .replace_all(&content, format!("auto_prepend_file = \"{}\"", helper_unix))
                    .to_string();
            }
        }

        if let Err(e) = fs::write(&php_ini_path, content) {
            logger().log(&format!("Error actualizando php.ini: {}", e), "PHP");
            return;
        }
        logger().log("php.ini actualizado (extension_dir, OPcache desactivado y rendimiento)", "PHP");

        let mut active_exts: Vec<String> = config().php_extensions();
        for &def in DEFAULT_EXTENSIONS {
            if !active_exts.iter().any(|e| e.eq_ignore_ascii_case(def)) {
                active_exts.push(def.to_string());
            }
        }
        Self::sync_extensions_for_dir(php_path, &active_exts);
    }

    pub fn get_php_limits() -> (i32, i32) {
        let mut upload_mb = 128;
        let mut mem_mb = 512;
        let php_ini = match config().php_ini() {
            Some(p) if p.exists() => p,
            _ => return (upload_mb, mem_mb),
        };

        if let Ok(content) = fs::read_to_string(&php_ini) {
            if let Some(cap) = Regex::new(r"(?m)^\s*upload_max_filesize\s*=\s*(-?\d+)\s*([KMGkmg]?)")
                .unwrap()
                .captures(&content)
            {
                if let Ok(mut val) = cap[1].parse::<i32>() {
                    match cap[2].to_uppercase().as_str() {
                        "G" => val *= 1024,
                        "K" => val = (val / 1024).max(1),
                        _ => {}
                    }
                    upload_mb = val;
                }
            }
            if let Some(cap) = Regex::new(r"(?m)^\s*memory_limit\s*=\s*(-?\d+)\s*([KMGkmg]?)")
                .unwrap()
                .captures(&content)
            {
                if let Ok(mut val) = cap[1].parse::<i32>() {
                    if val == -1 {
                        mem_mb = -1;
                    } else {
                        match cap[2].to_uppercase().as_str() {
                            "G" => val *= 1024,
                            "K" => val = (val / 1024).max(1),
                            _ => {}
                        }
                        mem_mb = val;
                    }
                }
            }
        }
        (upload_mb, mem_mb)
    }

    pub fn set_php_limits(upload_mb: i32, memory_mb: i32) -> bool {
        let php_ini = match config().php_ini() {
            Some(p) if p.exists() => p,
            _ => return false,
        };

        let mut content = match fs::read_to_string(&php_ini) {
            Ok(c) => c,
            Err(_) => return false,
        };

        let upload_str = format!("{}M", upload_mb);
        let post_str = format!("{}M", upload_mb.max(128));
        let mem_str = if memory_mb == -1 {
            "-1".to_string()
        } else {
            format!("{}M", memory_mb)
        };

        let re_up = Regex::new(r"(?m)^\s*;?\s*upload_max_filesize\s*=.*").unwrap();
        if re_up.is_match(&content) {
            content = re_up
                .replace_all(&content, format!("upload_max_filesize = {}", upload_str))
                .to_string();
        } else {
            content.push_str(&format!("\nupload_max_filesize = {}\n", upload_str));
        }

        let re_post = Regex::new(r"(?m)^\s*;?\s*post_max_size\s*=.*").unwrap();
        if re_post.is_match(&content) {
            content = re_post
                .replace_all(&content, format!("post_max_size = {}", post_str))
                .to_string();
        } else {
            content.push_str(&format!("\npost_max_size = {}\n", post_str));
        }

        let re_mem = Regex::new(r"(?m)^\s*;?\s*memory_limit\s*=.*").unwrap();
        if re_mem.is_match(&content) {
            content = re_mem
                .replace_all(&content, format!("memory_limit = {}", mem_str))
                .to_string();
        } else {
            content.push_str(&format!("\nmemory_limit = {}\n", mem_str));
        }

        if fs::write(&php_ini, content).is_ok() {
            logger().log(
                &format!("Limites actualizados en php.ini: upload={}, mem={}", upload_str, mem_str),
                "PHP",
            );
            true
        } else {
            false
        }
    }

    pub fn get_extensions() -> Vec<(String, bool)> {
        let mut extensions = Vec::new();
        let php_ini = match config().php_ini() {
            Some(p) if p.exists() => p,
            _ => return extensions,
        };

        if let Ok(content) = fs::read_to_string(&php_ini) {
            let mut seen = HashSet::new();
            for line in content.lines() {
                let stripped = line.trim();
                if stripped.starts_with("extension=") || stripped.starts_with(";extension=") {
                    let enabled = !stripped.starts_with(';');
                    let ext_name = stripped
                        .trim_start_matches(';')
                        .trim_start_matches("extension=")
                        .trim()
                        .to_string();
                    if !ext_name.is_empty() && seen.insert((ext_name.clone(), enabled)) {
                        extensions.push((ext_name, enabled));
                    }
                }
            }
        }
        extensions
    }

    pub fn toggle_extension(ext_name: &str) -> bool {
        let php_ini = match config().php_ini() {
            Some(p) if p.exists() => p,
            _ => return false,
        };
        let content = match fs::read_to_string(&php_ini) {
            Ok(c) => c,
            Err(_) => return false,
        };

        let mut new_lines = Vec::new();
        let mut changed = false;
        let mut is_enabled = false;

        for line in content.lines() {
            let stripped = line.trim();
            if stripped.starts_with("extension=") || stripped.starts_with(";extension=") {
                let name = stripped.trim_start_matches(';').trim_start_matches("extension=").trim();
                if name == ext_name {
                    if stripped.starts_with(';') {
                        new_lines.push(format!("extension={}", ext_name));
                        is_enabled = true;
                    } else {
                        new_lines.push(format!(";extension={}", ext_name));
                        is_enabled = false;
                    }
                    changed = true;
                    continue;
                }
            }
            new_lines.push(line.to_string());
        }

        if changed {
            let mut out = new_lines.join("\n");
            out.push('\n');
            if fs::write(&php_ini, out).is_ok() {
                let mut exts = config().php_extensions();
                if is_enabled {
                    if !exts.iter().any(|e| e == ext_name) {
                        exts.push(ext_name.to_string());
                    }
                } else {
                    exts.retain(|e| e != ext_name);
                }
                config().set_php_extensions(exts);
                logger().log(&format!("Extension '{}' actualizada", ext_name), "PHP");
                return true;
            }
        }
        false
    }

    pub fn add_extension(ext_name: &str) -> bool {
        let php_ini = match config().php_ini() {
            Some(p) if p.exists() => p,
            _ => return false,
        };
        let mut content = match fs::read_to_string(&php_ini) {
            Ok(c) => c,
            Err(_) => return false,
        };

        if content.contains(&format!("extension={}", ext_name)) {
            return true;
        }
        content.push_str(&format!("\nextension={}\n", ext_name));
        fs::write(&php_ini, content).is_ok()
    }

    pub fn sync_extensions(enabled_extensions: &[String]) {
        if let Some(php_path) = config().php_path() {
            Self::sync_extensions_for_dir(&php_path, enabled_extensions);
        }
    }

    pub fn sync_extensions_for_dir(php_path: &Path, enabled_extensions: &[String]) {
        let php_ini = php_path.join("php.ini");
        if !php_ini.exists() || enabled_extensions.is_empty() {
            return;
        }
        let ext_dir = php_path.join("ext");

        let content = match fs::read_to_string(&php_ini) {
            Ok(c) => c,
            Err(_) => return,
        };

        let enabled_set: HashSet<&str> = enabled_extensions
            .iter()
            .map(|s| s.as_str())
            .filter(|s| *s != "iconv")
            .filter(|s| {
                // Solo habilitar si existe su DLL en ext/ (evita errores de arranque con imagick en PHP recien instalado)
                let clean = s.trim_start_matches("php_").trim_end_matches(".dll");
                ext_dir.join(format!("php_{}.dll", clean)).exists()
            })
            .collect();

        let re_ext = Regex::new(r"^(;)?extension\s*=\s*([^; \t\r\n]+)").unwrap();
        let mut new_lines = Vec::new();
        let mut changed = false;
        let mut found = HashSet::new();

        for line in content.lines() {
            let stripped = line.trim();
            if let Some(cap) = re_ext.captures(stripped) {
                let is_commented = cap.get(1).is_some();
                let raw_name = cap[2].to_string();
                let ext_name = raw_name
                    .trim_start_matches("php_")
                    .trim_end_matches(".dll")
                    .to_string();

                if ext_name == "iconv" || raw_name == "iconv" {
                    changed = true;
                    continue;
                }

                if (enabled_set.contains(ext_name.as_str()) || enabled_set.contains(raw_name.as_str()))
                    && is_commented
                {
                    new_lines.push(format!("extension={}", raw_name));
                    found.insert(ext_name);
                    found.insert(raw_name);
                    changed = true;
                } else {
                    if !is_commented {
                        found.insert(ext_name);
                        found.insert(raw_name);
                    }
                    new_lines.push(line.to_string());
                }
            } else {
                new_lines.push(line.to_string());
            }
        }

        for ext in &enabled_set {
            let dll_name = format!("php_{}.dll", ext);
            if !found.contains(*ext) && !found.contains(&dll_name) {
                new_lines.push(format!("extension={}", ext));
                changed = true;
            }
        }

        if changed {
            let mut out = new_lines.join("\n");
            out.push('\n');
            if fs::write(&php_ini, out).is_ok() {
                logger().log(
                    &format!("Sincronizadas {} extensiones en php.ini", enabled_set.len()),
                    "PHP",
                );
            }
        }
    }

    pub fn is_imagick_installed() -> bool {
        let php_path = match config().php_path() {
            Some(p) => p,
            None => return false,
        };
        let dll_exists = php_path.join("ext").join("php_imagick.dll").exists();
        let enabled = Self::get_extensions()
            .into_iter()
            .any(|(name, on)| name == "imagick" && on);
        dll_exists && enabled
    }

    pub fn install_imagick<F: Fn(u8)>(progress_cb: F) -> bool {
        let php_ver = match config().active_php_version() {
            Some(v) => v,
            None => {
                logger().log("No hay version de PHP activa para instalar Imagick", "PHP");
                return false;
            }
        };
        let php_path = match config().php_path() {
            Some(p) => p,
            None => return false,
        };

        let re_ver = Regex::new(r"php-(\d+\.\d+)").unwrap();
        let ver = match re_ver.captures(&php_ver) {
            Some(cap) => cap[1].to_string(),
            None => {
                logger().log(&format!("No se pudo determinar la version de PHP desde '{}'", php_ver), "PHP");
                return false;
            }
        };

        let compilers = Self::imagick_compiler_candidates(&php_ver, &ver);
        let candidates = ["3.8.1", "3.8.0", "3.7.0"];
        let bases = [
            "https://downloads.php.net/~windows/pecl/releases/imagick",
            "https://windows.php.net/downloads/pecl/releases/imagick",
        ];
        let tmp_dir = config().tmp_path().join("imagick_dl");
        let _ = fs::create_dir_all(&tmp_dir);

        // Priorizar URL configurada en etc/imagick.conf
        let mut attempt_urls: Vec<(String, String, String)> = Vec::new();
        if let Some((conf_ver, conf_url)) = Self::load_imagick_from_conf(&ver) {
            attempt_urls.push((conf_ver, "conf".to_string(), conf_url));
        }
        for imagick_ver in candidates {
            for compiler in &compilers {
                for base in bases {
                    let url = format!(
                        "{}/{}/php_imagick-{}-{}-ts-{}-x64.zip",
                        base, imagick_ver, imagick_ver, ver, compiler
                    );
                    if !attempt_urls.iter().any(|(_, _, u)| u == &url) {
                        attempt_urls.push((imagick_ver.to_string(), (*compiler).to_string(), url));
                    }
                }
            }
        }

        for (imagick_ver, compiler, url) in attempt_urls {
            logger().log(
                &format!(
                    "Buscando Imagick {} para PHP {} ({})...",
                    imagick_ver, ver, compiler
                ),
                "PHP",
            );

            let resp = match ureq::get(&url).set("User-Agent", "Mozilla/5.0").call() {
                Ok(r) => r,
                Err(_) => continue,
            };

            let total_size: usize = resp
                .header("Content-Length")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);

            let zip_path = tmp_dir.join("imagick.zip");
            let mut reader = resp.into_reader();
            let mut out_file = match fs::File::create(&zip_path) {
                Ok(f) => f,
                Err(_) => continue,
            };

            let mut buf = [0u8; 8192];
            let mut downloaded = 0usize;
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if out_file.write_all(&buf[..n]).is_err() {
                            break;
                        }
                        downloaded += n;
                        if total_size > 0 {
                            let pct = ((downloaded * 100) / total_size).min(100) as u8;
                            progress_cb(pct);
                        }
                    }
                    Err(_) => break,
                }
            }
            drop(out_file);

            let extract_dir = tmp_dir.join("extracted");
            let _ = fs::remove_dir_all(&extract_dir);
            let _ = fs::create_dir_all(&extract_dir);

            if let Ok(zf) = fs::File::open(&zip_path) {
                if let Ok(mut archive) = zip::ZipArchive::new(zf) {
                    if archive.extract(&extract_dir).is_ok() {
                        let ext_dir = php_path.join("ext");
                        let _ = fs::create_dir_all(&ext_dir);
                        let dll_src = extract_dir.join("php_imagick.dll");
                        if dll_src.exists() {
                            let _ = fs::copy(&dll_src, ext_dir.join("php_imagick.dll"));
                        }

                        let apache_bin = config().apache_path().map(|p| p.join("bin"));
                        if let Ok(entries) = fs::read_dir(&extract_dir) {
                            for entry in entries.flatten() {
                                let name = entry.file_name().to_string_lossy().to_string();
                                if (name.starts_with("CORE_RL_")
                                    || name.starts_with("IM_MOD_RL_"))
                                    && name.ends_with(".dll")
                                {
                                    let _ = fs::copy(entry.path(), php_path.join(&name));
                                    if let Some(ref abin) = apache_bin {
                                        if abin.exists() {
                                            let _ = fs::copy(entry.path(), abin.join(&name));
                                        }
                                    }
                                }
                            }
                        }

                        Self::add_extension("imagick");
                        let mut exts = config().php_extensions();
                        if !exts.iter().any(|e| e == "imagick") {
                            exts.push("imagick".to_string());
                            config().set_php_extensions(exts);
                        }
                        Self::sync_extensions(&config().php_extensions());
                        Self::save_imagick_to_conf(&ver, &imagick_ver, &url);
                        let _ = fs::remove_dir_all(&tmp_dir);
                        logger().log(
                            &format!(
                                "Imagick {} instalado y habilitado en PHP {} ({})",
                                imagick_ver, ver, compiler
                            ),
                            "PHP",
                        );
                        return true;
                    }
                }
            }
        }

        let _ = fs::remove_dir_all(&tmp_dir);
        logger().log(
            &format!("No se encontro un paquete compatible de Imagick para PHP {}", ver),
            "PHP",
        );
        false
    }

    pub fn parse_imagick_conf(raw: &str, major_minor: &str) -> Option<(String, String)> {
        let mut version = String::new();
        let target_key = format!("php-{}", major_minor);
        let mut matched_url = None;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let val = v.trim();
                if key == "version" && !val.is_empty() {
                    version = val.to_string();
                } else if key == target_key && !val.is_empty() {
                    matched_url = Some(val.to_string());
                }
            }
        }
        matched_url.map(|u| {
            let ver = if version.is_empty() {
                "conf".to_string()
            } else {
                version
            };
            (ver, u)
        })
    }

    fn load_imagick_from_conf(major_minor: &str) -> Option<(String, String)> {
        let conf_path = config().wamp_root.join("etc").join("imagick.conf");
        let raw = fs::read_to_string(conf_path).ok()?;
        Self::parse_imagick_conf(&raw, major_minor)
    }

    fn save_imagick_to_conf(major_minor: &str, imagick_ver: &str, url: &str) {
        let conf_path = config().wamp_root.join("etc").join("imagick.conf");
        let mut entries: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        let mut version = imagick_ver.to_string();
        if let Ok(raw) = fs::read_to_string(&conf_path) {
            for line in raw.lines() {
                if let Some((k, v)) = line.trim().split_once('=') {
                    let key = k.trim().to_string();
                    let val = v.trim().to_string();
                    if key == "version" {
                        if version == "conf" && !val.is_empty() {
                            version = val;
                        }
                    } else if !key.is_empty() && !val.is_empty() {
                        entries.insert(key, val);
                    }
                }
            }
        }
        entries.insert(format!("php-{}", major_minor), url.to_string());
        let mut out = format!("version = {}\n", version);
        for (k, v) in entries {
            out.push_str(&format!("{} = {}\n", k, v));
        }
        let _ = fs::write(conf_path, out);
    }

    pub fn imagick_compiler_candidates(php_ver_name: &str, major_minor: &str) -> Vec<&'static str> {
        let lower = php_ver_name.to_lowercase();
        let mut out = Vec::new();
        for tag in ["vs18", "vs17", "vs16", "vc15"] {
            if lower.contains(tag) && !out.contains(&tag) {
                out.push(tag);
            }
        }

        let parts: Vec<u32> = major_minor
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect();
        let (maj, min) = (
            parts.first().copied().unwrap_or(8),
            parts.get(1).copied().unwrap_or(0),
        );

        let defaults: &[&str] = if maj < 8 {
            &["vc15"]
        } else if (maj, min) >= (8, 6) {
            &["vs18", "vs17"]
        } else if (maj, min) >= (8, 4) {
            &["vs17", "vs18"]
        } else {
            &["vs16", "vs17"]
        };

        for &tag in defaults {
            if !out.contains(&tag) {
                out.push(tag);
            }
        }
        out
    }

    pub fn disable_opcache_in_ini(raw: &str) -> String {
        let mut content = Regex::new(r"(?m)^\s*zend_extension\s*=\s*(php_)?opcache(\.dll)?\s*$")
            .unwrap()
            .replace_all(raw, ";zend_extension=opcache")
            .to_string();
        let re_opcache_enable = Regex::new(r"(?m)^\s*;?\s*opcache\.enable\s*=.*").unwrap();
        if re_opcache_enable.is_match(&content) {
            content = re_opcache_enable
                .replace_all(&content, "opcache.enable=0")
                .to_string();
        } else {
            content.push_str("\nopcache.enable=0\n");
        }
        content
    }
}

pub fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst.join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), dst.join(entry.file_name()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::PHPManager;

    #[test]
    fn test_disable_opcache_in_ini() {
        let ini = "zend_extension=opcache\nopcache.enable=1\n";
        let out = PHPManager::disable_opcache_in_ini(ini);
        assert!(out.contains(";zend_extension=opcache"));
        assert!(out.contains("opcache.enable=0"));
        assert!(!out.contains("opcache.enable=1"));
    }

    #[test]
    fn test_imagick_compiler_candidates() {
        assert_eq!(PHPManager::imagick_compiler_candidates("php-8.6.0", "8.6")[0], "vs18");
        assert_eq!(PHPManager::imagick_compiler_candidates("php-8.5.13", "8.5")[0], "vs17");
        assert_eq!(PHPManager::imagick_compiler_candidates("php-8.3.10", "8.3")[0], "vs16");
        assert_eq!(PHPManager::imagick_compiler_candidates("php-7.4.33", "7.4")[0], "vc15");
    }

    #[test]
    fn test_parse_imagick_conf() {
        let raw = "version = 3.8.1\nphp-8.6 = https://downloads.php.net/~windows/pecl/releases/imagick/3.8.1/php_imagick-3.8.1-8.6-ts-vs18-x64.zip\n";
        let (v, u) = PHPManager::parse_imagick_conf(raw, "8.6").expect("should match 8.6");
        assert_eq!(v, "3.8.1");
        assert!(u.ends_with("php_imagick-3.8.1-8.6-ts-vs18-x64.zip"));
        assert!(PHPManager::parse_imagick_conf(raw, "8.1").is_none());
    }
}

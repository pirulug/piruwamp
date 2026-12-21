use regex::Regex;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{is_port_in_use, silent_command};
use crate::managers::php_manager::PHPManager;
use crate::managers::vhost::VHostManager;

pub struct ApacheService {
    name: &'static str,
    process: Mutex<Option<Child>>,
}

impl ApacheService {
    pub fn new() -> Self {
        Self {
            name: "Apache",
            process: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        if let Ok(mut guard) = self.process.lock() {
            if let Some(ref mut child) = *guard {
                if matches!(child.try_wait(), Ok(None)) {
                    return true;
                }
            }
        }
        if let Ok(out) = silent_command("tasklist")
            .args(["/FI", "IMAGENAME eq httpd.exe", "/NH"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            return text.contains("httpd.exe");
        }
        false
    }

    pub fn start(&self) -> bool {
        let has_child = self
            .process
            .lock()
            .map(|mut g| g.as_mut().map(|c| matches!(c.try_wait(), Ok(None))).unwrap_or(false))
            .unwrap_or(false);

        if self.is_running() && !has_child {
            logger().log(
                "Detectado proceso httpd.exe huerfano en ejecucion. Cerrando para liberar puerto 80...",
                self.name,
            );
            self.stop();
            thread::sleep(Duration::from_millis(500));
        }

        if has_child {
            return true;
        }

        let port = config().apache_port();
        if is_port_in_use(port) {
            logger().log(
                &format!(
                    "Error: El puerto {} ya esta en uso por otro programa. Deten ese servicio antes de iniciar Apache.",
                    port
                ),
                self.name,
            );
            return false;
        }

        self.update_configs();

        let exe_path = match config().apache_exe() {
            Some(p) if p.exists() => p,
            _ => {
                logger().log("No se encontro el ejecutable httpd.exe de Apache", self.name);
                return false;
            }
        };

        let mut cmd = silent_command(&exe_path);
        // Anteponer la carpeta del PHP activo y Apache/bin al PATH para evitar que Windows cargue
        // php8ts.dll o DLLs de otra instalacion de PHP (ej. Laragon/XAMPP en el PATH del sistema).
        let mut path_prefix = Vec::new();
        if let Some(php_dir) = config().php_path() {
            path_prefix.push(php_dir.to_string_lossy().to_string());
        }
        if let Some(ap_bin) = exe_path.parent() {
            path_prefix.push(ap_bin.to_string_lossy().to_string());
        }
        if !path_prefix.is_empty() {
            let sys_path = std::env::var("PATH").unwrap_or_default();
            cmd.env("PATH", format!("{};{}", path_prefix.join(";"), sys_path));
        }
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        match cmd.spawn() {
            Ok(mut child) => {
                if let Some(stdout) = child.stdout.take() {
                    let name = self.name;
                    thread::spawn(move || {
                        let reader = BufReader::new(stdout);
                        for line in reader.lines().map_while(Result::ok) {
                            let trimmed = line.trim();
                            if !trimmed.is_empty() {
                                logger().log(trimmed, name);
                            }
                        }
                    });
                }
                if let Some(stderr) = child.stderr.take() {
                    let name = self.name;
                    thread::spawn(move || {
                        let reader = BufReader::new(stderr);
                        for line in reader.lines().map_while(Result::ok) {
                            let trimmed = line.trim();
                            if !trimmed.is_empty() {
                                logger().log(trimmed, name);
                            }
                        }
                    });
                }
                if let Ok(mut guard) = self.process.lock() {
                    *guard = Some(child);
                }
                logger().log("Iniciado", self.name);
                true
            }
            Err(e) => {
                logger().log(&format!("Error al iniciar Apache: {}", e), self.name);
                false
            }
        }
    }

    pub fn stop(&self) -> bool {
        if let Ok(mut guard) = self.process.lock() {
            if let Some(mut child) = guard.take() {
                let pid = child.id().to_string();
                let _ = silent_command("taskkill")
                    .args(["/F", "/T", "/PID", &pid])
                    .output();
                let _ = child.kill();
            }
        }

        let _ = silent_command("taskkill")
            .args(["/F", "/IM", "httpd.exe", "/T"])
            .output();

        logger().log("Detenido", self.name);
        true
    }

    pub fn restart(&self) -> bool {
        if self.is_running() {
            self.stop();
            thread::sleep(Duration::from_millis(500));
        }
        self.start()
    }

    pub fn update_configs(&self) {
        self.update_httpd_conf();
        self.update_mod_php_conf();
        self.update_extra_confs();
        PHPManager::update_php_ini();
    }

    pub fn check_and_enable_mod_rewrite(&self, content: &str) -> (String, String) {
        let re_active = Regex::new(r"(?m)^\s*LoadModule\s+rewrite_module\s+").unwrap();
        if re_active.is_match(content) {
            return (content.to_string(), "mod_rewrite verificado y activo".to_string());
        }

        let re_commented = Regex::new(r"(?m)^\s*#\s*(LoadModule\s+rewrite_module\s+.*)$").unwrap();
        if re_commented.is_match(content) {
            let new_content = re_commented.replace_all(content, "$1").to_string();
            return (
                new_content,
                "mod_rewrite estaba deshabilitado; ha sido activado (descomentado)".to_string(),
            );
        }

        let rewrite_line = "LoadModule rewrite_module modules/mod_rewrite.so";
        let re_any_load = Regex::new(r"(?m)^\s*#?\s*LoadModule\s+.*$").unwrap();
        if let Some(last) = re_any_load.find_iter(content).last() {
            let pos = last.end();
            let mut new_content = String::with_capacity(content.len() + rewrite_line.len() + 2);
            new_content.push_str(&content[..pos]);
            new_content.push('\n');
            new_content.push_str(rewrite_line);
            new_content.push_str(&content[pos..]);
            (
                new_content,
                "mod_rewrite no estaba presente; ha sido agregado y activado".to_string(),
            )
        } else {
            (
                format!("{}\n{}", rewrite_line, content),
                "mod_rewrite no estaba presente; ha sido agregado y activado".to_string(),
            )
        }
    }

    pub fn ensure_mod_rewrite(&self) -> bool {
        let apache_path = match config().apache_path() {
            Some(p) if p.exists() => p,
            _ => return false,
        };
        let httpd_conf = apache_path.join("conf").join("httpd.conf");
        if !httpd_conf.exists() {
            return false;
        }

        let content = match fs::read_to_string(&httpd_conf) {
            Ok(c) => c,
            Err(e) => {
                logger().log(&format!("Error verificando mod_rewrite en httpd.conf: {}", e), self.name);
                return false;
            }
        };

        let (new_content, msg) = self.check_and_enable_mod_rewrite(&content);
        if new_content != content {
            if let Err(e) = fs::write(&httpd_conf, new_content) {
                logger().log(&format!("Error guardando httpd.conf: {}", e), self.name);
                return false;
            }
        }
        logger().log(&msg, self.name);
        true
    }

    pub fn ensure_ssl_certs(&self) -> bool {
        let ssl_dir = config().wamp_root.join("etc").join("ssl");
        let crt_path = ssl_dir.join("piruwamp.crt");
        let key_path = ssl_dir.join("piruwamp.key");
        if crt_path.exists() && key_path.exists() {
            return true;
        }

        let apache_dir = match config().apache_path() {
            Some(p) if p.exists() => p,
            _ => return false,
        };
        let openssl_exe = apache_dir.join("bin").join("openssl.exe");
        if !openssl_exe.exists() {
            return false;
        }

        let _ = fs::create_dir_all(&ssl_dir);
        let san_cnf = ssl_dir.join("openssl_san.cnf");
        let cnf_content = "[req]\n\
                           default_bits = 2048\n\
                           prompt = no\n\
                           default_md = sha256\n\
                           x509_extensions = v3_req\n\
                           distinguished_name = dn\n\n\
                           [dn]\n\
                           CN = localhost\n\n\
                           [v3_req]\n\
                           subjectAltName = @alt_names\n\n\
                           [alt_names]\n\
                           DNS.1 = localhost\n\
                           DNS.2 = *.test\n\
                           IP.1 = 127.0.0.1\n";
        if fs::write(&san_cnf, cnf_content).is_err() {
            return false;
        }

        let out = silent_command(&openssl_exe)
            .args([
                "req",
                "-x509",
                "-nodes",
                "-days",
                "825",
                "-newkey",
                "rsa:2048",
                "-keyout",
                &key_path.to_string_lossy(),
                "-out",
                &crt_path.to_string_lossy(),
                "-config",
                &san_cnf.to_string_lossy(),
            ])
            .output();
        let _ = fs::remove_file(&san_cnf);

        match out {
            Ok(o) if o.status.success() && crt_path.exists() && key_path.exists() => {
                logger().log("Certificado SSL local generado (localhost / *.test)", self.name);
                true
            }
            _ => {
                logger().log("No se pudo generar el certificado SSL local", self.name);
                false
            }
        }
    }

    fn enable_module(content: &str, module_name: &str, module_so: &str) -> String {
        let re_active = Regex::new(&format!(r"(?m)^\s*LoadModule\s+{}\s+", module_name)).unwrap();
        if re_active.is_match(content) {
            return content.to_string();
        }
        let re_commented =
            Regex::new(&format!(r"(?m)^\s*#\s*(LoadModule\s+{}\s+.*)$", module_name)).unwrap();
        if re_commented.is_match(content) {
            return re_commented.replace_all(content, "$1").to_string();
        }
        format!("LoadModule {} modules/{}\n{}", module_name, module_so, content)
    }

    pub fn update_httpd_conf(&self) {
        let apache_dir = match config().apache_path() {
            Some(p) if p.exists() => p,
            _ => return,
        };
        let httpd_conf = apache_dir.join("conf").join("httpd.conf");
        if !httpd_conf.exists() {
            return;
        }

        let _ = fs::create_dir_all(apache_dir.join("logs"));

        let wamp_root = config().wamp_root_unix();
        let apache_path = apache_dir.to_string_lossy().replace('\\', "/");
        let www_path = config().www_path().to_string_lossy().replace('\\', "/");

        let mod_php_conf = format!("{}/etc/apache2/mod_php.conf", wamp_root);
        let alias_path = format!("{}/etc/apache2/alias/*.conf", wamp_root);
        let sites_enabled_path = format!("{}/etc/apache2/sites-enabled/*.conf", wamp_root);

        let mut content = match fs::read_to_string(&httpd_conf) {
            Ok(c) => c,
            Err(e) => {
                logger().log(&format!("Error leyendo httpd.conf: {}", e), self.name);
                return;
            }
        };

        // 1. SRVROOT
        let re_srvroot = Regex::new(r"(?m)^\s*Define\s+SRVROOT\s+.*$").unwrap();
        content = re_srvroot
            .replace_all(&content, format!("Define SRVROOT \"{}\"", apache_path))
            .to_string();

        // 2. DocumentRoot y Directory
        let re_docroot = Regex::new(r"(?m)^\s*DocumentRoot\s+.*$").unwrap();
        content = re_docroot
            .replace_all(&content, format!("DocumentRoot \"{}\"", www_path))
            .to_string();

        let re_dir = Regex::new(r#"(?m)^\s*<Directory\s+"?([^">\n]+)"?>"#).unwrap();
        content = re_dir
            .replace_all(&content, |caps: &regex::Captures| {
                let raw_path = caps[1].to_lowercase();
                let trimmed = raw_path.trim();
                if (raw_path.contains("htdocs")
                    || raw_path.contains("www")
                    || raw_path.contains("${srvroot}")
                    || raw_path.contains(":/")
                    || raw_path.contains(":\\"))
                    && trimmed != "/"
                    && trimmed != "${srvroot}"
                    && trimmed != "${srvroot}/"
                    && !raw_path.contains("cgi-bin")
                {
                    format!("<Directory \"{}\">", www_path)
                } else {
                    caps[0].to_string()
                }
            })
            .to_string();

        // 2.1 AllowOverride All en DocumentRoot
        let escaped_www = regex::escape(&www_path);
        let block_pat = format!(r#"(?is)<Directory\s+"?{}"?>[\s\S]*?</Directory>"#, escaped_www);
        if let Ok(re_block) = Regex::new(&block_pat) {
            let re_override = Regex::new(r"(?im)^\s*AllowOverride\s+None\b").unwrap();
            content = re_block
                .replace_all(&content, |caps: &regex::Captures| {
                    re_override.replace_all(&caps[0], "    AllowOverride All").to_string()
                })
                .to_string();
        }

        // 3. DirectoryIndex
        if !content.contains("DirectoryIndex index.php") {
            content = content.replace("DirectoryIndex index.html", "DirectoryIndex index.php index.html");
        }

        // 3.1 Listen, ServerName y HostnameLookups
        let ap_port = config().apache_port();
        let re_listen = Regex::new(r"(?m)^\s*Listen\s+\d+\s*$").unwrap();
        let mut replaced_http_listen = false;
        content = re_listen
            .replace_all(&content, |caps: &regex::Captures| {
                let line = caps[0].trim();
                if line == "Listen 443" {
                    "Listen 443".to_string()
                } else if !replaced_http_listen {
                    replaced_http_listen = true;
                    format!("Listen {}", ap_port)
                } else {
                    caps[0].to_string()
                }
            })
            .to_string();
        if !replaced_http_listen {
            content.push_str(&format!("\nListen {}\n", ap_port));
        }

        let re_servername = Regex::new(r"(?m)^ServerName .*").unwrap();
        let sn_line = format!("ServerName localhost:{}", ap_port);
        if re_servername.is_match(&content) {
            content = re_servername.replace_all(&content, sn_line.as_str()).to_string();
        } else {
            content.push_str(&format!("\n{}", sn_line));
        }

        if !content.contains("HostnameLookups Off") {
            content.push_str("\nHostnameLookups Off\nUseCanonicalName Off\n");
        }

        // 3.2 mod_rewrite
        let (updated_content, rewrite_msg) = self.check_and_enable_mod_rewrite(&content);
        content = updated_content;
        logger().log(&rewrite_msg, self.name);

        // 3.3 SSL (HTTPS local para *.test y localhost)
        if self.ensure_ssl_certs() {
            content = Self::enable_module(&content, "ssl_module", "mod_ssl.so");
            content = Self::enable_module(&content, "socache_shmcb_module", "mod_socache_shmcb.so");
            let re_listen_443 = Regex::new(r"(?m)^\s*Listen\s+443\b").unwrap();
            if !re_listen_443.is_match(&content) {
                let re_listen_80 = Regex::new(r"(?m)^(\s*Listen\s+80\b.*)$").unwrap();
                if re_listen_80.is_match(&content) {
                    content = re_listen_80
                        .replace(&content, "$1\nListen 443")
                        .to_string();
                } else {
                    content.push_str("\nListen 443\n");
                }
            }
        }

        // Optimizaciones Windows
        if !content.contains("AcceptFilter http none") {
            content.push_str(
                "\n# Optimizaciones de rendimiento PiruWamp\n\
                 AcceptFilter http none\n\
                 AcceptFilter https none\n\
                 EnableSendfile Off\n\
                 EnableMMAP Off\n\
                 KeepAlive On\n\
                 MaxKeepAliveRequests 500\n\
                 KeepAliveTimeout 5\n\
                 <IfModule mpm_winnt_module>\n    \
                     ThreadsPerChild 250\n    \
                     MaxConnectionsPerChild 0\n\
                 </IfModule>\n",
            );
        }

        // 4. Includes
        content = Self::update_or_add_include(&content, r"mod_php\.conf", &format!("Include \"{}\"", mod_php_conf));
        content = Self::update_or_add_include(&content, r"alias[/\\*]*\.conf", &format!("IncludeOptional \"{}\"", alias_path));
        content = Self::update_or_add_include(
            &content,
            r"sites-enabled[/\\*]*\.conf",
            &format!("IncludeOptional \"{}\"", sites_enabled_path),
        );

        match fs::write(&httpd_conf, content) {
            Ok(_) => logger().log(
                "httpd.conf actualizado con DocumentRoot, mod_rewrite, Index e Includes",
                self.name,
            ),
            Err(e) => logger().log(&format!("Error actualizando httpd.conf: {}", e), self.name),
        }
    }

    fn update_or_add_include(text: &str, filename_pattern: &str, new_include: &str) -> String {
        let pat = format!(r"(?im)^Include(?:Optional)?\s+.*{}.*$", filename_pattern);
        if let Ok(re) = Regex::new(&pat) {
            if re.is_match(text) {
                return re.replace_all(text, new_include).to_string();
            }
        }
        format!("{}\n{}", text, new_include)
    }

    pub fn update_mod_php_conf(&self) {
        let mod_php_conf = config().wamp_root.join("etc").join("apache2").join("mod_php.conf");
        let php_dir = match config().php_path() {
            Some(p) if p.exists() => p,
            _ => {
                logger().log("No se encontro la ruta de PHP para mod_php.conf", self.name);
                return;
            }
        };

        let mut php_dll: Option<std::path::PathBuf> = None;
        let mut all_dlls = Vec::new();
        if let Ok(entries) = fs::read_dir(&php_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                let lower = name.to_lowercase();
                if lower.starts_with("php") && lower.contains("apache2_4.dll") && php_dll.is_none() {
                    php_dll = Some(entry.path());
                }
                if lower.ends_with(".dll") {
                    all_dlls.push(name);
                }
            }
        }
        all_dlls.sort();

        let php_dll = match php_dll {
            Some(p) => p,
            None => {
                logger().log(
                    &format!("No se encontro el DLL de Apache para PHP en {}", php_dir.display()),
                    self.name,
                );
                return;
            }
        };

        let dll_name = php_dll
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_lowercase();
        let module_name = if dll_name.starts_with("php7") {
            "php7_module"
        } else if dll_name.starts_with("php5") {
            "php5_module"
        } else {
            "php_module"
        };

        let priority_libs = ["libcrypto", "libssl", "libsodium", "libssh2", "libsqlite3"];
        let mut load_file_lines: Vec<String> = Vec::new();

        for prefix in priority_libs {
            for file in &all_dlls {
                if file.to_lowercase().starts_with(prefix) {
                    let full = php_dir.join(file).to_string_lossy().replace('\\', "/");
                    let line = format!("LoadFile \"{}\"", full);
                    if !load_file_lines.contains(&line) {
                        load_file_lines.push(line);
                    }
                }
            }
        }

        for file in &all_dlls {
            let lower = file.to_lowercase();
            if (lower.starts_with("lib")
                || lower.starts_with("icu")
                || lower.starts_with("glib")
                || lower == "nghttp2.dll")
                && !lower.starts_with("php")
            {
                let full = php_dir.join(file).to_string_lossy().replace('\\', "/");
                let line = format!("LoadFile \"{}\"", full);
                if !load_file_lines.contains(&line) {
                    load_file_lines.push(line);
                }
            }
        }

        // Cargar explicitamente php8ts.dll / php7ts.dll del PHP activo antes de php8apache2_4.dll
        // para garantizar que Apache nunca cargue un php8ts.dll antiguo desde el PATH del sistema.
        for ts_dll in ["php8ts.dll", "php7ts.dll"] {
            let ts_path = php_dir.join(ts_dll);
            if ts_path.exists() {
                let full = ts_path.to_string_lossy().replace('\\', "/");
                let line = format!("LoadFile \"{}\"", full);
                if !load_file_lines.contains(&line) {
                    load_file_lines.push(line);
                }
            }
        }

        let mut load_block = load_file_lines.join("\n");
        if !load_block.is_empty() {
            load_block.push('\n');
        }

        let formatted_dll = php_dll.to_string_lossy().replace('\\', "/");
        let formatted_php = php_dir.to_string_lossy().replace('\\', "/");
        let content = format!(
            "# This file is auto-generated, so please keep it intact.\n\
             {}LoadModule {} \"{}\"\n\
             PHPIniDir \"{}\"\n\
             <IfModule mime_module>\n    \
                 AddType application/x-httpd-php .php\n\
             </IfModule>\n",
            load_block, module_name, formatted_dll, formatted_php
        );

        match fs::write(&mod_php_conf, content) {
            Ok(_) => {
                let php_folder = php_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("PHP");
                logger().log(
                    &format!("mod_php.conf actualizado ({}) con PHP en {}", module_name, php_folder),
                    self.name,
                );
            }
            Err(e) => logger().log(&format!("Error actualizando mod_php.conf: {}", e), self.name),
        }
    }

    pub fn update_extra_confs(&self) {
        let alias_dir = config().wamp_root.join("etc").join("apache2").join("alias");
        let sites_dir = config().wamp_root.join("etc").join("apache2").join("sites-enabled");
        let _ = fs::create_dir_all(&alias_dir);
        let _ = fs::create_dir_all(&sites_dir);

        let pma_path = config()
            .phpmyadmin_path()
            .unwrap_or_else(|| config().bin_phpmyadmin_path().join("phpMyAdmin"))
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string();
        let www_dir = config()
            .www_path()
            .to_string_lossy()
            .replace('\\', "/")
            .trim_end_matches('/')
            .to_string();

        let pma_conf = alias_dir.join("phpmyadmin.conf");
        let pma_content = format!(
            "Alias /phpmyadmin \"{}/\"\n\
             <Directory \"{}/\">\n    \
                 Options Indexes FollowSymLinks MultiViews\n    \
                 AllowOverride All\n    \
                 Require all granted\n    \
                 php_value display_errors 0\n    \
                 php_value error_reporting 24575\n\
             </Directory>\n",
            pma_path, pma_path
        );
        let _ = fs::write(&pma_conf, pma_content);

        let adminer_dir = config().wamp_root.join("bin").join("adminer");
        let _ = fs::create_dir_all(&adminer_dir);
        let adminer_path = adminer_dir.to_string_lossy().replace('\\', "/");
        let adminer_conf = alias_dir.join("adminer.conf");
        let adminer_content = format!(
            "Alias /adminer \"{}/\"\n\
             <Directory \"{}/\">\n    \
                 DirectoryIndex index.php\n    \
                 AllowOverride All\n    \
                 Require all granted\n\
             </Directory>\n",
            adminer_path, adminer_path
        );
        let _ = fs::write(&adminer_conf, adminer_content);

        let old_piru = alias_dir.join("piruwamp.localhost.conf");
        if old_piru.exists() {
            let _ = fs::remove_file(old_piru);
        }

        VHostManager::sync_sites();

        let re_www = Regex::new(r#"(?i)[A-Za-z]:[\\/][^"\r\n]*[\\/]www[\\/]*"#).unwrap();
        let re_pma = Regex::new(r#"(?i)[A-Za-z]:[\\/][^"\r\n]*[\\/]bin[\\/]phpmyadmin[\\/]*"#).unwrap();

        for dir in [&alias_dir, &sites_dir] {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.extension().and_then(|e| e.to_str()) != Some("conf") {
                        continue;
                    }
                    let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                    if fname == "phpmyadmin.conf" || fname == "adminer.conf" || fname == "00-default.conf" {
                        continue;
                    }
                    if let Ok(content) = fs::read_to_string(&p) {
                        let step1 = re_www.replace_all(&content, format!("{}/", www_dir));
                        let updated = re_pma.replace_all(&step1, format!("{}/", pma_path)).to_string();
                        if updated != content && Path::new(&p).exists() {
                            let _ = fs::write(&p, updated);
                            logger().log(&format!("Configuracion actualizada: {}", fname), self.name);
                        }
                    }
                }
            }
        }
    }
}

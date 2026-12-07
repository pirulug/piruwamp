use std::fs;
use std::path::PathBuf;
use crate::core::config::config;
use crate::core::logger::logger;
use crate::managers::hosts::HostsManager;

pub struct VHostManager;

impl VHostManager {
    pub fn get_sites_enabled_dir() -> PathBuf {
        let dir = config().wamp_root.join("etc").join("apache2").join("sites-enabled");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn ssl_certs() -> Option<(String, String)> {
        let ssl_dir = config().wamp_root.join("etc").join("ssl");
        let crt = ssl_dir.join("piruwamp.crt");
        let key = ssl_dir.join("piruwamp.key");
        if crt.exists() && key.exists() {
            Some((
                crt.to_string_lossy().replace('\\', "/"),
                key.to_string_lossy().replace('\\', "/"),
            ))
        } else {
            None
        }
    }

    pub fn generate_vhost_config(project_name: &str) -> String {
        let mut path = config().www_path().join(project_name);
        let sub = config().get_project_docroot(project_name);
        if !sub.is_empty() {
            for part in sub.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".") {
                path = path.join(part);
            }
        }
        let project_dir = path.to_string_lossy().replace('\\', "/");

        let port = config().apache_port();
        let mut vhost = format!(
            "<VirtualHost *:{}>\n    \
             DocumentRoot \"{}\"\n    \
             ServerName {}.test\n    \
             ServerAlias *.{}.test\n    \
             <Directory \"{}\">\n        \
                 AllowOverride All\n        \
                 Require all granted\n    \
             </Directory>\n\
             </VirtualHost>\n",
            port, project_dir, project_name, project_name, project_dir
        );

        if let Some((crt, key)) = Self::ssl_certs() {
            vhost.push_str(&format!(
                "\n<VirtualHost *:443>\n    \
                 DocumentRoot \"{}\"\n    \
                 ServerName {}.test\n    \
                 ServerAlias *.{}.test\n    \
                 SSLEngine on\n    \
                 SSLCertificateFile \"{}\"\n    \
                 SSLCertificateKeyFile \"{}\"\n    \
                 <Directory \"{}\">\n        \
                     AllowOverride All\n        \
                     Require all granted\n    \
                 </Directory>\n\
                 </VirtualHost>\n",
                project_dir, project_name, project_name, crt, key, project_dir
            ));
        }

        vhost
    }

    pub fn sync_sites() {
        Self::sync_sites_with_hosts(true);
    }

    pub fn sync_sites_no_uac() {
        Self::sync_sites_with_hosts(false);
    }

    pub fn sync_sites_with_hosts(allow_uac: bool) {
        let sites_dir = Self::get_sites_enabled_dir();
        let www_path = config().www_path();
        let formatted_www = www_path.to_string_lossy().replace('\\', "/");

        let default_conf = sites_dir.join("00-default.conf");
        let port = config().apache_port();
        let mut default_vhost = format!(
            "<VirtualHost *:{}>\n    \
             ServerName localhost\n    \
             ServerAlias 127.0.0.1\n    \
             DocumentRoot \"{}\"\n    \
             <Directory \"{}/\">\n        \
                 Options Indexes FollowSymLinks MultiViews\n        \
                 AllowOverride All\n        \
                 Require all granted\n    \
             </Directory>\n\
             </VirtualHost>\n",
            port, formatted_www, formatted_www
        );
        if let Some((crt, key)) = Self::ssl_certs() {
            default_vhost.push_str(&format!(
                "\n<VirtualHost *:443>\n    \
                 ServerName localhost\n    \
                 ServerAlias 127.0.0.1\n    \
                 DocumentRoot \"{}\"\n    \
                 SSLEngine on\n    \
                 SSLCertificateFile \"{}\"\n    \
                 SSLCertificateKeyFile \"{}\"\n    \
                 <Directory \"{}/\">\n        \
                     Options Indexes FollowSymLinks MultiViews\n        \
                     AllowOverride All\n        \
                     Require all granted\n    \
                 </Directory>\n\
                 </VirtualHost>\n",
                formatted_www, crt, key, formatted_www
            ));
        }

        if let Err(e) = fs::write(&default_conf, default_vhost) {
            logger().log(&format!("Error actualizando 00-default.conf: {}", e), "Sites");
        }

        let old_dashboard = sites_dir.join("00-piruwam.localhost.conf");
        if old_dashboard.exists() {
            let _ = fs::remove_file(old_dashboard);
        }

        let mut current_projects = Vec::new();
        if let Ok(entries) = fs::read_dir(&www_path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        current_projects.push(name.to_string());
                    }
                }
            }
        }

        for proj in &current_projects {
            let conf_path = sites_dir.join(format!("auto.{}.test.conf", proj));
            let content = Self::generate_vhost_config(proj);
            let _ = fs::write(&conf_path, content);
        }

        if let Ok(entries) = fs::read_dir(&sites_dir) {
            for entry in entries.flatten() {
                let file_name = entry.file_name().to_string_lossy().to_string();
                if file_name.starts_with("auto.") && file_name.ends_with(".test.conf") {
                    let proj = file_name
                        .trim_start_matches("auto.")
                        .trim_end_matches(".test.conf")
                        .to_string();
                    if !current_projects.contains(&proj) {
                        let _ = fs::remove_file(entry.path());
                        logger().log(&format!("Eliminado vhost huerfano: {}", file_name), "Sites");
                    }
                }
            }
        }

        let _ = HostsManager::sync_hosts(&current_projects, allow_uac);
    }

    pub fn validate_project_name(project_name: &str) -> Result<String, String> {
        let clean = project_name.trim();
        if clean.is_empty() {
            return Err("El nombre del proyecto no puede estar vacio".to_string());
        }
        if !clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(
                "El nombre solo puede contener letras, numeros, guiones (-) y guiones bajos (_)"
                    .to_string(),
            );
        }
        Ok(clean.to_string())
    }

    pub fn create_project(project_name: &str) -> Result<(), String> {
        let clean = Self::validate_project_name(project_name)?;
        let proj_dir = config().www_path().join(&clean);
        if proj_dir.exists() {
            return Err(format!("El proyecto '{}' ya existe", clean));
        }

        fs::create_dir_all(&proj_dir).map_err(|e| format!("Error creando carpeta: {}", e))?;
        let index_file = proj_dir.join("index.php");
        let index_content = format!(
            "<?php\necho \"Hello word desde {}\";\n",
            clean
        );
        fs::write(&index_file, index_content).map_err(|e| format!("Error creando index.php: {}", e))?;

        Self::sync_sites();
        logger().log(&format!("Proyecto '{}' creado correctamente", clean), "Projects");
        Ok(())
    }

    pub fn delete_project(project_name: &str) -> Result<(), String> {
        let clean = Self::validate_project_name(project_name)?;
        let proj_dir = config().www_path().join(&clean);
        if !proj_dir.exists() {
            return Err(format!("El proyecto '{}' no existe", clean));
        }
        fs::remove_dir_all(&proj_dir).map_err(|e| format!("Error eliminando carpeta: {}", e))?;
        config().set_project_docroot(&clean, "");
        Self::sync_sites();
        logger().log(&format!("Proyecto '{}' eliminado", clean), "Projects");
        Ok(())
    }

    pub fn list_projects() -> Vec<String> {
        let mut projects = Vec::new();
        let www = config().www_path();
        if let Ok(entries) = fs::read_dir(www) {
            for entry in entries.flatten() {
                if entry.path().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        projects.push(name.to_string());
                    }
                }
            }
        }
        projects.sort();
        projects
    }
}

#[cfg(test)]
mod tests {
    use super::VHostManager;

    #[test]
    fn test_validate_project_name() {
        assert_eq!(
            VHostManager::validate_project_name("  mi_web-1 ").unwrap(),
            "mi_web-1"
        );
        assert!(VHostManager::validate_project_name("").is_err());
        assert!(VHostManager::validate_project_name("mi web").is_err());
        assert!(VHostManager::validate_project_name("mi/web").is_err());
    }

    #[test]
    fn test_generate_vhost_config() {
        let cfg = VHostManager::generate_vhost_config("demo");
        assert!(cfg.contains("ServerName demo.test"));
        assert!(cfg.contains("ServerAlias *.demo.test"));
    }
}

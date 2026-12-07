use std::fs;
use std::io::ErrorKind;
use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{is_admin, run_self_elevated_sync};

pub struct HostsManager;

impl HostsManager {
    pub fn sync_hosts(projects: &[String], allow_uac: bool) -> Result<bool, String> {
        let hosts_path = config().hosts_file();
        if !hosts_path.exists() {
            let msg = format!("Archivo hosts no encontrado en {}", hosts_path.display());
            logger().log(&msg, "Error");
            return Err(msg);
        }

        let content = fs::read_to_string(&hosts_path)
            .map_err(|e| format!("Error leyendo archivo hosts: {}", e))?;

        let mut desired_entries: Vec<String> = projects
            .iter()
            .map(|p| format!("127.0.0.1    {}.test", p))
            .collect();
        desired_entries.sort();
        desired_entries.dedup();

        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        let mut start_idx = None;
        let mut end_idx = None;

        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim();
            if trimmed == "# Start PiruWamp" {
                start_idx = Some(i);
            } else if trimmed == "# End PiruWamp" {
                end_idx = Some(i);
            }
        }

        let current_block: Vec<String> = match (start_idx, end_idx) {
            (Some(s), Some(e)) if s < e => lines[s + 1..e]
                .iter()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect(),
            _ => Vec::new(),
        };

        if current_block == desired_entries {
            return Ok(false);
        }

        match (start_idx, end_idx) {
            (Some(s), Some(e)) if s < e => {
                lines.splice(s + 1..e, desired_entries.clone());
            }
            _ => {
                if !desired_entries.is_empty() {
                    if !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                        lines.push(String::new());
                    }
                    lines.push("# Start PiruWamp".to_string());
                    lines.extend(desired_entries.clone());
                    lines.push("# End PiruWamp".to_string());
                }
            }
        }

        let mut new_content = lines.join("\n");
        new_content.push('\n');

        match fs::write(&hosts_path, &new_content) {
            Ok(_) => {
                logger().log(
                    &format!("Archivo hosts sincronizado ({} dominios .test)", desired_entries.len()),
                    "Hosts",
                );
                Ok(true)
            }
            Err(e) if e.kind() == ErrorKind::PermissionDenied && allow_uac && !is_admin() => {
                logger().log("Solicitando permisos de administrador para actualizar hosts...", "Hosts");
                if run_self_elevated_sync("--sync-hosts") {
                    logger().log("Archivo hosts actualizado con elevacion UAC", "Hosts");
                    Ok(true)
                } else {
                    let msg = "No se otorgaron permisos para actualizar el archivo hosts.".to_string();
                    logger().log(&msg, "Hosts");
                    Err(msg)
                }
            }
            Err(e) => {
                let msg = format!("Error escribiendo archivo hosts: {}", e);
                logger().log(&msg, "Hosts");
                Err(msg)
            }
        }
    }
}

use std::fs;
use crate::core::config::config;
use crate::core::logger::logger;

pub struct HostsManager;

impl HostsManager {
    pub fn add_to_hosts(project_name: &str) {
        let entry = format!("127.0.0.1    {}.test", project_name);
        let hosts_path = config().hosts_file();

        if !hosts_path.exists() {
            logger().log(&format!("Archivo hosts no encontrado en {}", hosts_path.display()), "Error");
            return;
        }

        let content = match fs::read_to_string(&hosts_path) {
            Ok(c) => c,
            Err(e) => {
                logger().log(&format!("Error leyendo archivo hosts: {}", e), "Hosts");
                return;
            }
        };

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

        let domain = format!("{}.test", project_name);
        match (start_idx, end_idx) {
            (Some(s), Some(e)) if s < e => {
                let exists = lines[s + 1..e].iter().any(|l| l.contains(&domain));
                if !exists {
                    lines.insert(e, entry);
                }
            }
            _ => {
                lines.push(String::new());
                lines.push("# Start PiruWamp".to_string());
                lines.push(entry);
                lines.push("# End PiruWamp".to_string());
            }
        }

        let mut new_content = lines.join("\n");
        new_content.push('\n');
        if let Err(e) = fs::write(&hosts_path, new_content) {
            logger().log(&format!("Error agregando {}.test a hosts: {}", project_name, e), "Hosts");
        } else {
            logger().log(&format!("Agregado {}.test a hosts", project_name), "Hosts");
        }
    }

    pub fn remove_from_hosts(project_name: &str) {
        let hosts_path = config().hosts_file();
        if !hosts_path.exists() {
            return;
        }

        let content = match fs::read_to_string(&hosts_path) {
            Ok(c) => c,
            Err(_) => return,
        };

        let domain = format!("{}.test", project_name);
        let mut inside_block = false;
        let mut new_lines = Vec::new();

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed == "# Start PiruWamp" {
                inside_block = true;
                new_lines.push(line.to_string());
                continue;
            }
            if trimmed == "# End PiruWamp" {
                inside_block = false;
                new_lines.push(line.to_string());
                continue;
            }
            if inside_block && line.contains(&domain) {
                logger().log(&format!("Eliminado {}.test de hosts", project_name), "Hosts");
                continue;
            }
            new_lines.push(line.to_string());
        }

        let mut new_content = new_lines.join("\n");
        new_content.push('\n');
        let _ = fs::write(&hosts_path, new_content);
    }
}

use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::thread;
use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{is_port_in_use, silent_command};

pub struct MailpitService {
    name: &'static str,
    process: Mutex<Option<Child>>,
}

impl MailpitService {
    pub fn new() -> Self {
        Self {
            name: "Mailpit",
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
            .args(["/FI", "IMAGENAME eq mailpit.exe", "/NH"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            return text.contains("mailpit.exe");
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
                "Detectado proceso mailpit.exe huerfano en ejecucion. Cerrando para arranque limpio...",
                self.name,
            );
            self.stop();
        }

        if has_child {
            return true;
        }

        let smtp_port = config().mailpit_smtp_port();
        let ui_port = config().mailpit_ui_port();

        if is_port_in_use(smtp_port) {
            logger().log(
                &format!("Error: El puerto SMTP {} ya esta en uso.", smtp_port),
                self.name,
            );
            return false;
        }
        if is_port_in_use(ui_port) {
            logger().log(
                &format!("Error: El puerto web {} de Mailpit ya esta en uso.", ui_port),
                self.name,
            );
            return false;
        }

        let exe_path = match config().mailpit_exe() {
            Some(p) if p.exists() => p,
            _ => {
                logger().log("Mailpit no esta instalado. Descargalo desde el menu Mailpit.", self.name);
                return false;
            }
        };

        let db_dir = config().data_path();
        let _ = fs::create_dir_all(&db_dir);
        let db_file = db_dir.join("mailpit.db");

        let mut cmd = silent_command(&exe_path);
        cmd.args([
            "--smtp",
            &format!("127.0.0.1:{}", smtp_port),
            "--listen",
            &format!("127.0.0.1:{}", ui_port),
            "--database",
            &db_file.to_string_lossy(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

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
                logger().log(
                    &format!("Iniciado (SMTP 127.0.0.1:{}, Web http://127.0.0.1:{})", smtp_port, ui_port),
                    self.name,
                );
                true
            }
            Err(e) => {
                logger().log(&format!("Error al iniciar Mailpit: {}", e), self.name);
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
            .args(["/F", "/IM", "mailpit.exe", "/T"])
            .output();

        logger().log("Detenido", self.name);
        true
    }
}

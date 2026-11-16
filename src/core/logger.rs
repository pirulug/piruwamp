use chrono::Local;
use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

pub struct Logger {
    queue: Mutex<VecDeque<String>>,
    history: Mutex<Vec<String>>,
    log_file: PathBuf,
}

impl Logger {
    fn new() -> Self {
        let base_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| {
                let exe_dir = exe.parent()?.to_path_buf();
                if let Some(target_dir) = exe_dir.parent() {
                    if target_dir.file_name().and_then(|n| n.to_str()) == Some("target") {
                        if let Some(project_dir) = target_dir.parent() {
                            if project_dir.join("Cargo.toml").exists() {
                                return Some(project_dir.to_path_buf());
                            }
                        }
                    }
                }
                Some(exe_dir)
            })
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        Self {
            queue: Mutex::new(VecDeque::new()),
            history: Mutex::new(Vec::new()),
            log_file: base_dir.join("crash.log"),
        }
    }

    pub fn log(&self, message: &str, service: &str) {
        let now_str = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let formatted_ui = format!("[{}] {}", service, message);
        let formatted_file = format!("[{}] [{}] {}\n", now_str, service, message);

        if let Ok(mut q) = self.queue.lock() {
            q.push_back(formatted_ui.clone());
        }
        if let Ok(mut h) = self.history.lock() {
            h.push(formatted_ui.clone());
            if h.len() > 2000 {
                let drain_count = h.len() - 2000;
                h.drain(0..drain_count);
            }
        }
        println!("{}", formatted_ui);

        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log_file)
        {
            let _ = file.write_all(formatted_file.as_bytes());
        }
    }

    pub fn get_messages(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(mut q) = self.queue.lock() {
            while let Some(msg) = q.pop_front() {
                out.push(msg);
            }
        }
        out
    }

    pub fn get_history(&self) -> Vec<String> {
        self.history
            .lock()
            .map(|h| h.clone())
            .unwrap_or_default()
    }
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

pub fn logger() -> &'static Logger {
    LOGGER.get_or_init(Logger::new)
}

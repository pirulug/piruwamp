use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::is_port_in_use;

const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct RedisService {
    name: &'static str,
    child: Mutex<Option<Child>>,
}

impl RedisService {
    pub fn new() -> Self {
        Self {
            name: "Redis",
            child: Mutex::new(None),
        }
    }

    pub fn is_running(&self) -> bool {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(ch) = guard.as_mut() {
                if matches!(ch.try_wait(), Ok(None)) {
                    return true;
                }
                *guard = None;
            }
        }
        let port = config().redis_port();
        if !is_port_in_use(port) {
            return false;
        }
        let out = Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq redis-server.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains("redis-server.exe"),
            Err(_) => false,
        }
    }

    pub fn start(&self) -> bool {
        if self.is_running() {
            return true;
        }
        let Some(exe) = config().redis_exe() else {
            logger().log("Redis no esta instalado", self.name);
            return false;
        };
        let port = config().redis_port();
        if is_port_in_use(port) {
            logger().log(&format!("Conflicto de puerto: {} ya esta en uso", port), self.name);
            return false;
        }

        let data_dir = config().redis_data_path();
        let res = Command::new(&exe)
            .args([
                "--port",
                &port.to_string(),
                "--bind",
                "127.0.0.1",
                "--dir",
                &data_dir.to_string_lossy(),
                "--save",
                "60",
                "1",
            ])
            .current_dir(exe.parent().unwrap_or(&data_dir))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();

        match res {
            Ok(ch) => {
                if let Ok(mut guard) = self.child.lock() {
                    *guard = Some(ch);
                }
                logger().log(&format!("Redis iniciado en 127.0.0.1:{}", port), self.name);
                true
            }
            Err(e) => {
                logger().log(&format!("Error iniciando Redis: {}", e), self.name);
                false
            }
        }
    }

    pub fn stop(&self) {
        if let Some(dir) = config().redis_path() {
            let cli = dir.join("redis-cli.exe");
            if cli.exists() {
                let _ = Command::new(&cli)
                    .args(["-p", &config().redis_port().to_string(), "shutdown", "nosave"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .output();
            }
        }
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut ch) = guard.take() {
                let _ = ch.kill();
                let _ = ch.wait();
            }
        }
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "redis-server.exe"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        logger().log("Redis detenido", self.name);
    }
}

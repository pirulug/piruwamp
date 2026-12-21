use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::is_port_in_use;

const CREATE_NO_WINDOW: u32 = 0x08000000;

pub struct PostgreSQLService {
    name: &'static str,
}

impl PostgreSQLService {
    pub fn new() -> Self {
        Self { name: "PostgreSQL" }
    }

    pub fn is_running(&self) -> bool {
        let port = config().postgresql_port();
        if !is_port_in_use(port) {
            return false;
        }
        let pid_file = config().postgresql_data_path().join("postmaster.pid");
        if pid_file.exists() {
            return true;
        }
        let out = Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq postgres.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains("postgres.exe"),
            Err(_) => false,
        }
    }

    fn ensure_initialized(&self, pg_dir: &std::path::Path, data_dir: &std::path::Path) -> bool {
        if data_dir.join("PG_VERSION").exists() {
            return true;
        }
        let initdb = pg_dir.join("bin").join("initdb.exe");
        if !initdb.exists() {
            logger().log("No se encontro initdb.exe en PostgreSQL", self.name);
            return false;
        }
        logger().log(
            "Inicializando cluster de datos PostgreSQL (usuario: postgres, sin contraseña local)...",
            self.name,
        );
        let status = Command::new(&initdb)
            .args([
                "-D",
                &data_dir.to_string_lossy(),
                "-U",
                "postgres",
                "-A",
                "trust",
                "-E",
                "UTF8",
                "--no-locale",
            ])
            .current_dir(pg_dir.join("bin"))
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW)
            .output();

        match status {
            Ok(o) if o.status.success() => {
                logger().log("Cluster PostgreSQL inicializado correctamente", self.name);
                true
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                logger().log(&format!("Error inicializando PostgreSQL: {}", err.trim()), self.name);
                false
            }
            Err(e) => {
                logger().log(&format!("Error ejecutando initdb.exe: {}", e), self.name);
                false
            }
        }
    }

    pub fn start(&self) -> bool {
        if self.is_running() {
            return true;
        }
        let Some(pg_dir) = config().postgresql_path() else {
            logger().log("PostgreSQL no esta instalado", self.name);
            return false;
        };
        let pg_ctl = pg_dir.join("bin").join("pg_ctl.exe");
        if !pg_ctl.exists() {
            logger().log("No se encontro pg_ctl.exe", self.name);
            return false;
        }
        let port = config().postgresql_port();
        if is_port_in_use(port) {
            logger().log(&format!("Conflicto de puerto: {} ya esta en uso", port), self.name);
            return false;
        }

        let data_dir = config().postgresql_data_path();
        if !self.ensure_initialized(&pg_dir, &data_dir) {
            return false;
        }

        let log_file = config().tmp_path().join("postgresql.log");
        let port_opt = format!("-p {}", port);
        // Importante en Windows: usar Stdio::null() para que postgres.exe no herede pipes abiertos
        // y bloquee indefinidamente a pg_ctl.exe. Los logs se escriben en tmp/postgresql.log (-l).
        let res = Command::new(&pg_ctl)
            .args([
                "-D",
                &data_dir.to_string_lossy(),
                "-l",
                &log_file.to_string_lossy(),
                "-o",
                &port_opt,
                "-w",
                "-t",
                "15",
                "start",
            ])
            .current_dir(pg_dir.join("bin"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();

        match res {
            Ok(st) if st.success() => {
                logger().log(
                    &format!("PostgreSQL iniciado en 127.0.0.1:{} (usuario: postgres)", port),
                    self.name,
                );
                true
            }
            Ok(st) => {
                let tail = std::fs::read_to_string(&log_file)
                    .ok()
                    .and_then(|s| s.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.to_string()))
                    .unwrap_or_else(|| format!("codigo de salida {:?}", st.code()));
                logger().log(&format!("Error iniciando PostgreSQL: {}", tail), self.name);
                false
            }
            Err(e) => {
                logger().log(&format!("Error ejecutando pg_ctl.exe: {}", e), self.name);
                false
            }
        }
    }

    pub fn stop(&self) {
        if let Some(pg_dir) = config().postgresql_path() {
            let pg_ctl = pg_dir.join("bin").join("pg_ctl.exe");
            let data_dir = config().postgresql_data_path();
            if pg_ctl.exists() && data_dir.join("postmaster.pid").exists() {
                let _ = Command::new(&pg_ctl)
                    .args(["-D", &data_dir.to_string_lossy(), "-m", "fast", "stop"])
                    .current_dir(pg_dir.join("bin"))
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .output();
            }
        }
        let _ = Command::new("taskkill")
            .args(["/F", "/IM", "postgres.exe"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        logger().log("PostgreSQL detenido", self.name);
    }

    pub fn ensure_adminer_installed() -> Result<std::path::PathBuf, String> {
        let dir = config().wamp_root.join("bin").join("adminer");
        let _ = std::fs::create_dir_all(&dir);
        let index_php = dir.join("index.php");
        if index_php.exists() && std::fs::metadata(&index_php).map(|m| m.len()).unwrap_or(0) > 10_000 {
            return Ok(index_php);
        }

        let url = "https://github.com/vrana/adminer/releases/download/v6.3.3/adminer-6.3.3.php";
        logger().log("Descargando Adminer 6.3.3 (administrador web PostgreSQL/MySQL)...", "PostgreSQL");
        let resp = ureq::get(url)
            .set("User-Agent", "PiruWamp/1.0")
            .call()
            .map_err(|e| format!("No se pudo descargar Adminer: {}", e))?;
        let mut reader = resp.into_reader();
        let mut out = std::fs::File::create(&index_php)
            .map_err(|e| format!("Error creando bin/adminer/index.php: {}", e))?;
        std::io::copy(&mut reader, &mut out)
            .map_err(|e| format!("Error guardando Adminer: {}", e))?;
        logger().log("Adminer 6.3.3 instalado en bin/adminer/index.php", "PostgreSQL");
        Ok(index_php)
    }
}

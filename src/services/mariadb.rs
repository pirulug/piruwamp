use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{is_port_in_use, silent_command};

pub struct MariaDBService {
    name: &'static str,
    process: Mutex<Option<Child>>,
}

impl MariaDBService {
    pub fn new() -> Self {
        Self {
            name: "MariaDB",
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
            .args(["/FI", "IMAGENAME eq mysqld.exe", "/NH"])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            return text.contains("mysqld.exe");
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
                "Detectado proceso mysqld.exe huerfano en ejecucion. Cerrando para arranque limpio...",
                self.name,
            );
            self.stop();
            thread::sleep(Duration::from_millis(500));
        }

        if has_child {
            return true;
        }

        let db_port = config().mariadb_port();
        if is_port_in_use(db_port) {
            logger().log(
                &format!(
                    "Error: El puerto {} ya esta en uso por otro programa. Deten ese servicio antes de iniciar MariaDB.",
                    db_port
                ),
                self.name,
            );
            return false;
        }

        self.update_config();

        let exe_path = match config().mariadb_exe() {
            Some(p) if p.exists() => p,
            _ => {
                logger().log("No se encontro el ejecutable mysqld.exe de MariaDB", self.name);
                return false;
            }
        };

        let my_ini = config().wamp_root.join("etc").join("mariadb").join("my.ini");
        let mariadb_dir = config().mariadb_path().unwrap_or_else(|| config().bin_mariadb_path());

        let mut cmd = silent_command(&exe_path);
        cmd.arg(format!("--defaults-file={}", my_ini.display()))
            .current_dir(&mariadb_dir)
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
                logger().log("Iniciado", self.name);
                true
            }
            Err(e) => {
                logger().log(&format!("Error al iniciar MariaDB: {}", e), self.name);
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
            .args(["/F", "/IM", "mysqld.exe", "/T"])
            .output();

        logger().log("Detenido", self.name);
        true
    }

    pub fn update_config(&self) {
        let mariadb_dir = match config().mariadb_path() {
            Some(p) if p.exists() => p,
            _ => return,
        };

        let my_ini_path = config().wamp_root.join("etc").join("mariadb").join("my.ini");
        if let Some(parent) = my_ini_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let datadir = config().data_path();
        let tmpdir = config().tmp_path();
        let _ = fs::create_dir_all(&datadir);
        let _ = fs::create_dir_all(&tmpdir);

        let tc_log = datadir.join("tc.log");
        if tc_log.exists() && fs::remove_file(&tc_log).is_ok() {
            logger().log("Archivo tc.log residual eliminado para arranque limpio", self.name);
        }

        let mysql_sys_dir = datadir.join("mysql");
        if !mysql_sys_dir.exists() {
            logger().log("Inicializando base de datos...", self.name);
            let datadir_unix = datadir.to_string_lossy().replace('\\', "/");
            let install_db_exe = mariadb_dir.join("bin").join("mysql_install_db.exe");
            if install_db_exe.exists() {
                let _ = silent_command(&install_db_exe)
                    .arg(format!("--datadir={}", datadir_unix))
                    .output();
                logger().log("Base de datos inicializada (mysql_install_db)", self.name);
            } else if let Some(mysqld_exe) = config().mariadb_exe() {
                let _ = silent_command(&mysqld_exe)
                    .args(["--initialize-insecure", &format!("--datadir={}", datadir_unix)])
                    .output();
                logger().log("Base de datos inicializada sin contrasena de root", self.name);
            }
        }

        let formatted_base = mariadb_dir.to_string_lossy().replace('\\', "/");
        let formatted_data = datadir.to_string_lossy().replace('\\', "/");
        let formatted_tmp = tmpdir.to_string_lossy().replace('\\', "/");

        let db_port = config().mariadb_port();
        let my_ini_content = format!(
            "[mysqld]\n\
             # Puerto\n\
             port={}\n\n\
             # Carpeta base y de datos dinamicas\n\
             basedir={}\n\
             datadir={}\n\
             tmpdir={}\n\n\
             # Optimizacion de Red y Conexiones\n\
             skip-name-resolve\n\
             bind-address=0.0.0.0\n\
             max_connections=150\n\
             table_open_cache=2000\n\n\
             # Motor InnoDB\n\
             innodb_buffer_pool_size=1G\n\
             innodb_log_file_size=128M\n\
             innodb_log_buffer_size=32M\n\
             innodb_flush_log_at_trx_commit=2\n\
             innodb_read_io_threads=8\n\
             innodb_write_io_threads=8\n\
             innodb_file_per_table=1\n\n\
             # Registro de consultas lentas para monitoreo\n\
             slow_query_log=1\n\
             slow_query_log_file={}/mariadb_slow.log\n\
             long_query_time=0.05\n\n\
             [client]\n\
             port={}\n",
            db_port, formatted_base, formatted_data, formatted_tmp, formatted_tmp, db_port
        );

        match fs::write(&my_ini_path, my_ini_content) {
            Ok(_) => logger().log("my.ini actualizado con rutas dinamicas y optimizaciones", self.name),
            Err(e) => logger().log(&format!("Error actualizando my.ini: {}", e), self.name),
        }
    }

    pub fn create_database(&self, db_name: &str) -> Result<(), String> {
        let clean = db_name.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("Nombre de base de datos invalido".to_string());
        }

        let mariadb_dir = config()
            .mariadb_path()
            .ok_or_else(|| "MariaDB no esta configurado".to_string())?;
        let bin_dir = mariadb_dir.join("bin");
        let client_exe = ["mariadb.exe", "mysql.exe"]
            .into_iter()
            .map(|name| bin_dir.join(name))
            .find(|p| p.exists())
            .ok_or_else(|| "No se encontro mariadb.exe ni mysql.exe en bin/".to_string())?;

        let db_port = config().mariadb_port();
        let port_str = db_port.to_string();
        if !self.is_running() {
            if is_port_in_use(db_port) {
                return Err(format!(
                    "El puerto {} ya esta en uso por otro programa. No se pudo iniciar MariaDB.",
                    db_port
                ));
            }
            if !self.start() {
                return Err("No se pudo iniciar MariaDB para crear la base de datos.".to_string());
            }
            let mut ready = false;
            for _ in 0..20 {
                if std::net::TcpStream::connect(("127.0.0.1", db_port)).is_ok() {
                    ready = true;
                    break;
                }
                thread::sleep(Duration::from_millis(250));
            }
            if !ready {
                return Err(format!(
                    "MariaDB tardo demasiado en aceptar conexiones en el puerto {}.",
                    db_port
                ));
            }
        }

        let sql = format!(
            "CREATE DATABASE IF NOT EXISTS `{}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;",
            clean
        );

        let output = silent_command(&client_exe)
            .args(["-h", "127.0.0.1", "-P", &port_str, "-u", "root", "-e", &sql])
            .output()
            .map_err(|e| format!("Error ejecutando cliente MariaDB: {}", e))?;

        if output.status.success() {
            logger().log(
                &format!("Base de datos '{}' creada correctamente", clean),
                self.name,
            );
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let msg = if err.is_empty() {
                format!("No se pudo crear la base de datos '{}'", clean)
            } else {
                format!("Error creando base de datos '{}': {}", clean, err)
            };
            logger().log(&msg, self.name);
            Err(msg)
        }
    }

    pub fn drop_database(&self, db_name: &str) -> Result<(), String> {
        let clean = db_name.trim();
        if clean.is_empty()
            || matches!(
                clean.to_lowercase().as_str(),
                "mysql" | "sys" | "information_schema" | "performance_schema"
            )
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("Nombre de base de datos no permitido".to_string());
        }

        let client_exe = self.find_client_exe()?;
        self.ensure_running_for_client()?;

        let port_str = config().mariadb_port().to_string();
        let sql = format!("DROP DATABASE IF EXISTS `{}`;", clean);
        let output = silent_command(&client_exe)
            .args(["-h", "127.0.0.1", "-P", &port_str, "-u", "root", "-e", &sql])
            .output()
            .map_err(|e| format!("Error ejecutando cliente MariaDB: {}", e))?;

        if output.status.success() {
            logger().log(&format!("Base de datos '{}' eliminada", clean), self.name);
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if err.is_empty() {
                format!("No se pudo eliminar la base de datos '{}'", clean)
            } else {
                err
            })
        }
    }

    pub fn export_database(&self, db_name: &str, dest_sql: &std::path::Path) -> Result<(), String> {
        let clean = db_name.trim();
        if clean.is_empty()
            || !clean
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("Nombre de base de datos invalido".to_string());
        }

        let mariadb_dir = config()
            .mariadb_path()
            .ok_or_else(|| "MariaDB no esta configurado".to_string())?;
        let bin_dir = mariadb_dir.join("bin");
        let dump_exe = ["mariadb-dump.exe", "mysqldump.exe"]
            .into_iter()
            .map(|name| bin_dir.join(name))
            .find(|p| p.exists())
            .ok_or_else(|| "No se encontro mariadb-dump.exe ni mysqldump.exe en bin/".to_string())?;

        self.ensure_running_for_client()?;

        if let Some(parent) = dest_sql.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let port_str = config().mariadb_port().to_string();
        let output = silent_command(&dump_exe)
            .args([
                "-h",
                "127.0.0.1",
                "-P",
                &port_str,
                "-u",
                "root",
                "--routines",
                "--triggers",
                clean,
            ])
            .output()
            .map_err(|e| format!("Error ejecutando dump: {}", e))?;

        if output.status.success() {
            fs::write(dest_sql, &output.stdout)
                .map_err(|e| format!("Error guardando backup SQL: {}", e))?;
            logger().log(
                &format!("Backup de '{}' exportado en {}", clean, dest_sql.display()),
                self.name,
            );
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if err.is_empty() {
                format!("Error exportando la base de datos '{}'", clean)
            } else {
                err
            })
        }
    }

    pub fn import_database(&self, db_name: &str, src_sql: &std::path::Path) -> Result<(), String> {
        if !src_sql.exists() {
            return Err(format!("No existe el archivo SQL: {}", src_sql.display()));
        }
        self.create_database(db_name)?;
        let client_exe = self.find_client_exe()?;
        let file = fs::File::open(src_sql)
            .map_err(|e| format!("No se pudo abrir {}: {}", src_sql.display(), e))?;

        let port_str = config().mariadb_port().to_string();
        let output = silent_command(&client_exe)
            .args(["-h", "127.0.0.1", "-P", &port_str, "-u", "root", db_name.trim()])
            .stdin(Stdio::from(file))
            .output()
            .map_err(|e| format!("Error importando SQL: {}", e))?;

        if output.status.success() {
            logger().log(
                &format!("SQL importado en '{}' desde {}", db_name.trim(), src_sql.display()),
                self.name,
            );
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(if err.is_empty() {
                "Error importando archivo SQL".to_string()
            } else {
                err
            })
        }
    }

    fn find_client_exe(&self) -> Result<std::path::PathBuf, String> {
        let mariadb_dir = config()
            .mariadb_path()
            .ok_or_else(|| "MariaDB no esta configurado".to_string())?;
        let bin_dir = mariadb_dir.join("bin");
        ["mariadb.exe", "mysql.exe"]
            .into_iter()
            .map(|name| bin_dir.join(name))
            .find(|p| p.exists())
            .ok_or_else(|| "No se encontro mariadb.exe ni mysql.exe en bin/".to_string())
    }

    fn ensure_running_for_client(&self) -> Result<(), String> {
        let db_port = config().mariadb_port();
        if !self.is_running() {
            if is_port_in_use(db_port) {
                return Err(format!(
                    "El puerto {} ya esta en uso por otro programa. No se pudo iniciar MariaDB.",
                    db_port
                ));
            }
            if !self.start() {
                return Err("No se pudo iniciar MariaDB.".to_string());
            }
            for _ in 0..20 {
                if std::net::TcpStream::connect(("127.0.0.1", db_port)).is_ok() {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(250));
            }
            return Err(format!(
                "MariaDB tardo demasiado en aceptar conexiones en el puerto {}.",
                db_port
            ));
        }
        Ok(())
    }
}

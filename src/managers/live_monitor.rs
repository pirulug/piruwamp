use chrono::Local;
use regex::Regex;
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use crate::core::config::config;
use crate::core::logger::logger;

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct MonitorEvent {
    pub id: u64,
    pub event_type: String,
    pub time: String,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub badge_color: String,
    pub details: String,
}

pub struct LiveMonitorService {
    events: Mutex<VecDeque<MonitorEvent>>,
    counter: Mutex<u64>,
    running: Arc<AtomicBool>,
}

impl LiveMonitorService {
    fn new() -> Self {
        Self {
            events: Mutex::new(VecDeque::with_capacity(1000)),
            counter: Mutex::new(0),
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn start(&self) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.start_dump_server();
        self.start_file_watchers();
        logger().log("Servicio de monitoreo en vivo (Insights) iniciado", "Monitor");
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn stop(&self) {
        if self.running.swap(false, Ordering::SeqCst) {
            logger().log("Servicio de monitoreo en vivo detenido", "Monitor");
        }
    }

    pub fn clear(&self) {
        if let Ok(mut guard) = self.events.lock() {
            guard.clear();
        }
    }

    pub fn get_events(&self) -> Vec<MonitorEvent> {
        self.events
            .lock()
            .map(|g| g.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn add_event(
        &self,
        event_type: &str,
        title: &str,
        subtitle: &str,
        badge: &str,
        badge_color: &str,
        details: &str,
    ) {
        let id = if let Ok(mut c) = self.counter.lock() {
            *c += 1;
            *c
        } else {
            0
        };
        let event_time = Local::now().format("%H:%M:%S").to_string();
        let evt = MonitorEvent {
            id,
            event_type: event_type.to_string(),
            time: event_time,
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            badge: badge.to_string(),
            badge_color: badge_color.to_string(),
            details: if details.is_empty() {
                title.to_string()
            } else {
                details.to_string()
            },
        };

        if let Ok(mut guard) = self.events.lock() {
            if guard.len() >= 1000 {
                guard.pop_front();
            }
            guard.push_back(evt);
        }
    }

    fn start_dump_server(&self) {
        let running = self.running.clone();
        thread::spawn(move || {
            let listener = match TcpListener::bind("127.0.0.1:9912") {
                Ok(l) => l,
                Err(e) => {
                    logger().log(&format!("Error iniciando servidor de dumps (9912): {}", e), "Monitor");
                    return;
                }
            };
            let _ = listener.set_nonblocking(true);

            while running.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut buf = String::new();
                        let _ = stream.read_to_string(&mut buf);
                        let trimmed = buf.trim();
                        if !trimmed.is_empty() {
                            Self::handle_dump_payload(trimmed);
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(150));
                    }
                    Err(_) => {
                        thread::sleep(Duration::from_millis(250));
                    }
                }
            }
        });
    }

    fn handle_dump_payload(raw: &str) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(raw) {
            let file = val.get("file").and_then(|v| v.as_str()).unwrap_or("unknown");
            let line = val.get("line").and_then(|v| v.as_u64()).unwrap_or(0);
            let data = val
                .get("data")
                .map(|v| serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string()))
                .unwrap_or_else(|| raw.to_string());
            let file_short = PathBuf::from(file)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(file)
                .to_string();

            live_monitor().add_event(
                "DUMP",
                &format!("dd/dump en {}:{}", file_short, line),
                file,
                "DUMP",
                "#6F42C1",
                &data,
            );
        } else {
            live_monitor().add_event("DUMP", "Dump recibido", "", "DUMP", "#6F42C1", raw);
        }
    }

    fn start_file_watchers(&self) {
        let running = self.running.clone();
        thread::spawn(move || {
            let mut offsets: HashMap<PathBuf, u64> = HashMap::new();
            let re_http = Regex::new(r#""([A-Z]+)\s+([^"\s]+)\s+HTTP/[^"]*"\s+(\d{3})"#).unwrap();

            while running.load(Ordering::SeqCst) {
                let mut watch_files: Vec<(&'static str, PathBuf)> = Vec::new();
                if let Some(apache_dir) = config().apache_path() {
                    watch_files.push(("HTTP", apache_dir.join("logs").join("access.log")));
                    watch_files.push(("APACHE_ERR", apache_dir.join("logs").join("error.log")));
                }
                watch_files.push(("PHP_ERR", config().tmp_path().join("php_errors.log")));
                watch_files.push(("QUERY", config().tmp_path().join("mariadb_slow.log")));

                for (kind, path) in watch_files {
                    if !path.exists() {
                        continue;
                    }
                    let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                    let entry = offsets.entry(path.clone()).or_insert(len);
                    if len < *entry {
                        *entry = 0;
                    }
                    if len > *entry {
                        if let Ok(mut file) = File::open(&path) {
                            if file.seek(SeekFrom::Start(*entry)).is_ok() {
                                let mut delta = String::new();
                                if file.read_to_string(&mut delta).is_ok() {
                                    *entry = len;
                                    for line in delta.lines() {
                                        let l = line.trim();
                                        if l.is_empty() {
                                            continue;
                                        }
                                        Self::process_log_line(kind, l, &re_http);
                                    }
                                }
                            }
                        }
                    }
                }

                thread::sleep(Duration::from_millis(500));
            }
        });
    }

    fn process_log_line(kind: &str, line: &str, re_http: &Regex) {
        match kind {
            "HTTP" => {
                if let Some(cap) = re_http.captures(line) {
                    let method = &cap[1];
                    let path = &cap[2];
                    let status = &cap[3];
                    let color = if status.starts_with('2') || status.starts_with('3') {
                        "#28A745"
                    } else if status.starts_with('4') {
                        "#D39E00"
                    } else {
                        "#DC3545"
                    };
                    live_monitor().add_event(
                        "HTTP",
                        &format!("{} {}", method, path),
                        "Apache HTTP",
                        status,
                        color,
                        line,
                    );
                }
            }
            "PHP_ERR" => {
                live_monitor().add_event("LOG", line, "PHP Error Log", "PHP", "#DC3545", line);
            }
            "APACHE_ERR" => {
                if line.contains("error") || line.contains("warn") || line.contains("crit") {
                    live_monitor().add_event("LOG", line, "Apache Error Log", "APACHE", "#E67E22", line);
                }
            }
            "QUERY" => {
                if !line.starts_with('#') && !line.starts_with("SET ") {
                    live_monitor().add_event("QUERY", line, "MariaDB Slow Query", "SQL", "#0078D7", line);
                }
            }
            _ => {}
        }
    }
}

static LIVE_MONITOR: OnceLock<LiveMonitorService> = OnceLock::new();

pub fn live_monitor() -> &'static LiveMonitorService {
    LIVE_MONITOR.get_or_init(LiveMonitorService::new)
}

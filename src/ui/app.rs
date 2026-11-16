use eframe::egui;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{is_port_in_use, open_path_in_shell, to_wide};
use crate::managers::live_monitor::{live_monitor, MonitorEvent};
use crate::managers::php_manager::PHPManager;
use crate::managers::repositories::{ComponentKind, Repository};
use crate::managers::setup_manager::{ServiceOption, SetupManager};
use crate::managers::vhost::VHostManager;
use crate::services::apache::ApacheService;
use crate::services::mariadb::MariaDBService;
use crate::ui::theme::{
    apply_light_theme, ACCENT_COLOR, ACCENT_SOFT, BG_COLOR, BORDER_COLOR, CONSOLE_BG,
    DANGER_COLOR, DANGER_SOFT, MUTED_TEXT, PANEL_COLOR, SUBTLE_BG, SUCCESS_COLOR, SUCCESS_SOFT,
    TEXT_COLOR, WARNING_COLOR,
};
use crate::ui::tray_icon::{TrayCommand, TrayIconManager};

#[derive(PartialEq, Eq)]
enum MainTab {
    Control,
    Locations,
}

#[derive(Clone)]
struct DownloadState {
    active: bool,
    status: String,
    detail: String,
    progress: u8,
    done: bool,
    success: bool,
}

impl Default for DownloadState {
    fn default() -> Self {
        Self {
            active: false,
            status: String::new(),
            detail: String::new(),
            progress: 0,
            done: false,
            success: false,
        }
    }
}

pub struct PiruWampApp {
    apache: Arc<ApacheService>,
    mariadb: Arc<MariaDBService>,
    apache_running: Arc<AtomicBool>,
    mariadb_running: Arc<AtomicBool>,
    service_busy: Arc<AtomicBool>,
    status_refresh_running: Arc<AtomicBool>,
    pending_alert: Arc<Mutex<Option<(String, String)>>>,
    last_status_check: Instant,

    tray: TrayIconManager,
    tray_rx: Receiver<TrayCommand>,
    tray_notified: bool,
    should_quit: bool,

    active_tab: MainTab,
    logs: Vec<String>,
    projects: Vec<String>,
    www_input: String,
    minimize_to_tray: bool,
    start_minimized: bool,

    // Modales / Ventanas secundarias
    show_setup: bool,
    setup_options: Vec<ServiceOption>,
    setup_selections: BTreeMap<String, String>,
    setup_dl: Arc<Mutex<DownloadState>>,

    repo_modal: Option<ComponentKind>,
    repo_dl: Arc<Mutex<DownloadState>>,
    php_upload_mb: i32,
    php_memory_mb: i32,
    imagick_installed: bool,

    show_extensions: bool,
    ext_filter: String,
    ext_list: Vec<(String, bool)>,

    show_insights: bool,
    insights_filter: String,
    insights_selected: Option<MonitorEvent>,

    show_create_project: bool,
    new_project_name: String,

    show_about: bool,
    alert_modal: Option<(String, String)>,
}

impl PiruWampApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        icon_path: Option<PathBuf>,
        start_minimized: bool,
    ) -> Self {
        apply_light_theme(&cc.egui_ctx);

        let apache = Arc::new(ApacheService::new());
        let mariadb = Arc::new(MariaDBService::new());

        if apache.is_running() {
            logger().log(
                "Detectado proceso huerfano httpd.exe al iniciar. Deteniendo...",
                "Apache",
            );
            apache.stop();
        }
        if mariadb.is_running() {
            logger().log(
                "Detectado proceso huerfano mysqld.exe al iniciar. Deteniendo...",
                "MariaDB",
            );
            mariadb.stop();
        }

        let apache_running = Arc::new(AtomicBool::new(apache.is_running()));
        let mariadb_running = Arc::new(AtomicBool::new(mariadb.is_running()));

        let (tx, rx) = mpsc::channel::<TrayCommand>();
        let mut tray = TrayIconManager::new(
            icon_path,
            tx.clone(),
            cc.egui_ctx.clone(),
            apache_running.clone(),
            mariadb_running.clone(),
        );
        tray.start();

        // Escucha de eventos de instancia unica para restaurar ventana
        let restore_tx = tx;
        let restore_ctx = cc.egui_ctx.clone();
        thread::spawn(move || unsafe {
            let name = to_wide("PiruWampShowWindowEvent");
            let event_handle = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
            if event_handle.is_null() {
                return;
            }
            loop {
                let res = WaitForSingleObject(event_handle, 0xFFFFFFFF);
                if res == 0 {
                    let _ = restore_tx.send(TrayCommand::Show);
                    restore_ctx.request_repaint();
                } else {
                    break;
                }
            }
        });

        let setup_required = SetupManager::is_setup_required();
        let setup_options = if setup_required {
            SetupManager::get_service_options()
        } else {
            Vec::new()
        };
        let mut setup_selections = BTreeMap::new();
        for opt in &setup_options {
            setup_selections.insert(opt.id.to_string(), opt.selected.clone());
        }

        let _ = logger().get_messages();
        let mut app = Self {
            apache,
            mariadb,
            apache_running,
            mariadb_running,
            service_busy: Arc::new(AtomicBool::new(false)),
            status_refresh_running: Arc::new(AtomicBool::new(false)),
            pending_alert: Arc::new(Mutex::new(None)),
            last_status_check: Instant::now(),
            tray,
            tray_rx: rx,
            tray_notified: false,
            should_quit: false,
            active_tab: MainTab::Control,
            logs: logger().get_history(),
            projects: Vec::new(),
            www_input: config().www_path().to_string_lossy().to_string(),
            minimize_to_tray: config().minimize_to_tray(),
            start_minimized: config().start_minimized(),
            show_setup: setup_required,
            setup_options,
            setup_selections,
            setup_dl: Arc::new(Mutex::new(DownloadState::default())),
            repo_modal: None,
            repo_dl: Arc::new(Mutex::new(DownloadState::default())),
            php_upload_mb: 128,
            php_memory_mb: 512,
            imagick_installed: false,
            show_extensions: false,
            ext_filter: String::new(),
            ext_list: Vec::new(),
            show_insights: false,
            insights_filter: "ALL".to_string(),
            insights_selected: None,
            show_create_project: false,
            new_project_name: String::new(),
            show_about: false,
            alert_modal: None,
        };

        if !setup_required {
            app.post_init_setup();
            if start_minimized || config().start_minimized() {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }

        app
    }

    fn post_init_setup(&mut self) {
        PHPManager::update_php_ini();
        self.mariadb.update_config();
        self.apache.update_configs();
        self.apache.ensure_mod_rewrite();
        VHostManager::sync_sites();
        self.projects = VHostManager::list_projects();
        self.refresh_service_flags();
    }

    fn refresh_service_flags(&mut self) {
        self.apache_running.store(self.apache.is_running(), Ordering::SeqCst);
        self.mariadb_running.store(self.mariadb.is_running(), Ordering::SeqCst);
    }

    fn refresh_service_flags_async(&self, ctx: &egui::Context) {
        if self.status_refresh_running.swap(true, Ordering::SeqCst) {
            return;
        }
        let apache = self.apache.clone();
        let mariadb = self.mariadb.clone();
        let ap_flag = self.apache_running.clone();
        let db_flag = self.mariadb_running.clone();
        let running_guard = self.status_refresh_running.clone();
        let ctx = ctx.clone();
        thread::spawn(move || {
            ap_flag.store(apache.is_running(), Ordering::SeqCst);
            db_flag.store(mariadb.is_running(), Ordering::SeqCst);
            running_guard.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    fn run_service_task<F>(&self, ctx: Option<&egui::Context>, task: F)
    where
        F: FnOnce(&ApacheService, &MariaDBService, &Mutex<Option<(String, String)>>) + Send + 'static,
    {
        if self.service_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let apache = self.apache.clone();
        let mariadb = self.mariadb.clone();
        let ap_flag = self.apache_running.clone();
        let db_flag = self.mariadb_running.clone();
        let busy = self.service_busy.clone();
        let alert = self.pending_alert.clone();
        let ctx_opt = ctx.cloned();
        thread::spawn(move || {
            task(&apache, &mariadb, &alert);
            ap_flag.store(apache.is_running(), Ordering::SeqCst);
            db_flag.store(mariadb.is_running(), Ordering::SeqCst);
            busy.store(false, Ordering::SeqCst);
            if let Some(c) = ctx_opt {
                c.request_repaint();
            }
        });
    }

    fn start_apache_with_check(apache: &ApacheService, alert: &Mutex<Option<(String, String)>>) {
        if !apache.is_running() && is_port_in_use(80) {
            let msg = "El puerto 80 ya esta en uso por otro programa. Deten ese servicio antes de iniciar Apache.".to_string();
            logger().log(&msg, "Apache");
            if let Ok(mut g) = alert.lock() {
                *g = Some(("Conflicto de Puerto (80)".to_string(), msg));
            }
            return;
        }
        apache.start();
    }

    fn start_mariadb_with_check(mariadb: &MariaDBService, alert: &Mutex<Option<(String, String)>>) {
        if !mariadb.is_running() && is_port_in_use(3306) {
            let msg = "El puerto 3306 ya esta en uso por otro programa. Deten ese servicio antes de iniciar MariaDB.".to_string();
            logger().log(&msg, "MariaDB");
            if let Ok(mut g) = alert.lock() {
                *g = Some(("Conflicto de Puerto (3306)".to_string(), msg));
            }
            return;
        }
        mariadb.start();
    }

    fn toggle_apache(&mut self, ctx: Option<&egui::Context>) {
        self.run_service_task(ctx, |apache, _mariadb, alert| {
            if apache.is_running() {
                apache.stop();
            } else {
                Self::start_apache_with_check(apache, alert);
            }
        });
    }

    fn restart_apache_if_running(&mut self, ctx: Option<&egui::Context>) {
        if !self.apache_running.load(Ordering::SeqCst) {
            return;
        }
        self.run_service_task(ctx, |apache, _mariadb, _alert| {
            if apache.is_running() {
                apache.restart();
            }
        });
    }

    fn toggle_mariadb(&mut self, ctx: Option<&egui::Context>) {
        self.run_service_task(ctx, |_apache, mariadb, alert| {
            if mariadb.is_running() {
                mariadb.stop();
            } else {
                Self::start_mariadb_with_check(mariadb, alert);
            }
        });
    }

    fn toggle_both(&mut self, ctx: Option<&egui::Context>) {
        self.run_service_task(ctx, |apache, mariadb, alert| {
            if !apache.is_running() && !mariadb.is_running() {
                Self::start_apache_with_check(apache, alert);
                Self::start_mariadb_with_check(mariadb, alert);
            } else {
                apache.stop();
                mariadb.stop();
            }
        });
    }

    fn open_localhost(&mut self) {
        if !self.apache.is_running() {
            if is_port_in_use(80) {
                self.alert_modal = Some((
                    "Conflicto de Puerto (80)".to_string(),
                    "El puerto 80 ya esta en uso por otro programa.".to_string(),
                ));
                return;
            }
            self.apache.start();
            self.refresh_service_flags();
        }
        open_path_in_shell("http://localhost");
    }

    fn open_phpmyadmin(&mut self) {
        if !self.apache.is_running() {
            if is_port_in_use(80) {
                self.alert_modal = Some((
                    "Conflicto de Puerto (80)".to_string(),
                    "El puerto 80 ya esta en uso por otro programa.".to_string(),
                ));
                return;
            }
            self.apache.start();
        }
        if !self.mariadb.is_running() {
            if is_port_in_use(3306) {
                self.alert_modal = Some((
                    "Conflicto de Puerto (3306)".to_string(),
                    "El puerto 3306 ya esta en uso por otro programa.".to_string(),
                ));
                return;
            }
            self.mariadb.start();
        }
        self.refresh_service_flags();
        open_path_in_shell("http://localhost/phpmyadmin");
    }

    fn hide_to_tray(&mut self, ctx: &egui::Context, notify: bool) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        if notify && !self.tray_notified {
            self.tray_notified = true;
            self.tray.show_notification(
                "PiruWamp",
                "PiruWamp sigue ejecutandose en segundo plano en los iconos ocultos.",
            );
        }
    }

    fn show_from_tray(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.refresh_service_flags();
    }

    fn shutdown_services(&mut self) {
        if self.should_quit {
            return;
        }
        logger().log("Cerrando PiruWamp y deteniendo servicios...", "System");
        self.should_quit = true;
        self.tray.stop();
        live_monitor().stop();
        self.apache.stop();
        self.mariadb.stop();
    }

    fn quit_app(&mut self, ctx: &egui::Context) {
        self.shutdown_services();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn open_repo_modal(&mut self, kind: ComponentKind) {
        self.repo_modal = Some(kind);
        if kind == ComponentKind::Php {
            let (up, mem) = PHPManager::get_php_limits();
            self.php_upload_mb = up;
            self.php_memory_mb = mem;
            self.imagick_installed = PHPManager::is_imagick_installed();
        }
    }

    fn open_extensions_modal(&mut self) {
        self.ext_list = PHPManager::get_extensions();
        self.ext_filter.clear();
        self.show_extensions = true;
    }

    fn process_tray_commands(&mut self, ctx: &egui::Context) {
        let mut cmds = Vec::new();
        while let Ok(cmd) = self.tray_rx.try_recv() {
            cmds.push(cmd);
        }
        for cmd in cmds {
            match cmd {
                TrayCommand::Show => self.show_from_tray(ctx),
                TrayCommand::ToggleApache => self.toggle_apache(Some(ctx)),
                TrayCommand::ToggleMariaDb => self.toggle_mariadb(Some(ctx)),
                TrayCommand::OpenLocalhost => self.open_localhost(),
                TrayCommand::OpenPhpMyAdmin => self.open_phpmyadmin(),
                TrayCommand::Exit => self.quit_app(ctx),
            }
        }
    }
}

impl eframe::App for PiruWampApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_tray_commands(ctx);

        // Manejar cierre con la X de la ventana
        if ctx.input(|i| i.viewport().close_requested()) && !self.should_quit {
            if !self.show_setup && config().minimize_to_tray() && self.tray.is_active() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_to_tray(ctx, true);
            } else {
                self.quit_app(ctx);
                return;
            }
        }

        // Actualizar logs y estado periodicamente
        for msg in logger().get_messages() {
            self.logs.push(msg);
            if self.logs.len() > 1000 {
                self.logs.remove(0);
            }
        }
        if let Ok(mut g) = self.pending_alert.lock() {
            if let Some(alert) = g.take() {
                self.alert_modal = Some(alert);
            }
        }
        if self.last_status_check.elapsed() >= Duration::from_secs(2) {
            self.refresh_service_flags_async(ctx);
            self.last_status_check = Instant::now();
        }

        // Verificar si finalizo descarga de Setup
        if self.show_setup {
            let done_ok = {
                let mut dl = self.setup_dl.lock().unwrap();
                if dl.done {
                    let ok = dl.success;
                    dl.done = false;
                    dl.active = false;
                    Some(ok)
                } else {
                    None
                }
            };
            if let Some(ok) = done_ok {
                if ok {
                    self.show_setup = false;
                    self.post_init_setup();
                }
            }
        }

        // Barra superior de menu
        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Sistema", |ui| {
                    if ui
                        .checkbox(&mut self.minimize_to_tray, "Minimizar a bandeja al cerrar")
                        .changed()
                    {
                        config().set_minimize_to_tray(self.minimize_to_tray);
                    }
                    if ui
                        .checkbox(&mut self.start_minimized, "Iniciar minimizado en bandeja")
                        .changed()
                    {
                        config().set_start_minimized(self.start_minimized);
                    }
                    if ui.button("Ocultar en bandeja").clicked() {
                        ui.close_menu();
                        self.hide_to_tray(ctx, true);
                    }
                    ui.separator();
                    if ui.button("Salir de PiruWamp").clicked() {
                        ui.close_menu();
                        self.quit_app(ctx);
                    }
                });

                ui.menu_button("Proyectos", |ui| {
                    if self.projects.is_empty() {
                        ui.label("Sin proyectos en www/");
                    } else {
                        for proj in &self.projects {
                            if ui.button(proj).clicked() {
                                ui.close_menu();
                                open_path_in_shell(&format!("http://{}.test", proj));
                            }
                        }
                    }
                    ui.separator();
                    if ui.button("Actualizar lista").clicked() {
                        ui.close_menu();
                        self.projects = VHostManager::list_projects();
                    }
                });

                ui.menu_button("PHP", |ui| {
                    if ui.button("Configurar php.ini").clicked() {
                        ui.close_menu();
                        if let Some(ini) = config().php_ini() {
                            open_path_in_shell(&ini.to_string_lossy());
                        }
                    }
                    if ui.button("Administrar Extensiones").clicked() {
                        ui.close_menu();
                        self.open_extensions_modal();
                    }
                    if ui.button("Administrar Versiones de PHP").clicked() {
                        ui.close_menu();
                        self.open_repo_modal(ComponentKind::Php);
                    }
                });

                ui.menu_button("Apache", |ui| {
                    if ui.button("Configurar httpd.conf").clicked() {
                        ui.close_menu();
                        if let Some(ap) = config().apache_path() {
                            let conf = ap.join("conf").join("httpd.conf");
                            open_path_in_shell(&conf.to_string_lossy());
                        }
                    }
                    if ui.button("Verificar mod_rewrite").clicked() {
                        ui.close_menu();
                        if self.apache.ensure_mod_rewrite() {
                            self.alert_modal = Some((
                                "Apache mod_rewrite".to_string(),
                                "El modulo mod_rewrite se encuentra activo y verificado en Apache.".to_string(),
                            ));
                        } else {
                            self.alert_modal = Some((
                                "Apache mod_rewrite".to_string(),
                                "No se pudo verificar mod_rewrite. Asegurate de tener Apache instalado.".to_string(),
                            ));
                        }
                    }
                    if ui.button("Administrar Versiones de Apache").clicked() {
                        ui.close_menu();
                        self.open_repo_modal(ComponentKind::Apache);
                    }
                });

                ui.menu_button("MariaDB", |ui| {
                    if ui.button("Configurar my.ini").clicked() {
                        ui.close_menu();
                        let my_ini = config().wamp_root.join("etc").join("mariadb").join("my.ini");
                        open_path_in_shell(&my_ini.to_string_lossy());
                    }
                    if ui.button("Administrar Versiones de MariaDB").clicked() {
                        ui.close_menu();
                        self.open_repo_modal(ComponentKind::MariaDb);
                    }
                    ui.separator();
                    if ui.button("Administrar Versiones de phpMyAdmin").clicked() {
                        ui.close_menu();
                        self.open_repo_modal(ComponentKind::PhpMyAdmin);
                    }
                });

                ui.menu_button("Ubicaciones", |ui| {
                    if ui.button("Ver Pestana de Ubicaciones").clicked() {
                        ui.close_menu();
                        self.active_tab = MainTab::Locations;
                    }
                    if ui.button("Abrir Carpeta www").clicked() {
                        ui.close_menu();
                        open_path_in_shell(&config().www_path().to_string_lossy());
                    }
                    if ui.button("Abrir Raiz de PiruWamp").clicked() {
                        ui.close_menu();
                        open_path_in_shell(&config().wamp_root_str());
                    }
                });

                if ui.button("Insights").clicked() {
                    self.show_insights = true;
                }

                if ui.button("Acerca de").clicked() {
                    self.show_about = true;
                }
            });
        });

        // Contenido principal
        egui::CentralPanel::default()
            .frame(
                egui::Frame::central_panel(&ctx.style())
                    .fill(BG_COLOR)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("PiruWamp")
                                .size(22.0)
                                .strong()
                                .color(TEXT_COLOR),
                        );
                        ui.label(
                            egui::RichText::new("Entorno de desarrollo web local")
                                .size(12.0)
                                .color(MUTED_TEXT),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let tab_btn = |ui: &mut egui::Ui, active: bool, label: &str| {
                            let fill = if active { ACCENT_COLOR } else { SUBTLE_BG };
                            let text_col = if active { egui::Color32::WHITE } else { TEXT_COLOR };
                            let stroke = if active {
                                egui::Stroke::new(1.0_f32, ACCENT_COLOR)
                            } else {
                                egui::Stroke::new(1.0_f32, BORDER_COLOR)
                            };
                            ui.add(
                                egui::Button::new(egui::RichText::new(label).color(text_col).strong())
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(egui::CornerRadius::same(6)),
                            )
                        };

                        if tab_btn(ui, self.active_tab == MainTab::Locations, "Ubicaciones").clicked()
                        {
                            self.active_tab = MainTab::Locations;
                        }
                        if tab_btn(ui, self.active_tab == MainTab::Control, "Control").clicked() {
                            self.active_tab = MainTab::Control;
                        }
                        if self.service_busy.load(Ordering::SeqCst) {
                            egui::Frame::NONE
                                .fill(ACCENT_SOFT)
                                .corner_radius(egui::CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 3))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new("Procesando...")
                                            .size(11.5)
                                            .color(ACCENT_COLOR),
                                    );
                                });
                        }
                    });
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(10.0);

                match self.active_tab {
                    MainTab::Control => self.render_control_tab(ui),
                    MainTab::Locations => self.render_locations_tab(ui),
                }
            });

        self.render_modals(ctx);
        ctx.request_repaint_after(Duration::from_millis(250));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown_services();
    }
}

impl Drop for PiruWampApp {
    fn drop(&mut self) {
        self.shutdown_services();
    }
}

impl PiruWampApp {
    fn card_frame() -> egui::Frame {
        egui::Frame::NONE
            .fill(PANEL_COLOR)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_COLOR))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(12))
    }

    fn render_service_card(
        ui: &mut egui::Ui,
        name: &str,
        version: Option<String>,
        port_label: &str,
        running: bool,
        allow_restart: bool,
    ) -> (bool, bool) {
        let mut toggle_clicked = false;
        let mut restart_clicked = false;

        Self::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                let dot_color = if running { SUCCESS_COLOR } else { MUTED_TEXT };
                ui.painter().circle_filled(dot_rect.center(), 4.5, dot_color);

                ui.label(egui::RichText::new(name).size(15.0).strong().color(TEXT_COLOR));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let badge_bg = if running { SUCCESS_SOFT } else { SUBTLE_BG };
                    let badge_fg = if running { SUCCESS_COLOR } else { MUTED_TEXT };
                    let badge_txt = if running { "Activo" } else { "Detenido" };
                    egui::Frame::NONE
                        .fill(badge_bg)
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new(badge_txt).size(11.0).strong().color(badge_fg));
                        });
                });
            });

            ui.add_space(4.0);
            let ver_text = version.unwrap_or_else(|| "No configurado".to_string());
            let sub_text = if running {
                format!("{} - {}", ver_text, port_label)
            } else {
                ver_text
            };
            ui.label(egui::RichText::new(sub_text).size(12.0).color(MUTED_TEXT));

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let btn_label = if running { "Detener" } else { "Iniciar" };
                let btn_fill = if running { DANGER_SOFT } else { ACCENT_COLOR };
                let btn_fg = if running { DANGER_COLOR } else { egui::Color32::WHITE };
                let btn_stroke = if running {
                    egui::Stroke::new(1.0_f32, DANGER_COLOR)
                } else {
                    egui::Stroke::new(1.0_f32, ACCENT_COLOR)
                };

                let main_w = if allow_restart && running {
                    (ui.available_width() - 92.0).max(80.0)
                } else {
                    ui.available_width().max(80.0)
                };

                if ui
                    .add_sized(
                        [main_w, 30.0],
                        egui::Button::new(egui::RichText::new(btn_label).color(btn_fg).strong())
                            .fill(btn_fill)
                            .stroke(btn_stroke)
                            .corner_radius(egui::CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    toggle_clicked = true;
                }

                if allow_restart && running
                    && ui
                        .add_sized(
                            [82.0, 30.0],
                            egui::Button::new(egui::RichText::new("Reiniciar").color(TEXT_COLOR))
                                .fill(SUBTLE_BG)
                                .stroke(egui::Stroke::new(1.0_f32, BORDER_COLOR))
                                .corner_radius(egui::CornerRadius::same(6)),
                        )
                        .clicked()
                    {
                        restart_clicked = true;
                    }
            });
        });

        (toggle_clicked, restart_clicked)
    }

    fn render_control_tab(&mut self, ui: &mut egui::Ui) {
        let apache_on = self.apache_running.load(Ordering::SeqCst);
        let mariadb_on = self.mariadb_running.load(Ordering::SeqCst);
        let ctx_ref = ui.ctx().clone();

        ui.columns(2, |cols| {
            let (ap_toggle, ap_restart) = Self::render_service_card(
                &mut cols[0],
                "Apache",
                config().active_apache_version(),
                "Puerto 80",
                apache_on,
                true,
            );
            if ap_toggle {
                self.toggle_apache(Some(&ctx_ref));
            }
            if ap_restart {
                self.restart_apache_if_running(Some(&ctx_ref));
            }

            let (db_toggle, _) = Self::render_service_card(
                &mut cols[1],
                "MariaDB",
                config().active_mariadb_version(),
                "Puerto 3306",
                mariadb_on,
                false,
            );
            if db_toggle {
                self.toggle_mariadb(Some(&ctx_ref));
            }
        });

        ui.add_space(10.0);

        Self::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Acciones Rapidas").strong().color(TEXT_COLOR));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let php_ver = config()
                        .active_php_version()
                        .unwrap_or_else(|| "Sin PHP".to_string());
                    egui::Frame::NONE
                        .fill(ACCENT_SOFT)
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format!("PHP: {}", php_ver))
                                    .size(11.5)
                                    .strong()
                                    .color(ACCENT_COLOR),
                            );
                        });
                });
            });

            ui.add_space(6.0);
            ui.columns(4, |cols| {
                let both_txt = if apache_on && mariadb_on {
                    "Detener Ambos"
                } else {
                    "Iniciar Ambos"
                };
                if cols[0]
                    .add_sized([cols[0].available_width(), 30.0], egui::Button::new(both_txt))
                    .clicked()
                {
                    self.toggle_both(Some(&ctx_ref));
                }

                if cols[1]
                    .add_sized(
                        [cols[1].available_width(), 30.0],
                        egui::Button::new("Localhost"),
                    )
                    .clicked()
                {
                    self.open_localhost();
                }

                if cols[2]
                    .add_sized(
                        [cols[2].available_width(), 30.0],
                        egui::Button::new("phpMyAdmin"),
                    )
                    .clicked()
                {
                    self.open_phpmyadmin();
                }

                if cols[3]
                    .add_sized(
                        [cols[3].available_width(), 30.0],
                        egui::Button::new(
                            egui::RichText::new("Crear Proyecto")
                                .color(egui::Color32::WHITE)
                                .strong(),
                        )
                        .fill(ACCENT_COLOR)
                        .stroke(egui::Stroke::new(1.0_f32, ACCENT_COLOR)),
                    )
                    .clicked()
                {
                    self.new_project_name.clear();
                    self.show_create_project = true;
                }
            });
        });

        ui.add_space(8.0);
        Self::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Proyectos ({})", self.projects.len()))
                        .strong()
                        .color(TEXT_COLOR),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Refrescar").size(11.5).color(MUTED_TEXT))
                                .fill(SUBTLE_BG),
                        )
                        .clicked()
                    {
                        VHostManager::sync_sites();
                        self.projects = VHostManager::list_projects();
                    }
                });
            });
            ui.add_space(4.0);
            if self.projects.is_empty() {
                ui.label(
                    egui::RichText::new("Sin proyectos en www/. Usa 'Crear Proyecto' para empezar.")
                        .size(12.0)
                        .color(MUTED_TEXT),
                );
            } else {
                egui::ScrollArea::horizontal()
                    .id_salt("projects_strip_scroll")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for proj in &self.projects {
                                let url = format!("http://{}.test", proj);
                                let resp = ui.add(
                                    egui::Button::new(
                                        egui::RichText::new(format!("{}.test", proj))
                                            .size(12.0)
                                            .color(ACCENT_COLOR),
                                    )
                                    .fill(ACCENT_SOFT)
                                    .stroke(egui::Stroke::new(1.0_f32, BORDER_COLOR)),
                                );
                                if resp.on_hover_text(&url).clicked() {
                                    open_path_in_shell(&url);
                                }
                            }
                        });
                    });
            }
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Consola de Eventos").strong().color(TEXT_COLOR));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new("Limpiar").size(11.5).color(MUTED_TEXT))
                            .fill(SUBTLE_BG),
                    )
                    .clicked()
                {
                    self.logs.clear();
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Apache error.log")
                                .size(11.5)
                                .color(MUTED_TEXT),
                        )
                        .fill(SUBTLE_BG),
                    )
                    .clicked()
                {
                    if let Some(ap) = config().apache_path() {
                        let log_file = ap.join("logs").join("error.log");
                        if log_file.exists() {
                            open_path_in_shell(&log_file.to_string_lossy());
                        } else {
                            self.alert_modal = Some((
                                "Log no encontrado".to_string(),
                                "Aun no existe Apache error.log.".to_string(),
                            ));
                        }
                    }
                }
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("php_errors.log")
                                .size(11.5)
                                .color(MUTED_TEXT),
                        )
                        .fill(SUBTLE_BG),
                    )
                    .clicked()
                {
                    let log_file = config().tmp_path().join("php_errors.log");
                    if log_file.exists() {
                        open_path_in_shell(&log_file.to_string_lossy());
                    } else {
                        self.alert_modal = Some((
                            "Log no encontrado".to_string(),
                            "Aun no existe php_errors.log.".to_string(),
                        ));
                    }
                }
            });
        });

        egui::Frame::NONE
            .fill(CONSOLE_BG)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_COLOR))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                let avail_h = (ui.available_height() - 24.0).max(100.0);
                egui::ScrollArea::vertical()
                    .id_salt("console_events_scroll")
                    .auto_shrink([false, false])
                    .max_height(avail_h)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        if self.logs.is_empty() {
                            ui.label(
                                egui::RichText::new("Sin eventos registrados.")
                                    .size(12.0)
                                    .color(MUTED_TEXT),
                            );
                        } else {
                            for line in &self.logs {
                                let color = if line.contains("[CRASH]") || line.contains("Error") {
                                    DANGER_COLOR
                                } else if line.contains("[Apache]") {
                                    ACCENT_COLOR
                                } else if line.contains("[MariaDB]") {
                                    WARNING_COLOR
                                } else if line.contains("[Projects]") || line.contains("[Repo]") {
                                    SUCCESS_COLOR
                                } else {
                                    TEXT_COLOR
                                };
                                ui.label(
                                    egui::RichText::new(line)
                                        .monospace()
                                        .size(11.5)
                                        .color(color),
                                );
                            }
                        }
                    });
            });
    }

    fn render_locations_tab(&mut self, ui: &mut egui::Ui) {
        Self::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Carpeta de Proyectos (DocumentRoot / www)")
                    .strong()
                    .color(TEXT_COLOR),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.www_input).desired_width(350.0));
                if ui.button("Aplicar").clicked() {
                    let p = PathBuf::from(self.www_input.trim());
                    if p.is_dir() {
                        config().set_www_path(Some(&p));
                        self.apache.update_configs();
                        VHostManager::sync_sites();
                        self.projects = VHostManager::list_projects();
                    }
                }
                if ui.button("Restaurar").clicked() {
                    config().set_www_path(None);
                    self.www_input = config().www_path().to_string_lossy().to_string();
                    self.apache.update_configs();
                    VHostManager::sync_sites();
                    self.projects = VHostManager::list_projects();
                }
                if ui.button("Abrir").clicked() {
                    open_path_in_shell(&config().www_path().to_string_lossy());
                }
            });
        });

        ui.add_space(10.0);
        Self::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Directorios Base de PiruWamp")
                    .strong()
                    .color(TEXT_COLOR),
            );
            ui.add_space(4.0);
            let dirs = [
                ("Raiz de PiruWamp", config().wamp_root_str()),
                ("Datos MariaDB (data/)", config().data_path().to_string_lossy().to_string()),
                ("Temporales (tmp/)", config().tmp_path().to_string_lossy().to_string()),
            ];
            egui::Grid::new("base_dirs_grid")
                .num_columns(3)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    for (label, val) in dirs {
                        ui.label(egui::RichText::new(label).strong().size(12.5));
                        ui.label(egui::RichText::new(&val).color(MUTED_TEXT).size(12.0));
                        if ui.button("Abrir").clicked() {
                            open_path_in_shell(&val);
                        }
                        ui.end_row();
                    }
                });
        });

        ui.add_space(10.0);
        Self::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("Servicios y Versiones Activas (bin/)")
                    .strong()
                    .color(TEXT_COLOR),
            );
            ui.add_space(4.0);
            let versions = [
                ("Apache", config().active_apache_version()),
                ("PHP", config().active_php_version()),
                ("MariaDB", config().active_mariadb_version()),
                ("phpMyAdmin", config().active_phpmyadmin_version()),
            ];
            egui::Grid::new("active_versions_grid")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    for (svc, ver) in versions {
                        ui.label(egui::RichText::new(svc).strong().size(12.5));
                        let ver_txt = ver.unwrap_or_else(|| "No configurado".to_string());
                        ui.label(egui::RichText::new(ver_txt).color(MUTED_TEXT).size(12.5));
                        ui.end_row();
                    }
                });
        });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if self.show_setup {
            self.render_setup_window(ctx);
        }
        if let Some(kind) = self.repo_modal {
            self.render_repo_window(ctx, kind);
        }
        if self.show_extensions {
            self.render_extensions_window(ctx);
        }
        if self.show_insights {
            self.render_insights_window(ctx);
        }
        if self.show_create_project {
            let mut open = true;
            egui::Window::new("Crear Proyecto")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Nombre del proyecto (ej. miweb):");
                    let input_resp = ui.add(
                        egui::TextEdit::singleline(&mut self.new_project_name)
                            .desired_width(260.0),
                    );
                    if self.new_project_name.is_empty() {
                        input_resp.request_focus();
                    }
                    let preview = self.new_project_name.trim();
                    if !preview.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("Virtual Host: http://{}.test", preview))
                                .size(12.0)
                                .color(ACCENT_COLOR),
                        );
                    }
                    let enter_pressed =
                        input_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let create_clicked = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Crear")
                                        .color(egui::Color32::WHITE)
                                        .strong(),
                                )
                                .fill(ACCENT_COLOR)
                                .stroke(egui::Stroke::new(1.0_f32, ACCENT_COLOR)),
                            )
                            .clicked();
                        if create_clicked || enter_pressed {
                            match VHostManager::create_project(&self.new_project_name) {
                                Ok(_) => {
                                    self.projects = VHostManager::list_projects();
                                    let restarted = self.apache_running.load(Ordering::SeqCst);
                                    self.restart_apache_if_running(Some(ctx));
                                    let msg = if restarted {
                                        format!(
                                            "Proyecto '{}' creado correctamente. Apache se ha reiniciado para aplicar el virtual host.",
                                            self.new_project_name.trim()
                                        )
                                    } else {
                                        format!(
                                            "Proyecto '{}' creado correctamente.",
                                            self.new_project_name.trim()
                                        )
                                    };
                                    self.alert_modal = Some(("Proyecto Creado".to_string(), msg));
                                    self.show_create_project = false;
                                }
                                Err(e) => {
                                    self.alert_modal = Some(("Error".to_string(), e));
                                }
                            }
                        }
                        if ui.button("Cancelar").clicked() {
                            self.show_create_project = false;
                        }
                    });
                });
            if !open {
                self.show_create_project = false;
            }
        }
        if self.show_about {
            let mut open = true;
            egui::Window::new("Acerca de PiruWamp")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("PiruWamp (Rust Edition)");
                    ui.label("Gestor WAMP ligero y portatil para Windows.");
                    ui.label("Autor: Pirulug");
                    if ui.button("Cerrar").clicked() {
                        self.show_about = false;
                    }
                });
            if !open {
                self.show_about = false;
            }
        }
        if let Some((title, msg)) = self.alert_modal.clone() {
            let mut open = true;
            egui::Window::new(&title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(&msg);
                    if ui.button("Aceptar").clicked() {
                        self.alert_modal = None;
                    }
                });
            if !open {
                self.alert_modal = None;
            }
        }
    }

    fn render_setup_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("Asistente de Configuracion Inicial")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_min_width(480.0);
                ui.label("Selecciona las versiones de los servicios para inicializar PiruWamp:");
                ui.add_space(6.0);

                    for opt in &self.setup_options {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(opt.title).strong());
                        let current = self
                            .setup_selections
                            .entry(opt.id.to_string())
                            .or_insert_with(|| opt.selected.clone());
                        egui::ComboBox::from_id_salt(opt.id)
                            .selected_text(current.as_str())
                            .show_ui(ui, |ui| {
                                for ver in &opt.versions {
                                    let label = if opt.installed.contains(ver) {
                                        format!("{} (Instalado)", ver)
                                    } else {
                                        ver.clone()
                                    };
                                    ui.selectable_value(current, ver.clone(), label);
                                }
                            });
                    });
                }

                ui.add_space(8.0);
                let dl = self.setup_dl.lock().unwrap().clone();
                if dl.active {
                    ui.label(&dl.status);
                    ui.label(egui::RichText::new(&dl.detail).color(MUTED_TEXT));
                    ui.add(egui::ProgressBar::new(dl.progress as f32 / 100.0).show_percentage());
                } else {
                    if ui.button("Descargar e Instalar").clicked() {
                        let selections = self.setup_selections.clone();
                        let state = self.setup_dl.clone();
                        let ctx_clone = ctx.clone();
                        {
                            let mut g = state.lock().unwrap();
                            g.active = true;
                            g.done = false;
                            g.progress = 0;
                            g.status = "Iniciando...".to_string();
                        }
                        thread::spawn(move || {
                            let res = SetupManager::install_selected_components(
                                &selections,
                                |_step, _total, title, pct| {
                                    if let Ok(mut g) = state.lock() {
                                        g.status = format!("Instalando {}...", title);
                                        g.progress = pct;
                                    }
                                    ctx_clone.request_repaint();
                                },
                                |status, detail| {
                                    if let Ok(mut g) = state.lock() {
                                        g.status = status.to_string();
                                        g.detail = detail.to_string();
                                    }
                                    ctx_clone.request_repaint();
                                },
                            );
                            if let Ok(mut g) = state.lock() {
                                g.done = true;
                                g.success = res.is_ok();
                                if let Err(e) = res {
                                    g.status = e;
                                }
                            }
                            ctx_clone.request_repaint();
                        });
                    }
                }
            });
    }

    fn render_repo_window(&mut self, ctx: &egui::Context, kind: ComponentKind) {
        let title = match kind {
            ComponentKind::Apache => "Gestor de Versiones de Apache",
            ComponentKind::Php => "Gestor de Versiones de PHP",
            ComponentKind::MariaDb => "Gestor de Versiones de MariaDB",
            ComponentKind::PhpMyAdmin => "Gestor de Versiones de phpMyAdmin",
        };
        let mut available = Repository::load_available_versions(kind);
        let installed = Repository::get_installed_versions(kind);
        for inst in &installed {
            available.entry(inst.clone()).or_default();
        }
        let active = match kind {
            ComponentKind::Apache => config().active_apache_version(),
            ComponentKind::Php => config().active_php_version(),
            ComponentKind::MariaDb => config().active_mariadb_version(),
            ComponentKind::PhpMyAdmin => config().active_phpmyadmin_version(),
        };

        let mut open = true;
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .min_width(520.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let source_label = match kind {
                        ComponentKind::Php => "Fuente: API oficial php.net",
                        ComponentKind::Apache => "Fuente: Apache Lounge",
                        ComponentKind::MariaDb => "Fuente: REST API oficial MariaDB",
                        ComponentKind::PhpMyAdmin => "Fuente: API oficial phpMyAdmin",
                    };
                    ui.label(egui::RichText::new(source_label).size(12.0).color(MUTED_TEXT));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Actualizar lista").clicked() {
                            Repository::clear_cache(kind);
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("insights_events_scroll")
                    .max_height(240.0)
                    .show(ui, |ui| {
                    for (name, url) in &available {
                        let is_inst = installed.contains(name);
                        let is_act = active.as_deref() == Some(name.as_str());
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(name).strong());
                            if is_act {
                                ui.label(egui::RichText::new("[Activo]").color(ACCENT_COLOR));
                            } else if is_inst {
                                if ui.button("Activar").clicked() {
                                    SetupManager::set_component_version(kind, name);
                                    if kind == ComponentKind::Apache {
                                        self.apache.update_configs();
                                        self.apache.ensure_mod_rewrite();
                                    } else if kind == ComponentKind::Php {
                                        PHPManager::update_php_ini();
                                        self.apache.update_configs();
                                        self.imagick_installed = PHPManager::is_imagick_installed();
                                        let (up, mem) = PHPManager::get_php_limits();
                                        self.php_upload_mb = up;
                                        self.php_memory_mb = mem;
                                        self.restart_apache_if_running(Some(ctx));
                                    } else if kind == ComponentKind::MariaDb {
                                        self.mariadb.update_config();
                                    }
                                }
                            } else {
                                let dl_active = self.repo_dl.lock().unwrap().active;
                                if !dl_active && ui.button("Descargar e Instalar").clicked() {
                                    let state = self.repo_dl.clone();
                                    let ver = name.clone();
                                    let dl_url = url.clone();
                                    let ctx_clone = ctx.clone();
                                    {
                                        let mut g = state.lock().unwrap();
                                        g.active = true;
                                        g.progress = 0;
                                        g.status = format!("Descargando {}...", ver);
                                    }
                                    thread::spawn(move || {
                                        Repository::download_and_install(kind, &ver, &dl_url, |pct| {
                                            if let Ok(mut g) = state.lock() {
                                                g.progress = pct;
                                            }
                                            ctx_clone.request_repaint();
                                        });
                                        if let Ok(mut g) = state.lock() {
                                            g.active = false;
                                        }
                                        ctx_clone.request_repaint();
                                    });
                                }
                            }
                        });
                    }
                });

                let (dl, finished_ok) = {
                    let mut g = self.repo_dl.lock().unwrap();
                    let finished = if g.done {
                        g.done = false;
                        Some(g.success)
                    } else {
                        None
                    };
                    (g.clone(), finished)
                };
                if let Some(ok) = finished_ok {
                    if kind == ComponentKind::Php {
                        self.imagick_installed = PHPManager::is_imagick_installed();
                        if ok {
                            self.restart_apache_if_running(Some(ctx));
                        }
                    }
                }
                if dl.active {
                    ui.separator();
                    ui.label(&dl.status);
                    ui.add(egui::ProgressBar::new(dl.progress as f32 / 100.0).show_percentage());
                }

                if kind == ComponentKind::Php {
                    ui.separator();
                    ui.label(egui::RichText::new("Limites de PHP (php.ini)").strong());
                    ui.horizontal(|ui| {
                        ui.label("upload_max_filesize (MB):");
                        ui.add(egui::DragValue::new(&mut self.php_upload_mb).range(1..=4096));
                        ui.label("memory_limit (MB, -1=ilimitado):");
                        ui.add(egui::DragValue::new(&mut self.php_memory_mb).range(-1..=16384));
                        if ui.button("Guardar Limites").clicked() {
                            PHPManager::set_php_limits(self.php_upload_mb, self.php_memory_mb);
                            self.restart_apache_if_running(Some(ctx));
                        }
                    });
                    ui.horizontal(|ui| {
                        let status = if self.imagick_installed { "Instalado" } else { "No instalado" };
                        ui.label(format!("PECL Imagick: {}", status));
                        if !self.imagick_installed && ui.button("Instalar Imagick").clicked() {
                            let state = self.repo_dl.clone();
                            let ctx_clone = ctx.clone();
                            {
                                let mut g = state.lock().unwrap();
                                g.active = true;
                                g.progress = 0;
                                g.status = "Instalando Imagick...".to_string();
                            }
                            thread::spawn(move || {
                                let ok = PHPManager::install_imagick(|pct| {
                                    if let Ok(mut g) = state.lock() {
                                        g.progress = pct;
                                    }
                                    ctx_clone.request_repaint();
                                });
                                if let Ok(mut g) = state.lock() {
                                    g.active = false;
                                    g.done = true;
                                    g.success = ok;
                                }
                                ctx_clone.request_repaint();
                            });
                        }
                    });
                }
            });

        if !open {
            self.repo_modal = None;
        }
    }

    fn render_extensions_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("Extensiones de PHP")
            .open(&mut open)
            .collapsible(false)
            .min_width(400.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Buscar:");
                    ui.text_edit_singleline(&mut self.ext_filter);
                    if ui.button("Recargar").clicked() {
                        self.ext_list = PHPManager::get_extensions();
                    }
                });
                ui.separator();
                let filter_lower = self.ext_filter.to_lowercase();
                let mut toggled: Option<String> = None;
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for (name, enabled) in &self.ext_list {
                        if !filter_lower.is_empty() && !name.to_lowercase().contains(&filter_lower) {
                            continue;
                        }
                        let mut val = *enabled;
                        if ui.checkbox(&mut val, name).changed() {
                            toggled = Some(name.clone());
                        }
                    }
                });
                if let Some(ext) = toggled {
                    if PHPManager::toggle_extension(&ext) {
                        self.ext_list = PHPManager::get_extensions();
                        self.restart_apache_if_running(Some(ctx));
                    }
                }
            });
        if !open {
            self.show_extensions = false;
        }
    }

    fn render_insights_window(&mut self, ctx: &egui::Context) {
        let mut open = true;
        egui::Window::new("PiruWamp Insights - Monitor en Vivo")
            .open(&mut open)
            .collapsible(false)
            .min_width(640.0)
            .min_height(420.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for f in ["ALL", "HTTP", "LOG", "QUERY", "DUMP"] {
                        ui.selectable_value(&mut self.insights_filter, f.to_string(), f);
                    }
                    if ui.button("Limpiar").clicked() {
                        live_monitor().clear();
                        self.insights_selected = None;
                    }
                    let monitor_on = live_monitor().is_running();
                    let mon_txt = if monitor_on {
                        "Detener Monitor"
                    } else {
                        "Iniciar Monitor"
                    };
                    if ui.button(mon_txt).clicked() {
                        if monitor_on {
                            live_monitor().stop();
                        } else {
                            live_monitor().start();
                        }
                    }
                });
                ui.separator();
                let events = live_monitor().get_events();
                egui::ScrollArea::vertical()
                    .id_salt("insights_events_scroll")
                    .max_height(240.0)
                    .show(ui, |ui| {
                    for evt in events.iter().rev() {
                        if self.insights_filter != "ALL" && evt.event_type != self.insights_filter {
                            continue;
                        }
                        let badge_col = parse_hex_color(&evt.badge_color);
                        let selected = self
                            .insights_selected
                            .as_ref()
                            .map(|s| s.id == evt.id)
                            .unwrap_or(false);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new(format!("[{}]", evt.time)).color(MUTED_TEXT).monospace());
                            ui.label(egui::RichText::new(format!("[{}]", evt.badge)).color(badge_col).strong().monospace());
                            if ui.selectable_label(selected, &evt.title).clicked() {
                                self.insights_selected = Some(evt.clone());
                            }
                        });
                    }
                });
                if let Some(ref sel) = self.insights_selected {
                    ui.separator();
                    let header = if sel.subtitle.is_empty() {
                        "Detalles del evento:".to_string()
                    } else {
                        format!("Detalles del evento ({}):", sel.subtitle)
                    };
                    ui.label(egui::RichText::new(header).strong());
                    egui::ScrollArea::vertical()
                        .id_salt("insights_details_scroll")
                        .max_height(120.0)
                        .show(ui, |ui| {
                        ui.label(egui::RichText::new(&sel.details).monospace());
                    });
                }
            });
        if !open {
            self.show_insights = false;
        }
    }
}

fn parse_hex_color(hex: &str) -> egui::Color32 {
    let cleaned = hex.trim_start_matches('#');
    if cleaned.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&cleaned[0..2], 16),
            u8::from_str_radix(&cleaned[2..4], 16),
            u8::from_str_radix(&cleaned[4..6], 16),
        ) {
            return egui::Color32::from_rgb(r, g, b);
        }
    }
    ACCENT_COLOR
}

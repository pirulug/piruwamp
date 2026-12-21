use std::collections::BTreeMap;
use crate::core::config::config;
use crate::core::logger::logger;
use crate::managers::php_manager::PHPManager;
use crate::managers::repositories::{ComponentKind, Repository};
use crate::managers::vhost::VHostManager;
use crate::services::apache::ApacheService;
use crate::services::mariadb::MariaDBService;

pub const DEFAULT_EXTENSIONS: &[&str] = &[
    "bz2",
    "curl",
    "fileinfo",
    "gd",
    "gettext",
    "intl",
    "mbstring",
    "exif",
    "mysqli",
    "openssl",
    "pdo_mysql",
    "pdo_pgsql",
    "pdo_sqlite",
    "pgsql",
    "zip",
    "sodium",
];

#[derive(Clone, Debug)]
pub struct ServiceOption {
    pub kind: ComponentKind,
    pub id: &'static str,
    pub title: &'static str,
    pub available: BTreeMap<String, String>,
    pub versions: Vec<String>,
    pub installed: Vec<String>,
    pub selected: String,
}

pub struct SetupManager;

impl SetupManager {
    pub fn is_setup_required() -> bool {
        if Repository::get_installed_versions(ComponentKind::Apache).is_empty()
            || config().apache_path().is_none()
        {
            return true;
        }
        if Repository::get_installed_versions(ComponentKind::Php).is_empty()
            || config().php_path().is_none()
        {
            return true;
        }
        if Repository::get_installed_versions(ComponentKind::MariaDb).is_empty()
            || config().mariadb_path().is_none()
        {
            return true;
        }
        if Repository::get_installed_versions(ComponentKind::PhpMyAdmin).is_empty()
            || config().phpmyadmin_path().is_none()
        {
            return true;
        }
        false
    }

    pub fn get_service_options() -> Vec<ServiceOption> {
        let items = [
            (
                ComponentKind::Apache,
                "apache",
                "Apache HTTP Server",
                config().active_apache_version(),
            ),
            (
                ComponentKind::Php,
                "php",
                "PHP",
                config().active_php_version(),
            ),
            (
                ComponentKind::MariaDb,
                "mariadb",
                "MariaDB Database",
                config().active_mariadb_version(),
            ),
            (
                ComponentKind::PhpMyAdmin,
                "phpmyadmin",
                "phpMyAdmin",
                config().active_phpmyadmin_version(),
            ),
        ];

        let mut options = Vec::new();
        for (kind, id, title, active_ver) in items {
            let available = Repository::load_available_versions(kind);
            let versions: Vec<String> = available.keys().cloned().collect();
            let installed = Repository::get_installed_versions(kind);
            let selected = match active_ver {
                Some(v) if versions.contains(&v) => v,
                _ => versions.first().cloned().unwrap_or_default(),
            };
            options.push(ServiceOption {
                kind,
                id,
                title,
                available,
                versions,
                installed,
                selected,
            });
        }
        options
    }

    pub fn set_component_version(kind: ComponentKind, ver: &str) {
        match kind {
            ComponentKind::Apache => config().set_apache_version(ver),
            ComponentKind::Php => config().set_php_version(ver),
            ComponentKind::MariaDb => config().set_mariadb_version(ver),
            ComponentKind::PostgreSql => config().set_postgresql_version(ver),
            ComponentKind::Redis => config().set_redis_version(ver),
            ComponentKind::PhpMyAdmin => config().set_phpmyadmin_version(ver),
            ComponentKind::Mailpit => config().set_mailpit_version(ver),
        }
    }

    pub fn install_selected_components<FProgress, FTask>(
        selections: &BTreeMap<String, String>,
        on_progress: FProgress,
        on_task: FTask,
    ) -> Result<String, String>
    where
        FProgress: Fn(usize, usize, &str, u8),
        FTask: Fn(&str, &str),
    {
        let options = Self::get_service_options();
        let total = options.len();

        for (idx, srv) in options.iter().enumerate() {
            let step = idx + 1;
            let selected_ver = selections
                .get(srv.id)
                .cloned()
                .unwrap_or_else(|| srv.selected.clone());
            let installed = Repository::get_installed_versions(srv.kind);

            if installed.contains(&selected_ver) {
                on_task(
                    &format!("Configurando {}...", srv.title),
                    &format!("Version {} ya instalada localmente.", selected_ver),
                );
                Self::set_component_version(srv.kind, &selected_ver);
                on_progress(step, total, srv.title, 100);
                continue;
            }

            let url = match srv.available.get(&selected_ver) {
                Some(u) if !u.is_empty() => u.clone(),
                _ => {
                    let msg = format!("URL no encontrada para {} {}", srv.title, selected_ver);
                    logger().log(&msg, "Setup");
                    return Err(msg);
                }
            };

            on_task(
                &format!("Descargando {} ({}/{})...", srv.title, step, total),
                &format!("Version seleccionada: {}", selected_ver),
            );
            logger().log(
                &format!("Iniciando descarga de {} ({})...", srv.title, selected_ver),
                "Setup",
            );

            let ok = Repository::download_and_install(srv.kind, &selected_ver, &url, |pct| {
                on_progress(step, total, srv.title, pct);
            });

            if !ok {
                let msg = format!("Error descargando {} {}", srv.title, selected_ver);
                logger().log(&msg, "Setup");
                return Err(msg);
            }

            Self::set_component_version(srv.kind, &selected_ver);
            logger().log(&format!("{} ({}) instalado correctamente.", srv.title, selected_ver), "Setup");
        }

        on_task("Configurando entorno...", "Enlazando servicios seleccionados...");
        Self::finalize_configuration();
        Ok("Instalacion completada con exito.".to_string())
    }

    pub fn finalize_configuration() {
        logger().log("Iniciando configuracion general del entorno...", "Setup");

        if config().php_extensions().is_empty() {
            config().set_php_extensions(DEFAULT_EXTENSIONS.iter().map(|s| s.to_string()).collect());
        }
        PHPManager::update_php_ini();
        PHPManager::sync_extensions(&config().php_extensions());

        let mariadb = MariaDBService::new();
        mariadb.update_config();

        let apache = ApacheService::new();
        apache.update_configs();

        if let Some(pma_path) = config().phpmyadmin_path() {
            Repository::configure_phpmyadmin_autologin(&pma_path);
        }

        VHostManager::sync_sites();
        logger().log("Configuracion inicial completada con exito.", "Setup");
    }
}

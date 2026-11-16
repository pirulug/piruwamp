# PiruWamp (Rust Edition)

Entorno de desarrollo web local (WAMP: Windows, Apache, MariaDB, PHP) modular, portatil y con soporte multi-version para Windows, construido en Rust con `eframe` / `egui`.

## Caracteristicas Principales

- **Gestion de Servicios**: Control independiente y conjunto de Apache (`httpd.exe`, puerto 80) y MariaDB (`mysqld.exe`, puerto 3306) en hilos en segundo plano, con deteccion de conflictos de puertos, limpieza de procesos huerfanos al iniciar y detencion automatica al cerrar la aplicacion.
- **Gestor de Versiones Oficial**: Descarga e instalacion automatica desde fuentes oficiales:
  - **PHP**: API oficial `php.net/releases/index.php?json` y binarios Thread-Safe x64 de `downloads.php.net`.
  - **Apache**: Binarios Win64 desde Apache Lounge.
  - **MariaDB**: REST API oficial de MariaDB agrupada por version mayor (`10`, `11`, `12`, etc.).
  - **phpMyAdmin**: API oficial de phpMyAdmin con auto-login configurado para entorno local.
- **Configuracion de PHP**: Edicion de `upload_max_filesize` y `memory_limit`, activacion y desactivacion de extensiones, instalacion automatizada de PECL Imagick y desactivacion de OPcache para desarrollo local.
- **Proyectos y Virtual Hosts**: Creacion de proyectos en `www/` con dominio automatico `.test`, sincronizacion del archivo `hosts` de Windows, plantilla inicial `index.php` y reinicio automatico de Apache.
- **Monitor en Vivo (Insights)**: Visor bajo demanda de peticiones HTTP, logs de errores y eventos de `dd/dump` en el puerto `9912` (desactivado por defecto al iniciar).
- **Bandeja del Sistema**: Minimizacion e inicio en la bandeja del sistema de Windows.

## Requisitos

- Windows 10 / 11 (x64)
- Rust toolchain (Cargo) para compilar desde el codigo fuente
- Permisos de Administrador (requeridos para modificar `C:\Windows\System32\drivers\etc\hosts` y gestionar puertos)

## Compilacion y Ejecucion

```powershell
# Verificar y ejecutar pruebas unitarias
cargo test

# Ejecutar en modo desarrollo
cargo run

# Compilar binario de produccion
cargo build --release
```

## Estructura del Proyecto

- `src/main.rs`: Punto de entrada, control de instancia unica, elevacion UAC y lanzamiento de la interfaz.
- `src/core/`: Configuracion dinamica (`config.rs`), logger (`logger.rs`) y utilidades de sistema (`utils.rs`).
- `src/managers/`: Repositorios de versiones (`repositories.rs`), PHP (`php_manager.rs`), Virtual Hosts (`vhost.rs`), archivo hosts (`hosts.rs`), instalacion inicial (`setup_manager.rs`) y monitor en vivo (`live_monitor.rs`).
- `src/services/`: Control de procesos para Apache (`apache.rs`) y MariaDB (`mariadb.rs`).
- `src/ui/`: Interfaz grafica en `egui` (`app.rs`), tema claro (`theme.rs`) e icono de bandeja (`tray_icon.rs`).
- `etc/`: Plantillas y configuraciones base del entorno.
- `bin/`: Binarios instalados de Apache, PHP, MariaDB y phpMyAdmin.
- `www/`: Carpeta raiz de proyectos web locales.
- `data/`: Almacenamiento de bases de datos MariaDB.

## Licencia

Este proyecto se distribuye bajo la licencia MIT. Consulta el archivo [LICENSE](LICENSE) para mas detalles.

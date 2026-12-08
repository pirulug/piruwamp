# Changelog

Todos los cambios relevantes de **PiruWamp (Rust Edition)** se documentan en este archivo usando el formato `AAAA-MM-NN`.

## [2026-12-01] - 2026-12-07 23:50

- **Responsable:** pirulug
- **Archivos modificados:** `VERSION`, `CHANGELOG.md`, `Cargo.toml`, `README.md`, `src/core/`, `src/managers/`, `src/services/`, `src/ui/`, `assets/`

### Added
- Interfaz gráfica nativa **Win32 (`windows-rs`)** para Windows 10/11 con diseño compacto, barra de menú superior, iconos SVG embebidos con `resvg`, doble búfer GDI sin parpadeo y bandeja del sistema (`TrayIconManager`).
- Ventana de **Preferencias** con pestañas (**General**, **Servicios & Puertos** y **Mail Catcher**) para configurar puertos de Apache/MariaDB/Mailpit, carpeta `www`, inicio automático de servicios (`auto_start_services`), editor (`Notepad` / `Notepad++`) y archivo `hosts`.
- Integración de **Mailpit** (`mailpit.exe`): servidor SMTP local (`127.0.0.1:1025`), bandeja web (`127.0.0.1:8025`), gestor de versiones desde GitHub (`axllent/mailpit`) y configuración automática en `php.ini`.
- Soporte de **HTTPS local (`https://localhost` y `https://*.test`)** con certificados SSL autofirmados (`openssl.exe` y `mod_ssl`).
- Gestión avanzada de proyectos: dominios automáticos `.test`, creación automática de base de datos en MariaDB, `DocumentRoot` configurable (`public`, `web`, raíz), Backup/Restore SQL, Terminal con PHP en PATH, VS Code y eliminación de proyectos.
- Gestor de versiones oficial (PHP, Apache Lounge, MariaDB, phpMyAdmin con tema **Pirulug** y Mailpit) con caché local en `etc/*.conf` y actualización bajo demanda.
- Monitor en vivo **Insights** en el puerto `9912` (HTTP, Logs, Queries y Dump).

### Changed
- Ejecución como usuario normal (`asInvoker`) sin UAC al iniciar, elevando permisos únicamente bajo demanda (`--sync-hosts`) para sincronizar `drivers/etc/hosts`.
- Actualización de `README.md` con captura de la nueva interfaz Win32 y documentación de funcionalidades.

# Changelog

Todos los cambios relevantes de PiruWamp (Rust Edition) se documentan en este archivo.

## [0.2.0] - 2026-11-16

### Cambiado

- Rediseño completo de la ventana principal al estilo compacto tipo **Laragon** (`640x430`): cabecera con icono, `Menú ▾` desplegable y accesos rápidos (`h` hosts, `?` Acerca de, `⚙` Configuración), filas limpias para **Apache**, **MariaDB** y **Mailpit**, selector de sitios en línea, consola compacta y barra inferior de 5 acciones (**Iniciar Todo**, **Web**, **Base de Datos**, **Terminal**, **Root**), moviendo **Ubicaciones** a un diálogo dedicado.
- Migracion completa de la interfaz grafica de `eframe` / `egui` a **Win32 nativo (`windows-rs` / `windows` 0.62)** con estilos de Windows 11 (Common Controls v6, `PerMonitorV2` DPI awareness, esquinas redondeadas DWM y tipografia `Segoe UI` / `Consolas`).
- Actualizacion del sistema de bandeja del sistema (`TrayIconManager`) para despertar al bucle de mensajes Win32 directamente mediante `PostMessageW` (`WM_TRAY_WAKE`).
- Configuracion de [build.rs](build.rs) y [app.manifest](app.manifest) para ejecutar PiruWamp siempre como usuario normal (`asInvoker`), sin auto-elevacion al iniciar; solo se solicita UAC bajo demanda (`--sync-hosts`) cuando es necesario modificar `drivers/etc/hosts`.

### Agregado

- Gestor de versiones con carga instantanea desde archivos locales (`.conf`) y actualizacion en linea en segundo plano unicamente al pulsar **Actualizar lista** (guardando los resultados en `etc/*.conf`).
- Mejora visual y de UX en la interfaz: tarjeta de **Proyectos** en 2 filas equilibradas, indicador visual de pestaña activa, ventana principal y dialogos centrados, doble clic rapido en Extensiones/Versiones y acceso directo al selector de editor en **Ubicaciones**.
- Integracion de **Mailpit** (`mailpit.exe`): servidor SMTP local (`127.0.0.1:1025`) y bandeja web (`http://127.0.0.1:8025`), gestor de versiones desde GitHub (`axllent/mailpit`) y configuracion automatica de `SMTP`, `smtp_port` y `sendmail_path` en `php.ini`.
- Ventana de **Preferencias** con pestañas (**General**, **Servicios & Puertos** y **Mail Catcher**) accesible desde el botón `⚙` o `Menú ▾ → Sistema → Preferencias...`, incluyendo inicio automático de servicios (`auto_start_services`), carpeta `www`, rutas del sistema, editor, archivo `hosts`, puertos de Apache/MariaDB/Mailpit y control de Mailpit.
- Soporte de **HTTPS local (`https://*.test` y `https://localhost`)** mediante certificados SSL autofirmados con `openssl.exe` y `mod_ssl` en Apache.
- Gestion avanzada por proyecto: botones para **Abrir Carpeta**, **Terminal (con PHP activo en PATH)**, **VS Code**, **Abrir HTTPS**, **Backup SQL**, **Restaurar SQL** (`mariadb-dump` / `mariadb`) y **Eliminar Proyecto** (con opcion de borrar la base de datos).
- Ventana de configuracion por proyecto (**Configurar**) para cambiar la subcarpeta `DocumentRoot` (ej. `public` para Laravel, `web` o raiz) con reinicio automatico de Apache.
- Creacion automatica de la base de datos en MariaDB con el mismo nombre al crear un proyecto (`MariaDBService::create_database`).
- Instalacion automatica y manual del tema **Pirulug** (`pirulug/pma-pirulug-theme`) para **phpMyAdmin** (`$cfg['ThemeDefault'] = 'pirulug'`).
- Boton **Hosts** y boton **Hosts N++** en la barra de proyectos (y opciones en el menu **Ubicaciones**) para abrir `drivers/etc/hosts` directamente o con **Notepad++**.
- Selector de editor de texto configurable (`Notepad` o `Notepad++`) en el menu **Sistema** con persistencia en `etc/config.conf` (`text_editor`), deteccion automatica de `notepad++.exe` y apertura de `hosts`, `php.ini`, `httpd.conf`, `my.ini` y logs.

### Corregido

- Actualizacion automatica de `extension_dir` en `php.ini` cuando la carpeta de PiruWamp cambia de ubicacion (corrige el error de extension `mysqli` faltante en phpMyAdmin).
- Bloqueo ("No responde") en el bucle de mensajes Win32 causado por re-entrancia de `Mutex` en `WM_PAINT` / `WM_TIMER` / `WM_COMMAND`, resuelto usando `GWLP_USERDATA` y proteccion `in_modal`.
- Advertencias de compilacion en `theme.rs`, `app.rs` y `live_monitor.rs`.

## [0.1.0] - 2026-11-16

### Agregado

- Interfaz grafica nativa en Rust (`eframe` / `egui`) con tema claro sobre fondo blanco, tarjetas de estado de Apache y MariaDB, panel rapido de proyectos `.test` y consola de eventos con filtro de color y accesos directos a `php_errors.log` y `error.log`.
- Consulta dinamica de versiones oficiales mediante APIs para PHP (`php.net` + `downloads.php.net`), Apache Lounge, MariaDB (REST API agrupada por version mayor) y phpMyAdmin (`version.json`), con cache en memoria y respaldo en archivos `.conf`.
- Deteccion de conflictos en puertos `80` y `3306` antes de iniciar servicios, limpieza de procesos huerfanos (`httpd.exe` y `mysqld.exe`) al arrancar y detencion segura al cerrar la aplicacion.
- Ejecucion en segundo plano de operaciones de inicio, detencion, reinicio y monitoreo de estado de servicios.
- Creacion de proyectos en `www/` con validacion de nombres, generacion de virtual hosts `.test`, actualizacion de `hosts`, plantilla inicial `index.php` y reinicio automatico de Apache.
- Gestor de PHP con configuracion de limites, extensiones, instalacion de PECL Imagick y desactivacion de OPcache en `php.ini`.
- Monitor en vivo (Insights) bajo demanda (desactivado por defecto al iniciar).
- Pruebas unitarias para validacion de proyectos, virtual hosts, parseo de APIs de repositorios, configuracion de phpMyAdmin y `php.ini`.

### Corregido

- Colores de texto en negrita sobre fondo blanco en `egui` (`override_text_color`).
- Colision de IDs en `ScrollArea` de la pestana principal (`id_salt`).
- Escape de variables `$cfg` y `$i` al generar `config.inc.php` en phpMyAdmin.
- Actualizacion del estado de PECL Imagick en la interfaz tras finalizar la instalacion o cambiar de version de PHP.

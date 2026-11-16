# Changelog

Todos los cambios relevantes de PiruWamp (Rust Edition) se documentan en este archivo.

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

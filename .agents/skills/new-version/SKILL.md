---
name: new-version
description: >-
  Workflow estricto para publicar una nueva versión (AAAA-MM-NN) de PiruWamp (Rust + Win32):
  sincroniza VERSION y CHANGELOG.md, valida y compila target/release/piruwamp.exe, empaqueta el ZIP
  portable (piruwamp.exe + etc/ + www/index.php), hace commit/tag/push y publica el GitHub Release con gh CLI.
---

# Publicación de Nueva Versión y GitHub Release (`AAAA-MM-NN`)

Ejecuta este procedimiento en orden estricto para publicar una nueva versión de **PiruWamp (Rust + Win32)**, compilando el ejecutable de producción (`target\release\piruwamp.exe`) y publicándolo directamente como Release en GitHub con `gh` CLI.

## Paso 1: Verificación previa y análisis de cambios

1. Comprobar el estado del repositorio, la rama actual, la sincronización con el remoto y la autenticación de GitHub CLI:
   ```powershell
   git status --short; git branch --show-current; git fetch --quiet; git status -sb; gh auth status
   ```
2. **Condiciones de parada inmediata**:
   - Si no hay cambios funcionales ni de código en el proyecto, **detener el workflow** (no generar versiones vacías ni por simples consultas).
   - Si la rama local está detrás del remoto (`behind`), **detener el workflow** y avisar al usuario antes de modificar archivos.
   - Si `gh` no está instalado o `gh auth status` falla, avisar al usuario (se puede completar hasta el push o detener antes de publicar la release).
3. Revisar las diferencias reales con `git diff` (y `git diff --cached` si hay cambios en staging) para clasificar con precisión:
   - Nuevas funcionalidades (`Added`)
   - Mejoras o modificaciones (`Changed`)
   - Correcciones de errores (`Fixed`)
   - Elementos eliminados (`Removed`)
   - Mejoras de seguridad (`Security`)
4. Identificar archivos que **nunca** deben incluirse en el commit:
   - `.env`, credenciales locales, tokens.
   - Carpetas de compilación y datos locales de PiruWamp: `target/`, `bin/`, `data/`, `tmp/`, `www/`, `etc/config.conf`, `etc/ssl/`, logs.
   - Carpetas auxiliares locales: `_icons/`, `_doc/`, `.agents/` (salvo indicación explícita del usuario).

## Paso 2: Calcular la nueva versión (`AAAA-MM-NN`)

1. Obtener la fecha y hora actuales del sistema (`AAAA-MM-DD HH:MM`) y el año-mes actual (`AAAA-MM`).
2. Consultar la última versión existente revisando (en orden):
   - Archivo `VERSION` en la raíz del proyecto.
   - Última entrada en `CHANGELOG.md`.
   - Último tag de Git (`git tag --sort=-creatordate`).
3. Aplicar la regla de cálculo:
   - Si la última versión pertenece al **mismo `AAAA-MM`**, incrementar `NN` en `+1` con dos dígitos (`01` → `02`, `09` → `10`).
   - Si es un **mes o año nuevo** (o no existe versión previa con formato `AAAA-MM-NN`), iniciar en `AAAA-MM-01`.
4. Verificar que `vAAAA-MM-NN` no exista ya en `VERSION`, `CHANGELOG.md`, `git tag` ni en GitHub Releases (`gh release view vAAAA-MM-NN`).

## Paso 3: Sincronizar la versión en el proyecto

Actualizar la versión sin alterar funcionalidades:

1. **`VERSION`** (raíz del proyecto): crear o actualizar con `AAAA-MM-NN` (ej. `2026-12-01`).
2. **`Cargo.toml`** (opcional): actualizar `version` solo si corresponde incrementar la versión SemVer (ej. `0.2.0`), manteniendo formato SemVer válido para Cargo.

## Paso 4: Actualizar `CHANGELOG.md`

1. Si `CHANGELOG.md` no existe, crearlo con encabezado `# Changelog`.
2. Insertar la nueva versión **al inicio** del historial (sin sobrescribir ni borrar versiones anteriores) con esta estructura:

```markdown
## [AAAA-MM-NN] - AAAA-MM-DD HH:MM

- **Responsable:** <nombre obtenido de `git config user.name`>
- **Archivos modificados:** `src/ui/app.rs`, `src/ui/paint.rs`

### Added
- Descripción real del cambio.

### Changed
- Descripción real del cambio.

### Fixed
- Descripción real del cambio.
```

*(Incluir solo las subsecciones con cambios reales: `Added`, `Changed`, `Fixed`, `Removed`, `Security`. No inventar ni exagerar cambios).*

## Paso 5: Validación técnica y compilación del `.exe` de producción

Ejecutar todas las validaciones antes de hacer staging, commit o release:

1. **Verificación y pruebas unitarias**:
   ```powershell
   cargo check --message-format=short && cargo test
   ```
2. **Compilación de producción (`--release`)**:
   ```powershell
   cargo build --release
   ```
3. **Verificar el binario generado**: confirmar que `target\release\piruwamp.exe` existe y tiene tamaño válido:
   ```powershell
   Get-Item target\release\piruwamp.exe | Select-Object Name, Length, LastWriteTime
   ```
4. **Consistencia de versión**: confirmar que `VERSION` y el encabezado más reciente de `CHANGELOG.md` coinciden exactamente con `AAAA-MM-NN`.
5. **Si cualquier paso falla**, detener el proceso de inmediato, reportar el error y **no** ejecutar commit, push ni `gh release create`.

## Paso 6: Staging, Commit, Tag y Push

1. **Git Add selectivo**: agregar únicamente los archivos verificados del proyecto junto con `VERSION` y `CHANGELOG.md`.
   - **Prohibido** usar `git add .` o `git add -A` sin inspección previa.
   - Revisar `git status --short` tras el staging para confirmar que no haya archivos sensibles ni carpetas excluidas.
2. **Git Commit**:
   ```text
   release: AAAA-MM-NN - resumen breve de los cambios
   ```
3. **Git Tag anotado**:
   ```powershell
   git tag -a vAAAA-MM-NN -m "Release AAAA-MM-NN"
   ```
4. **Git Push**:
   ```powershell
   git push origin <rama-actual> --follow-tags
   ```
   - **Nunca** cambiar de rama automáticamente, **nunca** usar `--force`, **nunca** ejecutar `git reset --hard` ni reescribir historial.
   - Si el push falla por conflictos o rechazo del remoto, detenerse y reportarlo sin forzar.

## Paso 7: Empaquetar ZIP portable y publicar Release en GitHub con `gh` CLI

1. Crear un paquete ZIP limpio en `$env:TEMP` (`PiruWamp-vAAAA-MM-NN-win64.zip`) con exactamente:
   - `piruwamp.exe` (desde `target\release\piruwamp.exe`).
   - `etc/` (copia limpia de `etc/`, excluyendo archivos locales de la máquina: `config.conf`, `ssl/`, `temp/` y `apache2/sites-enabled/auto.*.conf`).
   - `www/index.php` (únicamente `index.php`, nunca proyectos locales dentro de `www/`).

   ```powershell
   $ver = "AAAA-MM-NN"
   $stage = Join-Path $env:TEMP "piruwamp-release-$ver"
   $zipPath = Join-Path $env:TEMP "PiruWamp-v$ver-win64.zip"
   Remove-Item $stage, $zipPath -Recurse -Force -ErrorAction SilentlyContinue
   New-Item -ItemType Directory -Force -Path $stage, (Join-Path $stage "www") | Out-Null

   Copy-Item "target\release\piruwamp.exe" (Join-Path $stage "piruwamp.exe") -Force
   Copy-Item "www\index.php" (Join-Path $stage "www\index.php") -Force
   Copy-Item "etc" (Join-Path $stage "etc") -Recurse -Force

   # Limpiar artefactos locales de etc/
   Remove-Item (Join-Path $stage "etc\config.conf"), (Join-Path $stage "etc\ssl"), (Join-Path $stage "etc\temp") -Recurse -Force -ErrorAction SilentlyContinue
   Get-ChildItem (Join-Path $stage "etc\apache2\sites-enabled") -Filter "auto.*.conf" -ErrorAction SilentlyContinue | Remove-Item -Force

   Compress-Archive -Path "$stage\*" -DestinationPath $zipPath -Force
   Get-Item $zipPath | Select-Object Name, Length
   ```

2. Preparar las notas de la release con exactamente el contenido de la nueva entrada de `CHANGELOG.md` en `$env:TEMP\piruwamp-release-notes.md`.
3. Crear la release y subir el ZIP directamente con `gh` CLI:
   ```powershell
   gh release create "v$ver" $zipPath `
     --title "PiruWamp v$ver" `
     --notes-file "$env:TEMP\piruwamp-release-notes.md"
   ```
4. Limpiar los archivos temporales (`$stage`, `$zipPath` y `$env:TEMP\piruwamp-release-notes.md`).
5. Capturar la URL de la release creada para mostrarla en el resumen final.

## Paso 8: Resumen final

Presentar al usuario un resumen compacto con:

| Campo | Valor |
| --- | --- |
| **Versión anterior** | `...` |
| **Nueva versión** | `AAAA-MM-NN` |
| **Fecha y hora** | `AAAA-MM-DD HH:MM` |
| **Validaciones (`cargo check && cargo test`)** | OK / Error |
| **Paquete ZIP** | `PiruWamp-vAAAA-MM-NN-win64.zip` (`X.XX MB`) |
| **Rama** | `<rama>` |
| **Commit** | `<hash corto>` |
| **Tag** | `vAAAA-MM-NN` |
| **Estado del push** | Subido / Pendiente |
| **GitHub Release** | URL de la release |

Seguido de una lista breve (2–5 puntos) con los cambios incluidos en la release.

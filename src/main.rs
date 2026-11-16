#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod managers;
mod services;
mod ui;

use std::path::PathBuf;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenEventW, SetEvent};

use crate::core::config::config;
use crate::core::logger::logger;
use crate::core::utils::{elevate_self, is_admin, to_wide};
use crate::ui::app::PiruWampApp;

fn resolve_icon_path() -> Option<PathBuf> {
    let root = &config().wamp_root;
    let candidates = [
        root.join("assets").join("icon.ico"),
        root.join("icon.ico"),
        root.join("core").join("img").join("icon.ico"),
    ];
    candidates.into_iter().find(|p| p.exists())
}

fn load_egui_icon(path: Option<&PathBuf>) -> Option<egui::IconData> {
    let img = if let Some(p) = path {
        image::open(p).ok()?
    } else {
        image::load_from_memory(include_bytes!("../assets/icon.ico")).ok()?
    }
    .to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        logger().log(&format!("Panico no controlado: {}", info), "CRASH");
    }));

    if !is_admin() {
        elevate_self();
        return;
    }

    // Control de instancia unica
    let mutex_name = to_wide("PiruWampSingleInstanceMutex");
    let mutex_handle = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
    let already_exists = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
    if already_exists {
        let event_name = to_wide("PiruWampShowWindowEvent");
        unsafe {
            let ev = OpenEventW(0x0002, 0, event_name.as_ptr());
            if !ev.is_null() {
                SetEvent(ev);
                CloseHandle(ev);
            }
            if !mutex_handle.is_null() {
                CloseHandle(mutex_handle);
            }
        }
        return;
    }

    let args: Vec<String> = std::env::args().collect();
    let start_minimized = args.iter().any(|a| a == "--minimized" || a == "--tray");

    logger().log("Iniciando aplicacion PiruWamp (Rust)...", "System");

    let icon_path = resolve_icon_path();
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([660.0, 600.0])
        .with_resizable(false)
        .with_title("PiruWamp");

    if let Some(icon_data) = load_egui_icon(icon_path.as_ref()) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon_data));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let icon_for_tray = icon_path.clone();
    let res = eframe::run_native(
        "PiruWamp",
        native_options,
        Box::new(move |cc| Ok(Box::new(PiruWampApp::new(cc, icon_for_tray, start_minimized)))),
    );

    if let Err(e) = res {
        logger().log(&format!("Error ejecutando interfaz grafica: {}", e), "CRASH");
    }

    if !mutex_handle.is_null() {
        unsafe { CloseHandle(mutex_handle) };
    }
}

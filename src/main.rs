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
use crate::core::utils::to_wide;
use crate::managers::hosts::HostsManager;
use crate::managers::vhost::VHostManager;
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

fn main() {
    std::panic::set_hook(Box::new(|info| {
        logger().log(&format!("Panico no controlado: {}", info), "CRASH");
    }));

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--sync-hosts") {
        let projects = VHostManager::list_projects();
        let _ = HostsManager::sync_hosts(&projects, false);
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

    let start_minimized = args.iter().any(|a| a == "--minimized" || a == "--tray");

    logger().log("Iniciando aplicacion PiruWamp (Rust + Win32)...", "System");

    let icon_path = resolve_icon_path();
    PiruWampApp::run(icon_path, start_minimized);

    if !mutex_handle.is_null() {
        unsafe { CloseHandle(mutex_handle) };
    }
}

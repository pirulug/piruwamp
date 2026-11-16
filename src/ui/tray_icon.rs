use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};
use std::thread::{self, JoinHandle};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW, LoadImageW,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow,
    SetMenuDefaultItem, TrackPopupMenu, TranslateMessage, HICON, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTSIZE, LR_LOADFROMFILE, MF_SEPARATOR, MF_STRING, MSG, TPM_LEFTALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_NULL, WM_RBUTTONUP, WM_USER,
    WNDCLASSEXW,
};
use crate::core::logger::logger;
use crate::core::utils::to_wide;

const WM_TRAYICON: u32 = WM_USER + 20;
const ID_SHOW: usize = 1001;
const ID_TOGGLE_APACHE: usize = 1002;
const ID_TOGGLE_MARIADB: usize = 1003;
const ID_OPEN_LOCALHOST: usize = 1004;
const ID_OPEN_PHPMYADMIN: usize = 1005;
const ID_EXIT: usize = 1006;

#[derive(Clone, Copy, Debug)]
pub enum TrayCommand {
    Show,
    ToggleApache,
    ToggleMariaDb,
    OpenLocalhost,
    OpenPhpMyAdmin,
    Exit,
}

pub const WM_TRAY_WAKE: u32 = WM_USER + 21;

struct TraySharedState {
    tx: Sender<TrayCommand>,
    main_hwnd: Arc<AtomicIsize>,
    apache_running: Arc<AtomicBool>,
    mariadb_running: Arc<AtomicBool>,
    hicon: isize,
    owns_icon: bool,
    nid_added: AtomicBool,
    wm_taskbar_created: u32,
}

static TRAY_STATE: OnceLock<Arc<TraySharedState>> = OnceLock::new();

pub struct TrayIconManager {
    icon_path: Option<PathBuf>,
    hwnd: Arc<std::sync::Mutex<isize>>,
    nid_added: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    state: Arc<TraySharedState>,
}

impl TrayIconManager {
    pub fn new(
        icon_path: Option<PathBuf>,
        tx: Sender<TrayCommand>,
        main_hwnd: Arc<AtomicIsize>,
        apache_running: Arc<AtomicBool>,
        mariadb_running: Arc<AtomicBool>,
    ) -> Self {
        let wm_taskbar_created = unsafe {
            let name = to_wide("TaskbarCreated");
            RegisterWindowMessageW(name.as_ptr())
        };

        let (hicon, owns_icon) = Self::load_icon(icon_path.as_ref());
        let state = Arc::new(TraySharedState {
            tx,
            main_hwnd,
            apache_running,
            mariadb_running,
            hicon: hicon as isize,
            owns_icon,
            nid_added: AtomicBool::new(false),
            wm_taskbar_created,
        });
        let _ = TRAY_STATE.set(state.clone());

        Self {
            icon_path,
            hwnd: Arc::new(std::sync::Mutex::new(0)),
            nid_added: Arc::new(AtomicBool::new(false)),
            thread: None,
            state,
        }
    }

    pub fn is_active(&self) -> bool {
        self.state.nid_added.load(Ordering::SeqCst) || self.nid_added.load(Ordering::SeqCst)
    }

    pub fn start(&mut self) {
        if self.thread.is_some() {
            return;
        }
        let _ = &self.icon_path;
        let hwnd_store = self.hwnd.clone();
        let state = self.state.clone();
        let ready = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let ready_clone = ready.clone();

        let handle = thread::spawn(move || unsafe {
            let hinstance = GetModuleHandleW(std::ptr::null());
            let class_name = to_wide("PiruWampRustTrayClass");
            let window_name = to_wide("PiruWampRustTrayWindow");

            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinstance,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: std::ptr::null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                window_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null(),
            );

            if let Ok(mut g) = hwnd_store.lock() {
                *g = hwnd as isize;
            }

            if !hwnd.is_null() {
                add_tray_icon(hwnd, &state);
            } else {
                logger().log("No se pudo crear la ventana de bandeja del sistema.", "Tray");
            }

            {
                let (lock, cvar) = &*ready_clone;
                if let Ok(mut done) = lock.lock() {
                    *done = true;
                    cvar.notify_all();
                }
            }

            if !hwnd.is_null() {
                let mut msg: MSG = zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                remove_tray_icon(hwnd, &state);
            }

            if state.owns_icon && state.hicon != 0 {
                DestroyIcon(state.hicon as HICON);
            }
        });

        let (lock, cvar) = &*ready;
        if let Ok(done) = lock.lock() {
            let _ = cvar.wait_timeout_while(done, std::time::Duration::from_secs(2), |d| !*d);
        }
        self.thread = Some(handle);
    }

    pub fn stop(&mut self) {
        let hwnd_val = self.hwnd.lock().map(|g| *g).unwrap_or(0);
        if hwnd_val != 0 {
            unsafe {
                PostMessageW(hwnd_val as HWND, WM_CLOSE, 0, 0);
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }

    pub fn show_notification(&self, title: &str, message: &str) {
        let hwnd_val = self.hwnd.lock().map(|g| *g).unwrap_or(0);
        if hwnd_val == 0 || !self.is_active() {
            return;
        }
        unsafe {
            let mut nid = build_nid(hwnd_val as HWND, &self.state, NIF_INFO);
            copy_wide_into(&mut nid.szInfoTitle, title);
            copy_wide_into(&mut nid.szInfo, message);
            nid.dwInfoFlags = NIIF_INFO;
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn load_icon(icon_path: Option<&PathBuf>) -> (HICON, bool) {
        if let Some(path) = icon_path {
            if path.exists() {
                let wide = to_wide(&path.to_string_lossy());
                let h = unsafe {
                    LoadImageW(
                        std::ptr::null_mut(),
                        wide.as_ptr(),
                        IMAGE_ICON,
                        0,
                        0,
                        LR_LOADFROMFILE | LR_DEFAULTSIZE,
                    )
                };
                if !h.is_null() {
                    return (h as HICON, true);
                }
            }
        }
        let h = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) };
        (h, false)
    }
}

fn copy_wide_into(dst: &mut [u16], text: &str) {
    let encoded: Vec<u16> = text.encode_utf16().collect();
    let max_len = dst.len().saturating_sub(1);
    let n = encoded.len().min(max_len);
    dst[..n].copy_from_slice(&encoded[..n]);
    dst[n] = 0;
}

unsafe fn build_nid(hwnd: HWND, state: &TraySharedState, flags: u32) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = flags;
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = state.hicon as HICON;
    copy_wide_into(&mut nid.szTip, "PiruWamp");
    nid
}

unsafe fn add_tray_icon(hwnd: HWND, state: &TraySharedState) {
    let nid = build_nid(hwnd, state, NIF_MESSAGE | NIF_ICON | NIF_TIP);
    if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
        state.nid_added.store(true, Ordering::SeqCst);
    }
}

unsafe fn remove_tray_icon(hwnd: HWND, state: &TraySharedState) {
    if !state.nid_added.swap(false, Ordering::SeqCst) {
        return;
    }
    let mut nid: NOTIFYICONDATAW = zeroed();
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn show_context_menu(hwnd: HWND, state: &TraySharedState) {
    let hmenu = CreatePopupMenu();
    if hmenu.is_null() {
        return;
    }

    let apache_on = state.apache_running.load(Ordering::SeqCst);
    let mariadb_on = state.mariadb_running.load(Ordering::SeqCst);

    let lbl_show = to_wide("Abrir PiruWamp");
    let lbl_apache = to_wide(if apache_on { "Detener Apache" } else { "Iniciar Apache" });
    let lbl_mariadb = to_wide(if mariadb_on { "Detener MariaDB" } else { "Iniciar MariaDB" });
    let lbl_localhost = to_wide("Abrir Localhost");
    let lbl_pma = to_wide("Abrir phpMyAdmin");
    let lbl_exit = to_wide("Salir");

    AppendMenuW(hmenu, MF_STRING, ID_SHOW, lbl_show.as_ptr());
    SetMenuDefaultItem(hmenu, ID_SHOW as u32, 0);
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(hmenu, MF_STRING, ID_TOGGLE_APACHE, lbl_apache.as_ptr());
    AppendMenuW(hmenu, MF_STRING, ID_TOGGLE_MARIADB, lbl_mariadb.as_ptr());
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(hmenu, MF_STRING, ID_OPEN_LOCALHOST, lbl_localhost.as_ptr());
    AppendMenuW(hmenu, MF_STRING, ID_OPEN_PHPMYADMIN, lbl_pma.as_ptr());
    AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(hmenu, MF_STRING, ID_EXIT, lbl_exit.as_ptr());

    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        hmenu,
        TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        std::ptr::null(),
    ) as usize;
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(hmenu);

    let action = match cmd {
        ID_SHOW => Some(TrayCommand::Show),
        ID_TOGGLE_APACHE => Some(TrayCommand::ToggleApache),
        ID_TOGGLE_MARIADB => Some(TrayCommand::ToggleMariaDb),
        ID_OPEN_LOCALHOST => Some(TrayCommand::OpenLocalhost),
        ID_OPEN_PHPMYADMIN => Some(TrayCommand::OpenPhpMyAdmin),
        ID_EXIT => Some(TrayCommand::Exit),
        _ => None,
    };

    if let Some(a) = action {
        let _ = state.tx.send(a);
        let target = state.main_hwnd.load(Ordering::SeqCst);
        if target != 0 {
            PostMessageW(target as HWND, WM_TRAY_WAKE, 0, 0);
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(state) = TRAY_STATE.get() {
        if msg == WM_TRAYICON {
            let event = (lparam as u32) & 0xFFFF;
            if event == WM_LBUTTONDBLCLK {
                let _ = state.tx.send(TrayCommand::Show);
                let target = state.main_hwnd.load(Ordering::SeqCst);
                if target != 0 {
                    PostMessageW(target as HWND, WM_TRAY_WAKE, 0, 0);
                }
                return 0;
            } else if event == WM_RBUTTONUP {
                show_context_menu(hwnd, state);
                return 0;
            }
        } else if msg == state.wm_taskbar_created {
            add_tray_icon(hwnd, state);
            return 0;
        } else if msg == WM_CLOSE {
            remove_tray_icon(hwnd, state);
            DestroyWindow(hwnd);
            return 0;
        } else if msg == WM_DESTROY {
            remove_tray_icon(hwnd, state);
            PostQuitMessage(0);
            return 0;
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

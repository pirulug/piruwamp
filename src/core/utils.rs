use std::ffi::OsStr;
use std::net::TcpListener;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const CREATE_NO_WINDOW: u32 = 0x08000000;

pub fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn run_self_elevated_sync(arg: &str) -> bool {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return false,
    };
    let op = to_wide("runas");
    let file = to_wide(&exe.to_string_lossy());
    let params = to_wide(arg);

    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            0, // SW_HIDE
        )
    };
    if (res as isize) > 32 {
        std::thread::sleep(std::time::Duration::from_millis(600));
        return true;
    }
    false
}

pub fn silent_command<S: AsRef<OsStr>>(program: S) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn is_port_in_use(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_err()
}

pub fn open_path_in_shell(path: &str) {
    let op = to_wide("open");
    let file = to_wide(path);
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn find_notepad_plus_plus() -> Option<std::path::PathBuf> {
    let mut candidates = vec![
        std::path::PathBuf::from(r"C:\Program Files\Notepad++\notepad++.exe"),
        std::path::PathBuf::from(r"C:\Program Files (x86)\Notepad++\notepad++.exe"),
    ];
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        candidates.push(
            std::path::PathBuf::from(local_app)
                .join("Programs")
                .join("Notepad++")
                .join("notepad++.exe"),
        );
    }
    candidates.into_iter().find(|p| p.exists())
}

pub fn open_file_in_editor(path: &str, editor: &str) -> Result<(), String> {
    if editor.eq_ignore_ascii_case("notepad++") {
        if let Some(exe) = find_notepad_plus_plus() {
            if std::process::Command::new(exe).arg(path).spawn().is_ok() {
                return Ok(());
            }
        } else if std::process::Command::new("notepad++.exe")
            .arg(path)
            .spawn()
            .is_ok()
        {
            return Ok(());
        }
        let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
        return Err(
            "No se encontro Notepad++ instalado. Se abrio el archivo con el Bloc de notas."
                .to_string(),
        );
    }

    if std::process::Command::new("notepad.exe")
        .arg(path)
        .spawn()
        .is_err()
    {
        open_path_in_shell(path);
    }
    Ok(())
}

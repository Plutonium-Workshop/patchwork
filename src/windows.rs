//! Windows integration: theme detection, toast notifications, single-instance handling,
//! `patchwork://` deep links, external editors and shell helpers.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub const APP_USER_MODEL_ID: &str = "Patchwork.Patchwork.Desktop";
const MUTEX_NAME: &str = "Local\\Patchwork.SingleInstance.Mutex";

// ---------- System theme ----------

/// Reads the Windows "app mode" setting (`AppsUseLightTheme`). Defaults to dark.
pub fn system_prefers_dark() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    match hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") {
        Ok(key) => {
            let light: u32 = key.get_value("AppsUseLightTheme").unwrap_or(0);
            light == 0
        }
        Err(_) => true,
    }
}

// ---------- AppUserModelID ----------

pub fn set_app_user_model_id() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        let wide: Vec<u16> = APP_USER_MODEL_ID.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let _ = SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
        }
    }
}

// ---------- Notifications ----------

/// Shows a native Windows toast notification. Failures are returned so the caller can log
/// them; the caller must never claim a notification was displayed when this returns Err.
pub fn notify(title: &str, body: &str) -> Result<(), String> {
    let toast = tauri_winrt_notification::Toast::new(APP_USER_MODEL_ID)
        .title(title)
        .text1(body);
    toast.show().map_err(|e| format!("{e}"))
}

// ---------- Single instance ----------

/// Held for the lifetime of the process. Dropping releases the single-instance mutex.
pub struct InstanceGuard {
    #[cfg(windows)]
    handle: isize,
}

#[cfg(windows)]
unsafe impl Send for InstanceGuard {}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Foundation::CloseHandle;
            unsafe {
                if self.handle != 0 {
                    CloseHandle(self.handle as _);
                }
            }
        }
    }
}

/// Returns `Some(guard)` when this is the first Patchwork instance, or `None` when another
/// instance is already running.
pub fn acquire_single_instance() -> Option<InstanceGuard> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let wide: Vec<u16> = MUTEX_NAME.encode_utf16().chain(std::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 1, wide.as_ptr()) };
        let err = unsafe { GetLastError() };
        if handle.is_null() {
            return None;
        }
        if err == ERROR_ALREADY_EXISTS {
            use windows_sys::Win32::Foundation::CloseHandle;
            unsafe {
                CloseHandle(handle);
            }
            return None;
        }
        Some(InstanceGuard { handle: handle as isize })
    }
    #[cfg(not(windows))]
    {
        Some(InstanceGuard {})
    }
}

/// Hands an argument to the running instance through the inbox file and returns true when
/// the hand-off succeeded.
pub fn forward_to_running_instance(arg: &str) -> bool {
    let path = crate::util::deep_link_inbox();
    let line = if arg.trim().is_empty() { "focus".to_string() } else { arg.trim().to_string() };
    use std::io::Write;
    match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(mut f) => writeln!(f, "{line}").is_ok(),
        Err(_) => false,
    }
}

/// Reads and clears pending hand-off messages.
pub fn take_inbox_messages() -> Vec<String> {
    let path = crate::util::deep_link_inbox();
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let _ = std::fs::remove_file(&path);
            text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()
        }
        Err(_) => Vec::new(),
    }
}

// ---------- Deep links ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DeepLink {
    Repo { owner: String, repo: String },
    Issue { owner: String, repo: String, number: u64 },
    PullRequest { owner: String, repo: String, number: u64 },
    Clone { url: String },
    Settings,
    Focus,
}

/// Parses `patchwork://` URLs.
pub fn parse_deep_link(url: &str) -> Option<DeepLink> {
    let url = url.trim();
    if url.eq_ignore_ascii_case("focus") {
        return Some(DeepLink::Focus);
    }
    let rest = url.strip_prefix("patchwork://")?;
    let (before_query, outer_query) = match rest.split_once('?') {
        Some((h, q)) => (h, Some(q)),
        None => (rest, None),
    };
    let (host, path, query) = match before_query.split_once('/') {
        Some((h, p)) => match outer_query {
            Some(q) => (h, p, q),
            None => match p.split_once('?') {
                Some((pp, q)) => (h, pp, q),
                None => (h, p, ""),
            },
        },
        None => (before_query, "", outer_query.unwrap_or("")),
    };
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match host.to_ascii_lowercase().as_str() {
        "repo" if segs.len() >= 2 => Some(DeepLink::Repo { owner: segs[0].to_string(), repo: segs[1].to_string() }),
        "issue" if segs.len() >= 3 => Some(DeepLink::Issue { owner: segs[0].to_string(), repo: segs[1].to_string(), number: segs[2].parse().ok()? }),
        "pr" | "pull" if segs.len() >= 3 => Some(DeepLink::PullRequest { owner: segs[0].to_string(), repo: segs[1].to_string(), number: segs[2].parse().ok()? }),
        "clone" => {
            let pairs: Vec<(String, String)> = query
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_string(), urlencoding::decode(v).map(|s| s.into_owned()).unwrap_or_else(|_| v.to_string())))
                .collect();
            pairs.into_iter().find(|(k, _)| k == "url").map(|(_, v)| DeepLink::Clone { url: v })
        }
        "settings" => Some(DeepLink::Settings),
        _ => None,
    }
}

/// Registers the `patchwork://` protocol handler under HKCU for the current executable.
pub fn register_protocol_handler() -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
    use winreg::RegKey;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Classes\patchwork")
        .map_err(|e| format!("Could not register patchwork:// protocol: {e}"))?;
    let _ = key.set_value("", &"URL:Patchwork Protocol");
    let _ = key.set_value("URL Protocol", &"");
    let _ = key.set_value("FriendlyTypeName", &"Patchwork Deep Link");
    let (cmd_key, _) = key
        .create_subkey(r"shell\open\command")
        .map_err(|e| format!("Could not register protocol command: {e}"))?;
    let command = format!("\"{exe}\" \"%1\"");
    let _ = cmd_key.set_value("", &command);
    // Also register the AppUserModelID so toasts and the taskbar use Patchwork's identity
    // and icon. The installer copies icon.ico beside the executable.
    if let Ok((aumid_key, _)) = hkcu.create_subkey(r"Software\Classes\AppUserModelId\Patchwork.Patchwork.Desktop") {
        let _ = aumid_key.set_value("DisplayName", &"Patchwork");
        let exe_path = PathBuf::from(exe.as_ref());
        let icon_path = exe_path
            .parent()
            .map(|dir| dir.join("icon.ico"))
            .filter(|path| path.exists())
            .unwrap_or_else(|| exe_path.clone());
        let _ = aumid_key.set_value("IconResource", &format!("{},0", icon_path.display()));
    }
    let _ = KEY_WRITE;
    Ok(())
}

// ---------- Taskbar / window icons ----------

#[cfg(windows)]
const WM_SETICON: u32 = 0x0080;
#[cfg(windows)]
const ICON_SMALL: usize = 0;
#[cfg(windows)]
const ICON_BIG: usize = 1;

/// Finds an icon entry in the embedded ICO file for the requested size.
#[cfg(windows)]
fn ico_entry(bytes: &'static [u8], target: u32) -> Option<(&'static [u8], u32)> {
    if bytes.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let mut best: Option<(u32, u32, usize, usize)> = None;
    for index in 0..count {
        let offset = 6 + index * 16;
        if offset + 16 > bytes.len() {
            break;
        }
        let width = if bytes[offset] == 0 { 256u32 } else { bytes[offset] as u32 };
        let height = if bytes[offset + 1] == 0 { 256u32 } else { bytes[offset + 1] as u32 };
        let length = u32::from_le_bytes([
            bytes[offset + 8],
            bytes[offset + 9],
            bytes[offset + 10],
            bytes[offset + 11],
        ]) as usize;
        let data_offset = u32::from_le_bytes([
            bytes[offset + 12],
            bytes[offset + 13],
            bytes[offset + 14],
            bytes[offset + 15],
        ]) as usize;
        if length == 0 || data_offset + length > bytes.len() {
            continue;
        }
        let size = width.max(height);
        let diff = size.abs_diff(target);
        let better = match best {
            None => true,
            Some((best_diff, best_size, _, _)) => diff < best_diff || (diff == best_diff && size > best_size),
        };
        if better {
            best = Some((diff, size, data_offset, length));
        }
    }
    best.map(|(_, size, data_offset, length)| (&bytes[data_offset..data_offset + length], size))
}

#[cfg(windows)]
struct WindowSearch {
    pid: u32,
    hwnd: isize,
}

#[cfg(windows)]
unsafe extern "system" fn find_window_proc(hwnd: windows_sys::Win32::Foundation::HWND, lparam: isize) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible};
    let search = &mut *(lparam as *mut WindowSearch);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == search.pid && IsWindowVisible(hwnd) != 0 {
        search.hwnd = hwnd as isize;
        return 0;
    }
    1
}

#[cfg(windows)]
unsafe fn load_icon_file(path: &Path, size: i32) -> windows_sys::Win32::Foundation::HANDLE {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::LoadImageW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    LoadImageW(std::ptr::null_mut(), wide.as_ptr(), 1, size, size, 0x0010)
}

/// Sets both the small and large window icons so Windows 11 shows the Patchwork mark on the
/// taskbar instead of the generic Windows icon. Returns true once the icon is applied.
pub fn apply_window_icon() -> bool {
    #[cfg(windows)]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::System::Threading::GetCurrentProcessId;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateIconFromResourceEx, EnumWindows, SendMessageW,
        };
        static APPLIED: AtomicBool = AtomicBool::new(false);
        if APPLIED.load(Ordering::Relaxed) {
            return true;
        }
        const ICON_BYTES: &[u8] = include_bytes!("../brandkit/app-icons/patchwork.ico");
        unsafe {
            let mut search = WindowSearch {
                pid: GetCurrentProcessId(),
                hwnd: 0,
            };
            EnumWindows(Some(find_window_proc), &mut search as *mut WindowSearch as isize);
            if search.hwnd == 0 {
                return false;
            }
            let hwnd = search.hwnd as HWND;
            let mut applied = false;
            for (target, kind) in [(256u32, ICON_BIG), (32u32, ICON_SMALL)] {
                if let Some((data, size)) = ico_entry(ICON_BYTES, target) {
                    let hicon = CreateIconFromResourceEx(
                        data.as_ptr(),
                        data.len() as u32,
                        1,
                        0x00030000,
                        size as i32,
                        size as i32,
                        0,
                    );
                    if !hicon.is_null() {
                        SendMessageW(hwnd, WM_SETICON, kind, hicon as isize);
                        applied = true;
                    }
                }
            }
            if !applied {
                let exe = std::env::current_exe().ok();
                let candidates = [
                    exe.as_ref().and_then(|exe| exe.parent()).map(|dir| dir.join("icon.ico")),
                    Some(PathBuf::from("assets").join("icon.ico")),
                ];
                if let Some(path) = candidates.into_iter().flatten().find(|path| path.exists()) {
                    for (size, kind) in [(256i32, ICON_BIG), (32i32, ICON_SMALL)] {
                        let hicon = load_icon_file(&path, size);
                        if !hicon.is_null() {
                            SendMessageW(hwnd, WM_SETICON, kind, hicon as isize);
                            applied = true;
                        }
                    }
                }
            }
            if applied {
                APPLIED.store(true, Ordering::Relaxed);
            }
            applied
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// Extracts a `patchwork://` URL from process arguments.
pub fn deep_link_from_args<I: IntoIterator<Item = String>>(args: I) -> Option<String> {
    args.into_iter().find(|a| a.to_ascii_lowercase().starts_with("patchwork://"))
}

// ---------- External editors & shells ----------

/// Opens `path` in the configured external editor (or a sensible default).
pub fn open_in_editor(path: &Path, editor_setting: &str) -> Result<(), String> {
    let setting = editor_setting.trim();
    let (program, mut args): (String, Vec<String>) = if setting.is_empty() {
        let mut chosen: Option<(String, Vec<String>)> = None;
        for candidate in ["code", "cursor", "subl", "idea"] {
            if let Some(exe) = crate::util::find_executable(candidate) {
                chosen = Some((exe.to_string_lossy().into_owned(), Vec::new()));
                break;
            }
        }
        match chosen {
            Some(c) => c,
            None => {
                // Fall back to the VS Code install location, then Notepad.
                let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
                let code_exe = PathBuf::from(&local).join(r"Programs\Microsoft VS Code\Code.exe");
                if code_exe.exists() {
                    (code_exe.to_string_lossy().into_owned(), Vec::new())
                } else {
                    ("notepad.exe".to_string(), Vec::new())
                }
            }
        }
    } else {
        let mut parts = setting.split_whitespace();
        let first = parts.next().unwrap_or("notepad.exe").to_string();
        let rest: Vec<String> = parts.map(|s| s.to_string()).collect();
        (first, rest)
    };
    let path_str = path.to_string_lossy().into_owned();
    let program_path = if program.contains('\\') || program.contains('/') {
        PathBuf::from(&program)
    } else {
        crate::util::find_executable(&program).unwrap_or_else(|| PathBuf::from(&program))
    };
    let mut replaced = false;
    for a in args.iter_mut() {
        if a.contains("{path}") {
            *a = a.replace("{path}", &path_str);
            replaced = true;
        }
    }
    if !replaced {
        args.push(path_str);
    }
    let ext = program_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let result = if ext == "cmd" || ext == "bat" {
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.arg("/C").arg(&program_path).args(&args);
        cmd.spawn()
    } else {
        std::process::Command::new(&program_path).args(&args).spawn()
    };
    result
        .map(|_| ())
        .map_err(|e| format!("Could not start editor '{}': {e}", program_path.display()))
}

/// Returns the first VS Code executable found in the default Windows install folders.
pub fn vscode_from_install_dirs(local_app_data: Option<PathBuf>, program_files: Option<PathBuf>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(local) = local_app_data {
        candidates.push(local.join(r"Programs\Microsoft VS Code\Code.exe"));
    }
    if let Some(pf) = program_files {
        candidates.push(pf.join(r"Microsoft VS Code\Code.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Detects a VS Code installation: the default install folders first, then the `code`
/// launcher on PATH.
pub fn detect_vscode() -> Option<PathBuf> {
    if let Some(exe) = vscode_from_install_dirs(
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
        std::env::var_os("ProgramFiles").map(PathBuf::from),
    ) {
        return Some(exe);
    }
    find_vscode_on_path()
}

#[cfg(windows)]
fn find_vscode_on_path() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| find_vscode_in_path(&path))
}

/// Searches PATH for a Windows-runnable VS Code launcher. VS Code's `bin` folder also
/// ships an extensionless `code` shell script; that script cannot be started on Windows,
/// so only `code.exe`, `code.cmd` and `code.bat` are accepted.
#[cfg(windows)]
fn find_vscode_in_path(path_var: &std::ffi::OsStr) -> Option<PathBuf> {
    for name in ["code.exe", "code.cmd", "code.bat"] {
        for dir in std::env::split_paths(path_var) {
            let full = dir.join(name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn find_vscode_on_path() -> Option<PathBuf> {
    crate::util::find_executable("code")
}

/// Builds the command that opens `path` with the detected VS Code executable.
fn vscode_command(exe: &Path, path: &Path) -> std::process::Command {
    let ext = exe.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut cmd = if ext == "cmd" || ext == "bat" {
        let mut cmd = std::process::Command::new("cmd.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // /S /C needs the whole command wrapped in one extra pair of quotes so quoted
            // paths with spaces (both the shim and the repository) survive parsing.
            cmd.arg("/S").arg("/C");
            cmd.raw_arg(format!("\"\"{}\" \"{}\"\"", exe.display(), path.display()));
        }
        #[cfg(not(windows))]
        {
            cmd.arg("/S").arg("/C").arg(exe).arg(path);
        }
        cmd
    } else {
        let mut cmd = std::process::Command::new(exe);
        cmd.arg(path);
        cmd
    };
    hide_console(&mut cmd);
    cmd
}

/// Opens a repository folder in VS Code.
pub fn open_in_vscode(path: &Path) -> Result<(), String> {
    let exe = detect_vscode().ok_or_else(|| "VS Code was not found on this computer.".to_string())?;
    vscode_command(&exe, path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start VS Code: {e}"))
}

#[cfg(windows)]
fn hide_console(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut std::process::Command) {}

/// Starts an installed web browser to the URL without going through the shell host (used as a fallback).
pub fn open_url_fallback(url: &str) -> Result<(), String> {
    crate::util::open_url(url)
}

/// Returns a short Windows version string for the About panel.
pub fn windows_version() -> String {
    let mutex = OnceLock::new();
    let cached = mutex.get_or_init(|| {
        // Run without a console window so the query never flashes a terminal.
        let mut cmd = std::process::Command::new("cmd.exe");
        cmd.args(["/C", "ver"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let out = cmd.output();
        match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
            Err(_) => String::from("Windows"),
        }
    });
    cached.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vscode_detection_checks_user_and_system_install_folders() {
        let root = std::env::temp_dir().join(format!("patchwork-vscode-test-{}", uuid::Uuid::new_v4()));
        let local = root.join("local");
        let program_files = root.join("program-files");
        assert!(vscode_from_install_dirs(Some(local.clone()), Some(program_files.clone())).is_none());
        assert!(vscode_from_install_dirs(None, None).is_none());

        let local_exe = local
            .join("Programs")
            .join("Microsoft VS Code")
            .join("Code.exe");
        std::fs::create_dir_all(local_exe.parent().unwrap()).unwrap();
        std::fs::write(&local_exe, b"MZ").unwrap();
        assert_eq!(
            vscode_from_install_dirs(Some(local.clone()), Some(program_files.clone())),
            Some(local_exe)
        );

        // Without LOCALAPPDATA, the machine-wide Program Files folder is used.
        let pf_exe = program_files.join("Microsoft VS Code").join("Code.exe");
        std::fs::create_dir_all(pf_exe.parent().unwrap()).unwrap();
        std::fs::write(&pf_exe, b"MZ").unwrap();
        assert_eq!(
            vscode_from_install_dirs(None, Some(program_files.clone())),
            Some(pf_exe)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn vscode_path_detection_prefers_windows_launchers() {
        let root = std::env::temp_dir().join(format!("patchwork-vscode-path-{}", uuid::Uuid::new_v4()));
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        // VS Code's bin folder ships an extensionless POSIX script next to code.cmd; skip it.
        std::fs::write(bin.join("code"), b"#!/bin/sh\n").unwrap();
        let path_var = std::ffi::OsString::from(bin.as_os_str());
        assert!(find_vscode_in_path(&path_var).is_none());

        let shim = bin.join("code.cmd");
        std::fs::write(&shim, b"@echo off\r\n").unwrap();
        assert_eq!(find_vscode_in_path(&path_var), Some(shim));

        let exe = bin.join("code.exe");
        std::fs::write(&exe, b"MZ").unwrap();
        assert_eq!(find_vscode_in_path(&path_var), Some(exe));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(windows)]
    #[test]
    fn vscode_cmd_shim_launches_with_spaces_in_paths() {
        let root = std::env::temp_dir().join(format!("patchwork vscode shim {}", uuid::Uuid::new_v4()));
        let bin = root.join("Program Files").join("Microsoft VS Code").join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let shim = bin.join("code.cmd");
        std::fs::write(&shim, "@echo off\r\necho %~1>\"%~dp0called.txt\"\r\n").unwrap();
        let repo = root.join("My Projects").join("demo repo");
        std::fs::create_dir_all(&repo).unwrap();
        let status = vscode_command(&shim, &repo).status().expect("cmd shim should start");
        assert!(status.success(), "cmd shim exited with {status}");
        let called = std::fs::read_to_string(bin.join("called.txt")).expect("shim should write its argument");
        assert_eq!(called.trim(), repo.to_string_lossy());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn deep_link_parsing() {
        assert_eq!(parse_deep_link("patchwork://repo/acme/app"), Some(DeepLink::Repo { owner: "acme".into(), repo: "app".into() }));
        assert_eq!(parse_deep_link("patchwork://issue/acme/app/42"), Some(DeepLink::Issue { owner: "acme".into(), repo: "app".into(), number: 42 }));
        assert_eq!(parse_deep_link("patchwork://pr/acme/app/7"), Some(DeepLink::PullRequest { owner: "acme".into(), repo: "app".into(), number: 7 }));
        assert_eq!(parse_deep_link("patchwork://settings"), Some(DeepLink::Settings));
        assert_eq!(parse_deep_link("focus"), Some(DeepLink::Focus));
        assert_eq!(
            parse_deep_link("patchwork://clone?url=https%3A%2F%2Fgithub.com%2Facme%2Fapp.git"),
            Some(DeepLink::Clone { url: "https://github.com/acme/app.git".into() })
        );
        assert_eq!(parse_deep_link("https://github.com/acme/app"), None);
        assert_eq!(parse_deep_link("patchwork://issue/acme/app/notanumber"), None);
    }

    #[test]
    fn deep_link_from_process_args() {
        let args = vec!["patchwork.exe".to_string(), "PATCHWORK://repo/a/b".to_string()];
        assert_eq!(deep_link_from_args(args).as_deref(), Some("PATCHWORK://repo/a/b"));
        assert!(deep_link_from_args(vec!["patchwork.exe".to_string()]).is_none());
    }

    #[test]
    fn system_theme_reads_without_panicking() {
        let _ = system_prefers_dark();
    }
}

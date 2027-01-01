//! Applies a downloaded release installer in place. A small hidden PowerShell helper waits
//! for this Patchwork process to exit, runs the installer silently, starts the installed
//! executable again and removes the temporary installer.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Inno Setup uninstall key under HKCU/HKLM (AppId from installer/patchwork.iss plus `_is1`).
const UNINSTALL_KEY: &str = r"{7E2B1F4C-9A3D-4C6E-B0F5-2D8A6C1E4B97}_is1";

pub fn updates_dir() -> PathBuf {
    crate::util::data_dir().join("updates")
}

/// Makes a release asset name safe to use as a local file name.
pub fn safe_file_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' }).collect()
}

/// Removes leftover update files from earlier runs. The log file is kept for diagnostics,
/// and files are left alone while a helper holds the lock file (an update is in progress).
pub fn cleanup_stale_files(dir: &Path) {
    let lock = dir.join("apply-update.lock");
    if lock.exists() {
        match std::fs::OpenOptions::new().write(true).open(&lock) {
            Ok(_) => {
                let _ = std::fs::remove_file(&lock);
            }
            // The helper holds the lock with no sharing: an update is running or waiting.
            Err(_) => return,
        }
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name == "apply-update.ps1" || name.ends_with(".exe") || name.ends_with(".msi") {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Rejects download errors that wrote JSON or HTML into the installer file. EXE installers
/// must start with the DOS `MZ` header; MSI packages must start with the OLE header.
pub(crate) fn validate_installer_file(path: &Path) -> Result<(), String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("Update file could not be opened: {e}"))?;
    let mut header = [0u8; 8];
    let read = file.read(&mut header).map_err(|e| format!("Update file could not be read: {e}"))?;
    let is_msi = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("msi"))
        .unwrap_or(false);
    let valid = if is_msi {
        read == header.len() && header == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
    } else {
        read >= 2 && header[0] == b'M' && header[1] == b'Z'
    };
    if valid {
        Ok(())
    } else {
        Err("The downloaded update file is not a valid Windows installer. Try the update again.".to_string())
    }
}

/// Builds the helper script that runs after Patchwork exits. The script starts with a UTF-8
/// BOM because Windows PowerShell 5.1 otherwise reads BOM-less files as ANSI.
pub fn build_helper_script(installer: &Path, current_exe: &Path, wait_pid: u32, expected_version: &str) -> String {
    let installer = ps_quote(&installer.to_string_lossy());
    let exe = ps_quote(&current_exe.to_string_lossy());
    let app_key = ps_quote(UNINSTALL_KEY);
    let version = ps_quote(expected_version);
    let template = r#"$ErrorActionPreference = 'Stop'
$waitPid = __WAIT_PID__
$installer = __INSTALLER__
$currentExe = __CURRENT_EXE__
$expectedVersion = __EXPECTED_VERSION__
$log = Join-Path $PSScriptRoot 'last-update.log'
function Write-Log([string]$line) { "$(Get-Date -Format o) $line" | Add-Content -LiteralPath $log -Encoding UTF8 }
$lock = Join-Path $PSScriptRoot 'apply-update.lock'
$lockStream = $null
try { $lockStream = [System.IO.File]::Open($lock, [System.IO.FileMode]::Create, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::None) } catch { }
$deadline = (Get-Date).AddSeconds(30)
while ((Get-Process -Id $waitPid -ErrorAction SilentlyContinue) -and ((Get-Date) -lt $deadline)) { Start-Sleep -Milliseconds 200 }
Start-Sleep -Milliseconds 400
Write-Log "starting update $installer"
$code = -1
try {
    if ($installer.ToLowerInvariant().EndsWith('.msi')) {
        $proc = Start-Process -FilePath 'msiexec.exe' -ArgumentList @('/i', ('"' + $installer + '"'), '/qn', '/norestart') -PassThru -Wait -WindowStyle Hidden
    } else {
        $proc = Start-Process -FilePath $installer -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CLOSEAPPLICATIONS') -PassThru -Wait -WindowStyle Hidden
    }
    $code = $proc.ExitCode
    Write-Log "installer finished with exit code $code"
} catch {
    Write-Log "installer failed to run: $($_.Exception.Message)"
}
if ($code -ne 0) {
    try {
        $shell = New-Object -ComObject WScript.Shell
        [void]$shell.Popup("Patchwork could not install the update. Click OK to start Patchwork again in the current version.`nDetails: $log", 0, 'Patchwork update failed', 16)
    } catch { }
}
$appKey = __APP_KEY__
$fallback = $null
$matched = $null
foreach ($root in @('HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall')) {
    $props = Get-ItemProperty -LiteralPath (Join-Path $root $appKey) -ErrorAction SilentlyContinue
    if ($props -and $props.InstallLocation) {
        if (-not $fallback) { $fallback = $props.InstallLocation }
        if ($expectedVersion -and $props.DisplayVersion -and ($props.DisplayVersion -eq $expectedVersion)) {
            $matched = $props.InstallLocation
            break
        }
    }
}
$launch = $currentExe
$chosen = if ($matched) { $matched } else { $fallback }
if ($chosen) {
    $candidate = Join-Path $chosen 'patchwork.exe'
    if (Test-Path -LiteralPath $candidate) { $launch = $candidate }
}
if (Test-Path -LiteralPath $launch) {
    Write-Log "starting $launch"
    try { Start-Process -FilePath $launch } catch { Write-Log "could not start ${launch}: $($_.Exception.Message)" }
} else {
    Write-Log "restart target not found: $launch"
}
if ($lockStream) { $lockStream.Dispose() }
Remove-Item -LiteralPath $lock -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $installer -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -Force -ErrorAction SilentlyContinue
"#;
    let script = template
        .replace("__WAIT_PID__", &wait_pid.to_string())
        .replace("__INSTALLER__", &installer)
        .replace("__CURRENT_EXE__", &exe)
        .replace("__EXPECTED_VERSION__", &version)
        .replace("__APP_KEY__", &app_key);
    format!("\u{feff}{script}")
}

/// Writes the helper script and starts PowerShell hidden. The caller must quit so the helper
/// can replace the executable.
pub fn launch_update(installer: &Path, current_exe: &Path, wait_pid: u32, expected_version: &str) -> Result<PathBuf, String> {
    if !installer.is_file() {
        return Err(format!("Update file not found: {}", installer.display()));
    }
    validate_installer_file(installer)?;
    let dir = installer.parent().map(Path::to_path_buf).unwrap_or_else(updates_dir);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create updates folder: {e}"))?;
    let script_path = dir.join("apply-update.ps1");
    let script = build_helper_script(installer, current_exe, wait_pid, expected_version);
    std::fs::write(&script_path, script).map_err(|e| format!("Could not write the update helper: {e}"))?;
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"]).arg(&script_path);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn().map_err(|e| format!("Could not start the update helper: {e}"))?;
    Ok(script_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_script_waits_and_runs_installer_silently() {
        let script = build_helper_script(Path::new(r"C:\Temp\José's Setup.exe"), Path::new(r"C:\Apps\Patchwork\patchwork.exe"), 4321, "1.2.3");
        assert!(script.starts_with('\u{feff}'), "PowerShell 5.1 needs a UTF-8 BOM");
        assert!(script.contains("$waitPid = 4321"));
        assert!(script.contains(r"$installer = 'C:\Temp\José''s Setup.exe'"));
        assert!(script.contains(r"$currentExe = 'C:\Apps\Patchwork\patchwork.exe'"));
        assert!(script.contains("$expectedVersion = '1.2.3'"));
        assert!(script.contains("Get-Process -Id $waitPid"));
        assert!(script.contains("'/VERYSILENT'"));
        assert!(script.contains("'/SUPPRESSMSGBOXES'"));
        assert!(script.contains("'/NORESTART'"));
        assert!(script.contains("msiexec.exe"));
        assert!(script.contains("DisplayVersion"));
        assert!(script.contains("apply-update.lock"));
        assert!(script.contains("FileShare]::None"));
        assert!(script.contains("installer failed to run"));
        assert!(script.contains("Patchwork update failed"));
        assert!(script.contains("Start-Process -FilePath $launch"));
        assert!(script.contains("Remove-Item -LiteralPath $installer"));
        assert!(script.contains(UNINSTALL_KEY));
    }

    #[cfg(windows)]
    #[test]
    fn helper_script_parses_in_windows_powershell() {
        let dir = std::env::temp_dir().join(format!("patchwork-update-parse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("apply-update.ps1");
        let script = build_helper_script(
            Path::new(r"C:\Temp\José's Setup.exe"),
            Path::new(r"C:\Apps\Patchwork\patchwork.exe"),
            4321,
            "1.2.3",
        );
        // Write bytes directly so the BOM check belongs to build_helper_script, not fs::write.
        std::fs::write(&script_path, script.as_bytes()).unwrap();
        let path = script_path.display().to_string().replace('\'', "''");
        let cmd = format!(
            "$e=$null; $t=$null; [void][System.Management.Automation.Language.Parser]::ParseFile('{path}', [ref]$t, [ref]$e); if ($e) {{ $e | ForEach-Object {{ Write-Output $_.Message }}; exit 1 }}"
        );
        let out = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &cmd]).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            out.status.success(),
            "PowerShell parse failed: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn update_file_name_is_sanitized() {
        assert_eq!(safe_file_name("Patchwork Setup 1.2.3.exe"), "Patchwork_Setup_1.2.3.exe");
        assert_eq!(safe_file_name("Patchwork-Setup-1.2.3.exe"), "Patchwork-Setup-1.2.3.exe");
        assert_eq!(safe_file_name("../bad/name?.msi"), ".._bad_name_.msi");
    }

    #[test]
    fn cleanup_removes_old_update_artifacts_and_keeps_log() {
        let dir = std::env::temp_dir().join(format!("patchwork-update-cleanup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["old-installer.exe", "older.msi", "apply-update.ps1", "apply-update.lock", "last-update.log", "notes.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        cleanup_stale_files(&dir);
        assert!(!dir.join("old-installer.exe").exists());
        assert!(!dir.join("older.msi").exists());
        assert!(!dir.join("apply-update.ps1").exists());
        assert!(!dir.join("apply-update.lock").exists());
        assert!(dir.join("last-update.log").exists());
        assert!(dir.join("notes.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn cleanup_skips_update_files_while_helper_holds_lock() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("patchwork-update-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("new-installer.exe"), b"x").unwrap();
        std::fs::write(dir.join("apply-update.ps1"), b"x").unwrap();
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .share_mode(0)
            .open(dir.join("apply-update.lock"))
            .unwrap();
        cleanup_stale_files(&dir);
        assert!(dir.join("new-installer.exe").exists());
        assert!(dir.join("apply-update.ps1").exists());
        drop(lock);
        cleanup_stale_files(&dir);
        assert!(!dir.join("new-installer.exe").exists());
        assert!(!dir.join("apply-update.ps1").exists());
        assert!(!dir.join("apply-update.lock").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch_update_rejects_missing_installer() {
        let missing = std::env::temp_dir().join("patchwork-missing-update-12345.exe");
        let err = launch_update(&missing, Path::new("patchwork.exe"), 1, "1.2.3").unwrap_err();
        assert!(err.contains("Update file not found"));
    }

    #[test]
    fn installer_signature_is_checked() {
        let dir = std::env::temp_dir().join(format!("patchwork-update-signature-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("setup.exe");
        std::fs::write(&exe, b"MZ\x90\x00fake installer").unwrap();
        assert!(validate_installer_file(&exe).is_ok());
        let bad = dir.join("setup-bad.exe");
        std::fs::write(&bad, br#"{"message":"Not Found"}"#).unwrap();
        assert!(validate_installer_file(&bad).unwrap_err().contains("not a valid Windows installer"));
        let msi = dir.join("setup.msi");
        std::fs::write(&msi, [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0x00]).unwrap();
        assert!(validate_installer_file(&msi).is_ok());
        let bad_msi = dir.join("setup-bad.msi");
        std::fs::write(&bad_msi, b"MZ not an msi").unwrap();
        assert!(validate_installer_file(&bad_msi).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

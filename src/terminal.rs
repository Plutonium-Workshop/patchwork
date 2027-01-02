//! Integrated terminal: real ConPTY sessions via `portable-pty`, VT100 parsing via `vt100`,
//! and a broadcast channel that the iced subscription drains into the UI.

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tokio::sync::broadcast;
use vt100::Parser;

#[derive(Clone, Debug)]
pub enum TermEvent {
    Output(u64, Vec<u8>),
    Exited(u64),
}

static TERM_TX: LazyLock<broadcast::Sender<TermEvent>> = LazyLock::new(|| broadcast::channel(2048).0);

pub fn term_events() -> broadcast::Receiver<TermEvent> {
    TERM_TX.subscribe()
}

fn emit(event: TermEvent) {
    let _ = TERM_TX.send(event);
}

pub struct TerminalSession {
    pub id: u64,
    pub title: String,
    pub cwd: PathBuf,
    pub shell: String,
    pub parser: Arc<Mutex<Parser>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Arc<Mutex<Box<dyn MasterPty + Send>>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    pub alive: Arc<AtomicBool>,
    /// Packed (cols << 16) | rows requested by the renderer; applied on the next tick.
    pub pending_size: Arc<AtomicU32>,
    pub rows: u16,
    pub cols: u16,
    pub scrollback: usize,
    /// Plain-text scrollback history captured as screen rows scroll off the top.
    pub history: Arc<Mutex<TerminalHistory>>,
}

#[derive(Default)]
pub struct TerminalHistory {
    pub lines: Vec<String>,
    pub last_screen: Vec<String>,
}

impl TerminalSession {
    pub fn write(&self, data: &[u8]) {
        if !self.alive.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(data);
            let _ = w.flush();
        }
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        let rows = rows.max(2);
        let cols = cols.max(10);
        if rows == self.rows && cols == self.cols {
            return;
        }
        self.rows = rows;
        self.cols = cols;
        if let Ok(mut p) = self.parser.lock() {
            p.set_size(rows, cols);
        }
        if let Ok(master) = self.master.lock() {
            let _ = master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
    }

    /// Applies a pending resize request from the canvas renderer.
    pub fn apply_pending_resize(&mut self) -> bool {
        let packed = self.pending_size.swap(0, Ordering::Relaxed);
        if packed == 0 {
            return false;
        }
        let cols = (packed >> 16) as u16;
        let rows = (packed & 0xFFFF) as u16;
        if cols == 0 || rows == 0 || (rows == self.rows && cols == self.cols) {
            return false;
        }
        self.resize(rows, cols);
        true
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    pub fn kill(&self) {
        if let Ok(mut c) = self.child.lock() {
            let _ = c.kill();
        }
    }

    pub fn with_screen<T>(&self, f: impl FnOnce(&vt100::Screen) -> T) -> T {
        let mut parser = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let screen = parser.screen();
        f(screen)
    }

    /// Returns captured scrollback lines followed by the visible screen lines.
    pub fn all_lines(&self) -> Vec<String> {
        let current: Vec<String> = {
            let parser = self.parser.lock().unwrap_or_else(|e| e.into_inner());
            let (_, cols) = parser.screen().size();
            parser.screen().rows(0, cols).map(|r| r.trim_end().to_string()).collect()
        };
        let mut lines = self
            .history
            .lock()
            .map(|h| h.lines.clone())
            .unwrap_or_default();
        lines.extend(current);
        lines
    }

    pub fn scroll(&mut self, delta_lines: i32) {
        let mut parser = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let cur = parser.screen().scrollback() as i32;
        let next = (cur + delta_lines).max(0) as usize;
        parser.set_scrollback(next);
        self.scrollback = next;
    }

    pub fn reset_scrollback(&mut self) {
        let mut parser = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        parser.set_scrollback(0);
        self.scrollback = 0;
    }


}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellSpec {
    pub program: String,
    pub args: Vec<String>,
    pub label: String,
}

/// Resolves which shell to run. Precedence: workspace override, user setting, auto-detect.
pub fn resolve_shell(preferred: &str, workspace_override: Option<&str>) -> ShellSpec {
    let chosen = workspace_override
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let p = preferred.trim();
            if p.is_empty() { None } else { Some(p) }
        });
    if let Some(shell) = chosen {
        return spec_for(shell);
    }
    // Auto-detect: PowerShell 7, then Windows PowerShell, then cmd.
    if crate::util::find_executable("pwsh").is_some() {
        return spec_for("pwsh.exe");
    }
    let winps = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    if Path::new(winps).exists() {
        return ShellSpec { program: winps.into(), args: vec!["-NoLogo".into()], label: "PowerShell".into() };
    }
    spec_for("cmd.exe")
}

fn spec_for(shell: &str) -> ShellSpec {
    let lower = shell.to_ascii_lowercase();
    let program = if lower.contains('\\') || lower.contains('/') {
        shell.to_string()
    } else {
        crate::util::find_executable(shell).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| shell.to_string())
    };
    if lower.contains("pwsh") {
        ShellSpec { program, args: vec!["-NoLogo".into()], label: "PowerShell 7".into() }
    } else if lower.contains("powershell") {
        ShellSpec { program, args: vec!["-NoLogo".into()], label: "Windows PowerShell".into() }
    } else if lower.contains("bash") {
        ShellSpec { program, args: vec!["-i".into()], label: "Bash".into() }
    } else if lower.contains("cmd") {
        ShellSpec { program, args: vec![], label: "Command Prompt".into() }
    } else {
        ShellSpec { label: shell.to_string(), program, args: vec![] }
    }
}

/// Shells offered in the terminal shell picker (only those present on this machine).
pub fn available_shells() -> Vec<ShellSpec> {
    let mut list = Vec::new();
    if crate::util::find_executable("pwsh").is_some() {
        list.push(spec_for("pwsh.exe"));
    }
    let winps = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
    if Path::new(winps).exists() {
        list.push(spec_for(winps));
    }
    if crate::util::find_executable("cmd").is_some() {
        list.push(spec_for("cmd.exe"));
    }
    for candidate in [r"C:\Program Files\Git\bin\bash.exe", r"C:\Program Files\Git\usr\bin\bash.exe"] {
        if Path::new(candidate).exists() {
            list.push(spec_for(candidate));
            break;
        }
    }
    list
}

/// Spawns a new PTY session in `cwd`.
pub fn spawn_session(id: u64, cwd: &Path, shell: &ShellSpec, title: String, rows: u16, cols: u16) -> Result<TerminalSession, String> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
        .map_err(|e| format!("Could not open a terminal: {e}"))?;
    let mut cmd = CommandBuilder::new(&shell.program);
    for a in &shell.args {
        cmd.arg(a);
    }
    if cwd.is_dir() {
        cmd.cwd(cwd);
    }
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("PATCHWORK", "1");
    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("Could not start {}: {e}", shell.program))?;
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader().map_err(|e| format!("Could not read terminal output: {e}"))?;
    let writer = Arc::new(Mutex::new(pair.master.take_writer().map_err(|e| format!("Could not write terminal input: {e}"))?));

    let parser = Arc::new(Mutex::new(Parser::new(rows, cols, 2000)));
    let alive = Arc::new(AtomicBool::new(true));
    let pending_size = Arc::new(AtomicU32::new(0));
    let history = Arc::new(Mutex::new(TerminalHistory::default()));

    let reader_parser = parser.clone();
    let reader_alive = alive.clone();
    let reader_writer = writer.clone();
    let reader_history = history.clone();
    std::thread::Builder::new()
        .name(format!("patchwork-pty-{id}"))
        .spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        let chunk = &buf[..n];
                        let (cursor_row, cursor_col, snapshot) = {
                            let mut p = match reader_parser.lock() {
                                Ok(p) => p,
                                Err(e) => e.into_inner(),
                            };
                            p.process(chunk);
                            let (r, col) = p.screen().cursor_position();
                            let (_, screen_cols) = p.screen().size();
                            let snapshot: Vec<String> = p.screen().rows(0, screen_cols).map(|r| r.trim_end().to_string()).collect();
                            (r, col, snapshot)
                        };
                        if let Ok(mut hist) = reader_history.lock() {
                            record_terminal_snapshot(&mut hist, snapshot);
                        }
                        // Answer terminal queries (cursor position, device attributes, colors).
                        // ConPTY clients such as cmd.exe and PowerShell wait for these replies
                        // before they render any output.
                        let replies = pty_replies(chunk, cursor_row, cursor_col);
                        if !replies.is_empty() {
                            if let Ok(mut w) = reader_writer.lock() {
                                let _ = w.write_all(&replies);
                                let _ = w.flush();
                            }
                        }
                        emit(TermEvent::Output(id, chunk.to_vec()));
                    }
                    Err(_) => break,
                }
            }
            reader_alive.store(false, Ordering::Relaxed);
            emit(TermEvent::Exited(id));
        })
        .map_err(|e| format!("Could not start terminal reader: {e}"))?;

    Ok(TerminalSession {
        id,
        title,
        cwd: cwd.to_path_buf(),
        shell: shell.label.clone(),
        parser,
        writer,
        master: Arc::new(Mutex::new(pair.master)),
        child: Arc::new(Mutex::new(child)),
        alive,
        pending_size,
        rows,
        cols,
        scrollback: 0,
        history,
    })
}

/// Keeps a plain-text ring of lines that scroll off the top of the screen. Screens are compared
/// after each output chunk: the prefix rows that vanished from the old screen are the lines that
/// moved into scrollback. History is capped so memory stays bounded.
fn record_terminal_snapshot(hist: &mut TerminalHistory, current: Vec<String>) {
    const MAX_HISTORY_LINES: usize = 4000;
    let previous = &hist.last_screen;
    if !previous.is_empty() && previous != &current {
        let common = previous.len().min(current.len());
        let mut shift = None;
        // Find the smallest scroll shift where the old suffix matches the new prefix.
        for k in 1..common {
            if previous[k..] == current[..common - k] {
                shift = Some(k);
                break;
            }
        }
        if let Some(k) = shift {
            for line in &previous[..k] {
                if !line.trim().is_empty() {
                    hist.lines.push(line.clone());
                }
            }
            if hist.lines.len() > MAX_HISTORY_LINES {
                let drop = hist.lines.len() - MAX_HISTORY_LINES;
                hist.lines.drain(0..drop);
            }
        }
    }
    hist.last_screen = current;
}

/// Builds replies for terminal queries found in a chunk of ConPTY output.
///
/// ConPTY programs (cmd.exe, PowerShell, Windows Terminal-aware tools) send DSR/DA/OSC
/// queries and wait for the terminal emulator to answer. Without replies the screen stays
/// blank. `row` and `col` are the 0-based cursor position after parsing the chunk.
fn pty_replies(chunk: &[u8], row: u16, col: u16) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < chunk.len() {
        if chunk[i] != 0x1b {
            i += 1;
            continue;
        }
        // CSI queries: ESC [ ... final byte
        if chunk[i + 1] == b'[' {
            let mut j = i + 2;
            while j < chunk.len() && !(0x40..=0x7e).contains(&chunk[j]) {
                j += 1;
            }
            if j < chunk.len() {
                let params = &chunk[i + 2..j];
                let fin = chunk[j];
                match fin {
                    b'n' if params == b"6" => {
                        out.extend_from_slice(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
                    }
                    b'n' if params == b"5" => out.extend_from_slice(b"\x1b[0n"),
                    b'c' if params.is_empty() || params == b"0" => out.extend_from_slice(b"\x1b[?1;2c"),
                    _ => {}
                }
                i = j + 1;
                continue;
            }
        }
        // OSC queries: ESC ] 10 ; ? BEL  or  ESC ] 11 ; ? ST
        if chunk[i + 1] == b']' {
            let mut j = i + 2;
            while j < chunk.len() && chunk[j] != 0x07 && !(chunk[j] == 0x1b && j + 1 < chunk.len() && chunk[j + 1] == b'\\') {
                j += 1;
            }
            let body = &chunk[i + 2..j];
            let term = if j < chunk.len() {
                if chunk[j] == 0x07 { j + 1 } else { (j + 2).min(chunk.len()) }
            } else {
                chunk.len()
            };
            match body {
                b"10;?" => out.extend_from_slice(b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\"),
                b"11;?" => out.extend_from_slice(b"\x1b]11;rgb:0d0d/0d0d/0d0d\x1b\\"),
                _ => {}
            }
            i = term;
            continue;
        }
        i += 1;
    }
    out
}

/// Owns the live terminal sessions keyed by id.
#[derive(Default)]
pub struct TerminalManager {
    pub sessions: Vec<TerminalSession>,
    next_id: u64,
    /// Optional workspace-specific shell override for newly created sessions.
    pub workspace_shell: Option<String>,
    pub preferred_shell: String,
}

impl TerminalManager {
    pub fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn get(&self, id: u64) -> Option<&TerminalSession> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut TerminalSession> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    /// Starts a new session; returns its id.
    pub fn open(&mut self, cwd: &Path, title: Option<String>, rows: u16, cols: u16) -> Result<u64, String> {
        let shell = resolve_shell(&self.preferred_shell, self.workspace_shell.as_deref());
        let id = self.next_id + 1;
        let label = title.unwrap_or_else(|| shell.label.clone());
        let session = spawn_session(id, cwd, &shell, label, rows, cols)?;
        self.next_id = id;
        self.sessions.push(session);
        Ok(id)
    }

    pub fn close(&mut self, id: u64) {
        if let Some(pos) = self.sessions.iter().position(|s| s.id == id) {
            let session = self.sessions.remove(pos);
            session.kill();
        }
    }

    pub fn close_all(&mut self) {
        for s in self.sessions.drain(..) {
            s.kill();
        }
    }

    /// Maps a live session lookup table for the renderer.
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.sessions.iter().position(|s| s.id == id)
    }
}

// ---------- Scrollback search & selection helpers ----------

/// Case-insensitive search across terminal lines. Returns `(line number, trimmed line)` with
/// 1-based line numbers, capped at `limit` matches.
pub fn search_lines(lines: &[String], query: &str, limit: usize) -> Vec<(usize, String)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.to_lowercase().contains(&needle))
        .take(limit.max(1))
        .map(|(i, line)| (i + 1, line.trim().to_string()))
        .collect()
}

/// Builds clipboard text for an inclusive range of visible terminal rows.
pub fn selection_text_from_rows(rows: &[String], start: u16, end: u16) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let lo = start.min(end) as usize;
    let hi = start.max(end) as usize;
    let hi = hi.min(rows.len().saturating_sub(1));
    if lo >= rows.len() || lo > hi {
        return String::new();
    }
    rows[lo..=hi]
        .iter()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string()
}

// ---------- Keyboard encoding ----------

/// Converts an iced key event into terminal input bytes.
pub fn encode_key(key: &iced::keyboard::Key, modifiers: iced::keyboard::Modifiers, text: Option<&str>) -> Option<Vec<u8>> {
    use iced::keyboard::key::Named;
    use iced::keyboard::Key;

    let ctrl = modifiers.control();
    let alt = modifiers.alt();
    let shift = modifiers.shift();

    if let Key::Named(named) = key {
        let seq: Option<&[u8]> = match named {
            Named::Enter => Some(b"\r"),
            Named::Backspace => Some(b"\x7f"),
            Named::Tab => {
                if shift {
                    Some(b"\x1b[Z")
                } else {
                    Some(b"\t")
                }
            }
            Named::Escape => Some(b"\x1b"),
            Named::Delete => Some(b"\x1b[3~"),
            Named::Insert => Some(b"\x1b[2~"),
            Named::Home => Some(b"\x1b[H"),
            Named::End => Some(b"\x1b[F"),
            Named::PageUp => Some(b"\x1b[5~"),
            Named::PageDown => Some(b"\x1b[6~"),
            Named::ArrowUp => Some(b"\x1b[A"),
            Named::ArrowDown => Some(b"\x1b[B"),
            Named::ArrowRight => Some(b"\x1b[C"),
            Named::ArrowLeft => Some(b"\x1b[D"),
            Named::F1 => Some(b"\x1bOP"),
            Named::F2 => Some(b"\x1bOQ"),
            Named::F3 => Some(b"\x1bOR"),
            Named::F4 => Some(b"\x1bOS"),
            Named::F5 => Some(b"\x1b[15~"),
            Named::F6 => Some(b"\x1b[17~"),
            Named::F7 => Some(b"\x1b[18~"),
            Named::F8 => Some(b"\x1b[19~"),
            Named::F9 => Some(b"\x1b[20~"),
            Named::F10 => Some(b"\x1b[21~"),
            Named::F11 => Some(b"\x1b[23~"),
            Named::F12 => Some(b"\x1b[24~"),
            Named::Space if ctrl => Some(b"\x00"),
            Named::Space => Some(b" "),
            _ => None,
        };
        if let Some(s) = seq {
            return Some(s.to_vec());
        }
        return None;
    }

    let ch = match key {
        Key::Character(c) => c.chars().next(),
        Key::Unidentified => None,
        _ => None,
    };
    if ctrl {
        if let Some(c) = ch {
            let lower = c.to_ascii_lowercase();
            if lower.is_ascii_lowercase() {
                return Some(vec![(lower as u8) - b'a' + 1]);
            }
            match c {
                '[' => return Some(vec![0x1b]),
                '\\' => return Some(vec![0x1c]),
                ']' => return Some(vec![0x1d]),
                '^' => return Some(vec![0x1e]),
                '_' => return Some(vec![0x1f]),
                _ => return None,
            }
        }
        return None;
    }
    if let Some(t) = text {
        if !t.is_empty() {
            if alt {
                let mut bytes = vec![0x1b];
                bytes.extend_from_slice(t.as_bytes());
                return Some(bytes);
            }
            return Some(t.as_bytes().to_vec());
        }
    }
    if let Some(c) = ch {
        if alt {
            let mut bytes = vec![0x1b];
            let mut buf = [0u8; 4];
            bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            return Some(bytes);
        }
        let mut buf = [0u8; 4];
        return Some(c.encode_utf8(&mut buf).as_bytes().to_vec());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Named;
    use iced::keyboard::{Key, Modifiers};

    #[test]
    fn encode_common_keys() {
        assert_eq!(encode_key(&Key::Named(Named::Enter), Modifiers::empty(), Some("\r")), Some(b"\r".to_vec()));
        assert_eq!(encode_key(&Key::Named(Named::ArrowUp), Modifiers::empty(), None), Some(b"\x1b[A".to_vec()));
        assert_eq!(encode_key(&Key::Character("c".into()), Modifiers::CTRL, None), Some(vec![0x03]));
        assert_eq!(encode_key(&Key::Character("d".into()), Modifiers::CTRL, None), Some(vec![0x04]));
        assert_eq!(encode_key(&Key::Character("a".into()), Modifiers::empty(), Some("a")), Some(b"a".to_vec()));
        assert_eq!(encode_key(&Key::Named(Named::Tab), Modifiers::SHIFT, None), Some(b"\x1b[Z".to_vec()));
        assert_eq!(encode_key(&Key::Named(Named::Space), Modifiers::empty(), Some(" ")), Some(b" ".to_vec()));
        assert_eq!(encode_key(&Key::Named(Named::Space), Modifiers::CTRL, Some(" ")), Some(vec![0x00]));
    }

    #[test]
    fn terminal_history_records_scrolled_lines() {
        let mut hist = TerminalHistory::default();
        record_terminal_snapshot(&mut hist, vec!["a".into(), "b".into(), "c".into()]);
        record_terminal_snapshot(&mut hist, vec!["b".into(), "c".into(), "d".into()]);
        record_terminal_snapshot(&mut hist, vec!["c".into(), "d".into(), "e".into()]);
        assert_eq!(hist.lines, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(hist.last_screen, vec!["c".to_string(), "d".to_string(), "e".to_string()]);
        // Redraws that share no suffix/prefix do not duplicate the whole screen.
        record_terminal_snapshot(&mut hist, vec!["x".into(), "y".into(), "z".into()]);
        assert_eq!(hist.lines, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn terminal_search_and_selection_helpers() {
        let lines = vec![
            "PS C:\\repo>".to_string(),
            "error: build failed".to_string(),
            "  at main.rs".to_string(),
            "another ERROR line".to_string(),
        ];
        let hits = search_lines(&lines, "error", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, 2);
        assert_eq!(hits[1].0, 4);
        assert_eq!(hits[1].1, "another ERROR line");
        assert!(search_lines(&lines, "  ", 10).is_empty());
        assert_eq!(search_lines(&lines, "at main", 1).len(), 1);

        let rows: Vec<String> = lines.iter().map(|l| format!("{l}      ")).collect();
        assert_eq!(selection_text_from_rows(&rows, 1, 2), "error: build failed\n  at main.rs");
        assert_eq!(selection_text_from_rows(&rows, 3, 1), "error: build failed\n  at main.rs\nanother ERROR line");
        assert_eq!(selection_text_from_rows(&rows, 99, 100), "");
    }

    #[test]
    fn shell_resolution_prefers_override_then_setting() {
        let spec = resolve_shell("cmd.exe", Some("powershell.exe"));
        assert!(spec.program.to_ascii_lowercase().contains("powershell"));
        let spec = resolve_shell("cmd.exe", None);
        assert!(spec.program.to_ascii_lowercase().contains("cmd"));
        assert!(spec.args.is_empty());
    }

    #[test]
    fn pty_session_runs_real_command_and_parses_output() {
        let dir = std::env::temp_dir();
        let shell = spec_for("cmd.exe");
        let mut session = spawn_session(999, &dir, &shell, "test".into(), 24, 80).expect("spawn cmd");
        // Give ConPTY a moment to start the shell, then run a command.
        std::thread::sleep(std::time::Duration::from_millis(1500));
        session.write(b"echo patchwork-terminal-check\r\n");
        let mut found = false;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let text = session.with_screen(|s| s.contents());
            if text.contains("patchwork-terminal-check") {
                found = true;
                break;
            }
        }
        if !found {
            eprintln!("alive={} screen={:?}", session.alive.load(Ordering::Relaxed), session.with_screen(|s| s.contents()));
        }
        session.kill();
        assert!(found, "expected command output to appear in the VT100 screen");
    }
}

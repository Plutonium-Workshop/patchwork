//! Asynchronous Git clone with live progress and cancellation.
//!
//! Patchwork drives the real `git` executable. Git writes its clone progress to stderr
//! using carriage-return updates. This module reads that stream incrementally, converts it
//! into small [`CloneEvent`] values, and broadcasts those events to the UI so cloning
//! never blocks the Iced runtime.
//!
//! A clone can be cancelled while Git is running. When the destination folder did not
//! exist before the clone started, the partial folder is removed after the Git process
//! exits. A folder that already existed (empty) before the clone is never deleted.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::sync::{broadcast, oneshot};

/// One parsed progress update from Git's stderr stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressUpdate {
    pub percent: Option<u8>,
    pub stage: String,
    pub detail: String,
}

/// Events emitted by the background clone job.
#[derive(Clone, Debug, PartialEq)]
pub enum CloneEvent {
    Started {
        url: String,
        destination: PathBuf,
    },
    Progress {
        percent: Option<u8>,
        stage: String,
        detail: String,
    },
    Done {
        destination: PathBuf,
        result: Result<(), String>,
    },
    Cancelled {
        destination: PathBuf,
    },
}

/// Optional clone settings chosen in the clone dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CloneOptions {
    pub branch: String,
    pub depth: Option<u32>,
    pub submodules: bool,
}

impl CloneOptions {
    /// Validates raw dialog fields. Empty branch means the remote default branch; empty depth
    /// means a full clone.
    pub fn from_input(branch: &str, depth: &str, submodules: bool) -> Result<Self, String> {
        let branch = branch.trim().to_string();
        validate_branch(&branch)?;
        let depth = depth.trim();
        let depth = if depth.is_empty() {
            None
        } else {
            let n: u32 = depth
                .parse()
                .map_err(|_| "Clone depth must be a whole number between 1 and 1000000.".to_string())?;
            if n == 0 || n > 1_000_000 {
                return Err("Clone depth must be between 1 and 1000000.".to_string());
            }
            Some(n)
        };
        Ok(CloneOptions { branch, depth, submodules })
    }
}

fn validate_branch(branch: &str) -> Result<(), String> {
    if branch.is_empty() {
        return Ok(());
    }
    if branch.starts_with('-') || branch.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Branch name must not start with '-' or contain spaces or control characters.".to_string());
    }
    Ok(())
}

/// Builds the Git clone arguments (without the executable name). Kept separate so the
/// branch, shallow-depth and submodule options can be tested without spawning Git.
pub fn build_clone_args(url: &str, destination: &std::path::Path, options: &CloneOptions) -> Result<Vec<String>, String> {
    let branch = options.branch.trim();
    validate_branch(branch)?;
    if let Some(depth) = options.depth {
        if depth == 0 || depth > 1_000_000 {
            return Err("Clone depth must be between 1 and 1000000.".to_string());
        }
    }
    let mut args = vec![
        "-c".to_string(),
        "core.quotepath=false".to_string(),
        "clone".to_string(),
        "--progress".to_string(),
    ];
    if !branch.is_empty() {
        args.push("--branch".to_string());
        args.push(branch.to_string());
    }
    if let Some(depth) = options.depth {
        args.push("--depth".to_string());
        args.push(depth.to_string());
    }
    if options.submodules {
        args.push("--recurse-submodules".to_string());
    }
    args.push("--".to_string());
    args.push(url.to_string());
    args.push(destination.to_string_lossy().into_owned());
    Ok(args)
}

static EVENTS: LazyLock<broadcast::Sender<CloneEvent>> =
    LazyLock::new(|| broadcast::channel(256).0);
static RUNNING: AtomicBool = AtomicBool::new(false);
static CANCEL: LazyLock<Mutex<Option<oneshot::Sender<()>>>> =
    LazyLock::new(|| Mutex::new(None));

/// Global broadcast receiver for clone progress events.
///
/// Subscribe once at app start and keep the receiver alive. Events are broadcast to every
/// subscriber; a receiver that misses an event does not stop the clone job.
pub fn events() -> broadcast::Receiver<CloneEvent> {
    EVENTS.subscribe()
}

/// True while a clone job is running.
pub fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// Cancels the running clone job, when there is one.
///
/// The background task kills the Git process on the next event-loop turn and then emits
/// [`CloneEvent::Cancelled`]. Calling this when no clone is running does nothing.
pub fn cancel() {
    if let Some(tx) = CANCEL.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = tx.send(());
    }
}

/// Starts a non-blocking clone of `url` into `destination`.
///
/// Returns an error immediately when the input is invalid, the destination folder already
/// contains files, a clone is already running, or no Tokio runtime is available. Once the
/// job starts, subscribe with [`events`] to receive progress, completion and cancellation.
pub fn start(url: String, destination: PathBuf, options: CloneOptions) -> Result<(), String> {
    let url = url.trim().to_string();
    if url.is_empty() {
        return Err("Enter a repository URL or local path to clone.".to_string());
    }
    if url.contains('\0') || url.contains('\n') || url.contains('\r') {
        return Err("The repository address contains invalid characters.".to_string());
    }
    if url.starts_with('-') {
        return Err("The repository address must not start with '-'.".to_string());
    }
    validate_branch(options.branch.trim())?;
    if let Some(depth) = options.depth {
        if depth == 0 || depth > 1_000_000 {
            return Err("Clone depth must be between 1 and 1000000.".to_string());
        }
    }
    if destination.as_os_str().is_empty() {
        return Err("Choose a destination folder for the clone.".to_string());
    }
    if destination.file_name().is_none() {
        return Err("Choose a folder name for the clone destination.".to_string());
    }
    let existed_before = if destination.exists() {
        if !destination.is_dir() {
            return Err("The destination path already exists and is not a folder.".to_string());
        }
        let mut entries = std::fs::read_dir(&destination)
            .map_err(|e| format!("Could not inspect the destination folder: {e}"))?;
        if entries.next().is_some() {
            return Err(
                "The destination folder is not empty. Choose an empty or new folder.".to_string(),
            );
        }
        true
    } else {
        false
    };

    if RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("A clone is already in progress. Wait for it to finish or cancel it first.".to_string());
    }

    let handle = match tokio::runtime::Handle::try_current() {
        Ok(handle) => handle,
        Err(_) => {
            RUNNING.store(false, Ordering::SeqCst);
            return Err("Cloning needs the application's async runtime.".to_string());
        }
    };

    if let Some(parent) = destination.parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                RUNNING.store(false, Ordering::SeqCst);
                return Err(format!("Could not create the destination's parent folder: {e}"));
            }
        }
    }

    let (tx, rx) = oneshot::channel();
    *CANCEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    handle.spawn(run_clone(url, destination, options, rx, existed_before));
    Ok(())
}

fn finish_job() {
    *CANCEL.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RUNNING.store(false, Ordering::SeqCst);
}

fn git_exe() -> String {
    std::env::var("PATCHWORK_GIT").unwrap_or_else(|_| "git".to_string())
}

fn git_command() -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(git_exe());
    // Keep the user's credential helper available, but never let Git block on a prompt.
    cmd.env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true")
        .env("EDITOR", "true")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

async fn run_clone(
    url: String,
    destination: PathBuf,
    options: CloneOptions,
    mut cancel_rx: oneshot::Receiver<()>,
    existed_before: bool,
) {
    // Give the caller a chance to subscribe right after `start` returns.
    tokio::task::yield_now().await;

    let _ = EVENTS.send(CloneEvent::Started {
        url: sanitize_url(&url),
        destination: destination.clone(),
    });

    let args = match build_clone_args(&url, &destination, &options) {
        Ok(args) => args,
        Err(e) => {
            let _ = EVENTS.send(CloneEvent::Done { destination, result: Err(e) });
            finish_job();
            return;
        }
    };
    let mut cmd = git_command();
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            let _ = EVENTS.send(CloneEvent::Done {
                destination,
                result: Err(format!("Could not start Git: {e}")),
            });
            finish_job();
            return;
        }
    };

    let Some(mut stderr) = child.stderr.take() else {
        let _ = child.kill().await;
        let _ = child.wait().await;
        let _ = EVENTS.send(CloneEvent::Done {
            destination,
            result: Err("Could not read Git's clone output.".to_string()),
        });
        finish_job();
        return;
    };

    let mut splitter = LineSplitter::default();
    let mut recent: VecDeque<String> = VecDeque::new();
    let mut last_key: Option<(String, Option<u8>)> = None;
    let mut last_emit: Option<Instant> = None;
    let mut last_update: Option<ProgressUpdate> = None;
    let mut last_sent: Option<ProgressUpdate> = None;
    let mut cancelled = false;
    let mut read_error: Option<std::io::Error> = None;

    loop {
        let mut buf = [0u8; 4096];
        tokio::select! {
            biased;
            _ = &mut cancel_rx => {
                cancelled = true;
                break;
            }
            read = stderr.read(&mut buf) => {
                match read {
                    Ok(0) => break,
                    Ok(n) => {
                        for line in splitter.push(&buf[..n]) {
                            handle_line(
                                &line,
                                &mut recent,
                                &mut last_key,
                                &mut last_emit,
                                &mut last_update,
                                &mut last_sent,
                            );
                        }
                    }
                    Err(e) => {
                        read_error = Some(e);
                        break;
                    }
                }
            }
        }
    }

    if cancelled {
        let _ = child.kill().await;
        let _ = child.wait().await;
        cleanup_cancelled(&destination, existed_before).await;
        let _ = EVENTS.send(CloneEvent::Cancelled { destination });
        finish_job();
        return;
    }

    if let Some(line) = splitter.finish() {
        handle_line(
            &line,
            &mut recent,
            &mut last_key,
            &mut last_emit,
            &mut last_update,
            &mut last_sent,
        );
    }

    // Always deliver the last parsed progress update, even when it was throttled.
    if let Some(last) = last_update.as_ref() {
        if last_sent.as_ref() != Some(last) {
            let _ = EVENTS.send(CloneEvent::Progress {
                percent: last.percent,
                stage: last.stage.clone(),
                detail: last.detail.clone(),
            });
            last_sent = Some(last.clone());
        }
    }

    let wait_result = tokio::select! {
        biased;
        _ = &mut cancel_rx => {
            cancelled = true;
            None
        }
        res = child.wait() => Some(res),
    };

    if cancelled {
        let _ = child.kill().await;
        let _ = child.wait().await;
        cleanup_cancelled(&destination, existed_before).await;
        let _ = EVENTS.send(CloneEvent::Cancelled { destination });
        finish_job();
        return;
    }

    let result = match wait_result {
        Some(Ok(status)) if status.success() => Ok(()),
        Some(Ok(status)) => Err(format_clone_error(
            status.code(),
            read_error.as_ref(),
            &recent,
        )),
        Some(Err(e)) => Err(format!("Could not wait for Git: {e}")),
        None => Err("Clone was interrupted.".to_string()),
    };
    let _ = EVENTS.send(CloneEvent::Done { destination, result });
    finish_job();
}

async fn cleanup_cancelled(destination: &PathBuf, existed_before: bool) {
    if !existed_before {
        let _ = tokio::fs::remove_dir_all(destination).await;
    }
}

fn handle_line(
    raw: &str,
    recent: &mut VecDeque<String>,
    last_key: &mut Option<(String, Option<u8>)>,
    last_emit: &mut Option<Instant>,
    last_update: &mut Option<ProgressUpdate>,
    last_sent: &mut Option<ProgressUpdate>,
) {
    let clean = strip_ansi(raw);
    let trimmed = clean
        .trim_matches(|c: char| c == '\r' || c == '\n' || c.is_whitespace());
    if trimmed.is_empty() {
        return;
    }
    if !is_known_progress(trimmed) && !is_ignorable_line(trimmed) {
        if recent.len() >= 16 {
            recent.pop_front();
        }
        recent.push_back(truncate_chars(&sanitize_url(trimmed), 400));
    }
    let Some(update) = parse_progress_line(raw) else {
        return;
    };
    let key = (update.stage.clone(), update.percent);
    let now = Instant::now();
    let due = last_emit
        .map(|t| now.duration_since(t) >= Duration::from_millis(200))
        .unwrap_or(true);
    if due || last_key.as_ref() != Some(&key) {
        let _ = EVENTS.send(CloneEvent::Progress {
            percent: update.percent,
            stage: update.stage.clone(),
            detail: update.detail.clone(),
        });
        *last_key = Some(key);
        *last_emit = Some(now);
        *last_sent = Some(update.clone());
    }
    *last_update = Some(update);
}

fn split_contains(line: &str, needle: &str) -> bool {
    line.to_ascii_lowercase().contains(needle)
}

fn is_known_progress(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l.starts_with("cloning into")
        || l.contains("enumerating objects")
        || l.contains("counting objects")
        || l.contains("compressing objects")
        || l.contains("receiving objects")
        || l.contains("resolving deltas")
        || l.contains("updating files")
        || l.contains("checking out files")
}

fn is_ignorable_line(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    l.starts_with("cloning into")
        || l.starts_with("remote: total ")
        || l.starts_with("remote: finding sources")
        || l.starts_with("remote: enumerating objects")
        || l.starts_with("remote: counting objects")
        || l.starts_with("remote: compressing objects")
}

fn format_clone_error(
    code: Option<i32>,
    read_error: Option<&std::io::Error>,
    recent: &VecDeque<String>,
) -> String {
    let mut lines: Vec<String> = recent.iter().rev().take(6).cloned().collect();
    lines.reverse();
    let combined = truncate_chars(lines.join("\n").trim(), 1800);
    let mut msg = if !combined.is_empty() {
        format!("Clone failed: {combined}")
    } else if let Some(err) = read_error {
        format!("Clone failed while reading Git output: {}", sanitize_url(&err.to_string()))
    } else if let Some(code) = code {
        format!("Clone failed: Git exited with code {code}.")
    } else {
        "Clone failed: Git stopped unexpectedly.".to_string()
    };
    let lower = combined.to_ascii_lowercase();
    let auth_related = [
        "terminal prompts disabled",
        "could not read username",
        "could not read password",
        "authentication failed",
        "permission denied",
        "repository not found",
        "returned error: 403",
        "returned error: 401",
        "access denied",
    ]
    .iter()
    .any(|needle| lower.contains(needle));
    if auth_related && !msg.contains("Check the repository address and your Git credentials.") {
        msg.push_str(" Check the repository address and your Git credentials.");
    }
    msg
}

/// Parses one line of Git clone progress (or a meaningful status line).
///
/// Returns `None` for blank lines and lines with no useful text. ANSI escape sequences
/// and carriage returns are removed. Unknown non-empty lines are returned with stage
/// `"Cloning"` so the UI can still show useful diagnostics such as authentication errors.
pub fn parse_progress_line(line: &str) -> Option<ProgressUpdate> {
    let clean = strip_ansi(line);
    let trimmed = clean
        .trim_matches(|c: char| c == '\r' || c == '\n' || c.is_whitespace());
    if trimmed.is_empty() {
        return None;
    }
    let collapsed = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    if !collapsed.chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    let lower = collapsed.to_ascii_lowercase();
    let (stage, percent) = if lower.starts_with("cloning into") {
        ("Preparing", None)
    } else if split_contains(&lower, "enumerating objects") {
        ("Counting objects", None)
    } else if split_contains(&lower, "counting objects") {
        ("Counting objects", parse_percent(&collapsed))
    } else if split_contains(&lower, "compressing objects") {
        ("Compressing objects", parse_percent(&collapsed))
    } else if split_contains(&lower, "receiving objects") {
        ("Receiving objects", parse_percent(&collapsed))
    } else if split_contains(&lower, "resolving deltas") {
        ("Resolving deltas", parse_percent(&collapsed))
    } else if lower.contains("updating files") || lower.contains("checking out files") {
        ("Checking out files", parse_percent(&collapsed))
    } else {
        ("Cloning", None)
    };
    Some(ProgressUpdate {
        percent,
        stage: stage.to_string(),
        detail: truncate_chars(&sanitize_url(&collapsed), 500),
    })
}

fn parse_percent(text: &str) -> Option<u8> {
    let idx = text.find('%')?;
    let bytes = text.as_bytes();
    let mut start = idx;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == idx {
        return None;
    }
    let value: u32 = text[start..idx].parse().ok()?;
    Some(value.min(100) as u8)
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    // CSI sequence: parameters/intermediates, then a final byte 0x40..=0x7E.
                    for ch in chars.by_ref() {
                        if ('@'..='~').contains(&ch) {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    // OSC sequence ends with BEL or ST (ESC \).
                    while let Some(ch) = chars.next() {
                        if ch == '\u{7}' {
                            break;
                        }
                        if ch == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c == '\u{8}' || c == '\0' {
            // Drop control noise that terminals would hide.
        } else {
            out.push(c);
        }
    }
    out
}

/// Removes credentials and tokens from a URL or from error text that contains URLs.
///
/// * `https://user:pass@host/repo` becomes `https://[redacted]@host/repo`.
/// * `https://token@github.com/o/r` becomes `https://[redacted]@github.com/o/r`.
/// * GitHub token prefixes (`ghp_`, `gho_`, `github_pat_`, ...) are replaced.
/// * Common secret query parameters (`token=`, `access_token=`, `password=`, ...) are replaced.
/// * SSH shorthand such as `git@github.com:owner/repo.git` is left intact.
pub fn sanitize_url(input: &str) -> String {
    let without_userinfo = redact_url_userinfo(input);
    let without_tokens = redact_tokens(&without_userinfo);
    redact_query_secrets(&without_tokens)
}

fn redact_url_userinfo(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(idx) = rest.find("://") {
        let split = idx + 3;
        out.push_str(&rest[..split]);
        let after = &rest[split..];
        let end = after
            .find(|c: char| {
                c == '/'
                    || c == '?'
                    || c == '#'
                    || c.is_whitespace()
                    || matches!(c, '"' | '\'' | '<' | '>' | ')' | '(' | ',' | ';')
            })
            .unwrap_or(after.len());
        let (authority, tail) = after.split_at(end);
        if let Some(at) = authority.rfind('@') {
            out.push_str("[redacted]");
            out.push_str(&authority[at..]);
        } else {
            out.push_str(authority);
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

const TOKEN_PREFIXES: &[&str] = &[
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
];

fn redact_tokens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let mut earliest: Option<(usize, &'static str)> = None;
        for prefix in TOKEN_PREFIXES {
            if let Some(pos) = rest.find(prefix) {
                if earliest.map(|(p, _)| pos < p).unwrap_or(true) {
                    earliest = Some((pos, prefix));
                }
            }
        }
        let Some((pos, prefix)) = earliest else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..pos]);
        let after = &rest[pos + prefix.len()..];
        let body_len = after
            .char_indices()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || *c == '_')
            .map(|(i, c)| i + c.len_utf8())
            .last()
            .unwrap_or(0);
        if body_len > 0 {
            out.push_str("[redacted]");
            rest = &after[body_len..];
        } else {
            out.push_str(prefix);
            rest = after;
        }
    }
    out
}

fn redact_query_secrets(input: &str) -> String {
    const KEYS: &[&str] = &[
        "access_token=",
        "oauth_token=",
        "refresh_token=",
        "api_key=",
        "apikey=",
        "password=",
        "passwd=",
        "token=",
        "secret=",
    ];
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    loop {
        let lower = rest.to_ascii_lowercase();
        let mut best: Option<(usize, usize)> = None;
        for key in KEYS {
            if let Some(pos) = lower.find(key) {
                if best.map(|(p, _)| pos < p).unwrap_or(true) {
                    best = Some((pos, key.len()));
                }
            }
        }
        let Some((pos, key_len)) = best else {
            out.push_str(rest);
            break;
        };
        let value_start = pos + key_len;
        out.push_str(&rest[..value_start]);
        let after = &rest[value_start..];
        let val_len = after
            .char_indices()
            .find(|(_, c)| {
                c.is_whitespace()
                    || matches!(c, '&' | '#' | '"' | '\'' | ')' | '>' | ',' | ';')
            })
            .map(|(i, _)| i)
            .unwrap_or(after.len());
        if val_len > 0 {
            out.push_str("[redacted]");
            rest = &after[val_len..];
        } else {
            rest = after;
        }
    }
    out
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Splits raw stderr bytes into lines on both `\n` and `\r`, preserving partial lines
/// between reads.
#[derive(Default)]
struct LineSplitter {
    pending: Vec<u8>,
}

impl LineSplitter {
    fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for &b in chunk {
            if b == b'\r' || b == b'\n' {
                if !self.pending.is_empty() {
                    lines.push(String::from_utf8_lossy(&self.pending).into_owned());
                    self.pending.clear();
                }
            } else {
                self.pending.push(b);
            }
        }
        lines
    }

    fn finish(&mut self) -> Option<String> {
        if self.pending.is_empty() {
            None
        } else {
            let line = String::from_utf8_lossy(&self.pending).into_owned();
            self.pending.clear();
            Some(line)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clone_progress_stages() {
        let p = parse_progress_line("Cloning into 'demo'...").unwrap();
        assert_eq!(p.stage, "Preparing");
        assert_eq!(p.percent, None);
        assert!(p.detail.contains("Cloning into"));

        let p = parse_progress_line("remote: Enumerating objects: 10, done.").unwrap();
        assert_eq!(p.stage, "Counting objects");
        assert_eq!(p.percent, None);

        let p = parse_progress_line("remote: Counting objects:  45% (9/20)").unwrap();
        assert_eq!(p.stage, "Counting objects");
        assert_eq!(p.percent, Some(45));

        let p = parse_progress_line("remote: Compressing objects: 100% (5/5), done.").unwrap();
        assert_eq!(p.stage, "Compressing objects");
        assert_eq!(p.percent, Some(100));

        let p = parse_progress_line(
            "Receiving objects:  67% (67/100), 1.50 MiB | 3.00 MiB/s",
        )
        .unwrap();
        assert_eq!(p.stage, "Receiving objects");
        assert_eq!(p.percent, Some(67));
        assert!(p.detail.contains("1.50 MiB"));

        let p = parse_progress_line("\rReceiving objects: 100% (10/10), done.").unwrap();
        assert_eq!(p.percent, Some(100));

        let p = parse_progress_line("Resolving deltas:  50% (5/10)").unwrap();
        assert_eq!(p.stage, "Resolving deltas");
        assert_eq!(p.percent, Some(50));

        let p = parse_progress_line("Updating files:  20% (2/10)").unwrap();
        assert_eq!(p.stage, "Checking out files");
        assert_eq!(p.percent, Some(20));
    }

    #[test]
    fn strips_ansi_and_handles_empty_lines() {
        let p = parse_progress_line("\u{1b}[32mResolving deltas:  75% (3/4)\u{1b}[0m").unwrap();
        assert_eq!(p.stage, "Resolving deltas");
        assert_eq!(p.percent, Some(75));
        assert!(!p.detail.contains('\u{1b}'));

        assert!(parse_progress_line("   \r\n").is_none());
        assert!(parse_progress_line("....").is_none());
        assert!(parse_progress_line("\u{1b}[0m").is_none());

        // Unknown error lines still come through as generic progress detail.
        let p = parse_progress_line("remote: Repository not found.").unwrap();
        assert_eq!(p.stage, "Cloning");
        assert_eq!(p.percent, None);
        assert!(p.detail.contains("Repository not found"));
    }

    #[test]
    fn sanitizes_urls_and_tokens() {
        assert_eq!(
            sanitize_url("https://user:pass@github.com/acme/app.git"),
            "https://[redacted]@github.com/acme/app.git"
        );
        assert_eq!(
            sanitize_url("https://ghp_abcdef123456@github.com/acme/app.git"),
            "https://[redacted]@github.com/acme/app.git"
        );
        assert_eq!(
            sanitize_url("ssh://git@github.com/acme/app.git"),
            "ssh://[redacted]@github.com/acme/app.git"
        );
        assert_eq!(
            sanitize_url("git@github.com:acme/app.git"),
            "git@github.com:acme/app.git"
        );

        let s = sanitize_url("https://github.com/acme/app.git?token=secret123&x=1");
        assert!(s.contains("token=[redacted]"));
        assert!(s.contains("x=1"));
        assert!(!s.contains("secret123"));

        let s = sanitize_url("fatal: ghp_abc123XYZ failed");
        assert!(!s.contains("ghp_"));
        assert!(s.contains("[redacted]"));

        let s = sanitize_url("https://github.com/o/r?access_token=abc&password=hunter2");
        assert!(!s.contains("abc"));
        assert!(!s.contains("hunter2"));
    }

    #[test]
    fn parse_progress_redacts_error_detail() {
        let p = parse_progress_line(
            "fatal: repository 'https://ghp_secret123@github.com/o/r.git' not found",
        )
        .unwrap();
        assert_eq!(p.stage, "Cloning");
        assert!(!p.detail.contains("ghp_secret123"));
        assert!(p.detail.contains("[redacted]"));
    }

    #[test]
    fn error_formatting_includes_clear_auth_hint() {
        let mut recent = VecDeque::new();
        recent.push_back("fatal: could not read Username for 'https://github.com': terminal prompts disabled".to_string());
        let msg = format_clone_error(Some(128), None, &recent);
        assert!(msg.starts_with("Clone failed:"));
        assert!(msg.contains("Git credentials"));
        assert!(msg.contains("terminal prompts disabled"));

        let msg = format_clone_error(Some(1), None, &VecDeque::new());
        assert!(msg.contains("exit") || msg.contains("code 1"));
    }

    #[test]
    fn line_splitter_handles_cr_lf_and_partial_chunks() {
        let mut splitter = LineSplitter::default();
        let mut lines = splitter.push(b"Receiving objects: 10%");
        assert!(lines.is_empty());
        lines.extend(splitter.push(b"\rReceiving objects: 20%\n\nnext"));
        assert_eq!(
            lines,
            vec![
                "Receiving objects: 10%".to_string(),
                "Receiving objects: 20%".to_string()
            ]
        );
        assert_eq!(splitter.finish().as_deref(), Some("next"));
        assert!(splitter.finish().is_none());
    }

    #[test]
    fn clone_options_validate_and_build_arguments() {
        let dest = std::path::Path::new("/tmp/demo");
        let plain = build_clone_args("https://example.com/a.git", dest, &CloneOptions::default()).unwrap();
        assert!(plain.ends_with(&["--".to_string(), "https://example.com/a.git".to_string(), "/tmp/demo".to_string()]));
        assert!(!plain.contains(&"--depth".to_string()));
        assert!(!plain.contains(&"--branch".to_string()));
        assert!(!plain.contains(&"--recurse-submodules".to_string()));

        let opts = CloneOptions::from_input(" release/1.0 ", " 5 ", true).unwrap();
        assert_eq!(opts.branch, "release/1.0");
        assert_eq!(opts.depth, Some(5));
        let args = build_clone_args("https://example.com/a.git", dest, &opts).unwrap();
        let branch_pos = args.iter().position(|a| a == "--branch").unwrap();
        assert_eq!(args[branch_pos + 1], "release/1.0");
        let depth_pos = args.iter().position(|a| a == "--depth").unwrap();
        assert_eq!(args[depth_pos + 1], "5");
        assert!(args.contains(&"--recurse-submodules".to_string()));

        assert!(CloneOptions::from_input("", "0", false).is_err());
        assert!(CloneOptions::from_input("", "abc", false).is_err());
        assert!(CloneOptions::from_input("-bad", "", false).is_err());
        assert!(CloneOptions::from_input("has space", "", false).is_err());
        assert!(CloneOptions::from_input("", "", false).unwrap().depth.is_none());
    }

    #[test]
    fn start_validates_input_before_spawning() {
        assert!(start("".to_string(), PathBuf::from("demo"), CloneOptions::default()).is_err());
        assert!(start("--upload-pack=evil".to_string(), PathBuf::from("demo"), CloneOptions::default()).is_err());
        assert!(start(
            "https://github.com/acme/app.git".to_string(),
            PathBuf::from("demo"),
            CloneOptions { branch: "-bad".into(), ..Default::default() }
        )
        .is_err());
        let existing_file = std::env::temp_dir().join(format!(
            "patchwork-clone-file-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::write(&existing_file, "x").unwrap();
        assert!(start(
            "https://github.com/acme/app.git".to_string(),
            existing_file.clone(),
            CloneOptions::default()
        )
        .is_err());
        let _ = std::fs::remove_file(existing_file);

        let non_empty = std::env::temp_dir().join(format!(
            "patchwork-clone-nonempty-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&non_empty).unwrap();
        std::fs::write(non_empty.join("keep.txt"), "keep").unwrap();
        assert!(start(
            "https://github.com/acme/app.git".to_string(),
            non_empty.clone(),
            CloneOptions::default()
        )
        .is_err());
        assert!(non_empty.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(&non_empty);
    }

    #[test]
    fn start_without_runtime_fails_cleanly() {
        let dest = std::env::temp_dir().join(format!(
            "patchwork-clone-runtime-{}",
            uuid::Uuid::new_v4()
        ));
        let result = start("https://github.com/acme/app.git".to_string(), dest, CloneOptions::default());
        assert!(result.is_err());
        assert!(!is_running());
    }
}

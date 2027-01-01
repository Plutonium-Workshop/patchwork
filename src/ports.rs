//! Port manager: discovers real TCP listeners, runs development commands inside the chosen
//! folder (or the open repository folder by default), and exposes local ports through
//! cloudflared quick tunnels.
//!
//! Everything here executes real processes (`netstat`, `tasklist`, `cmd.exe`, `cloudflared`).
//! No port or tunnel state is simulated.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const OUTPUT_CAP: usize = 32_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listener {
    pub address: String,
    pub port: u16,
    pub pid: u32,
    pub process: String,
}

/// Broad category used to keep app and Windows service ports out of the default list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortKind {
    Developer,
    Application,
    System,
}

/// Classifies a listener by its process image name.
pub fn classify_process(process: &str) -> PortKind {
    const SYSTEM: &[&str] = &[
        "system", "idle", "registry", "smss", "csrss", "wininit", "services", "lsass",
        "winlogon", "svchost", "spoolsv", "taskhost", "taskhostw", "dwm", "sihost",
        "fontdrvhost", "searchindexer", "searchhost", "searchapp", "runtimebroker",
        "shellexperiencehost", "startmenuexperiencehost", "textinputhost", "ctfmon",
        "conhost", "dllhost", "msdtc", "winmgmt", "wmiprvse", "wudfhost", "audiodg",
        "securityhealthservice", "securityhealthexperiencehost", "smartscreen", "msmpeng",
        "nissrv", "lsaiso", "logonui", "unsecapp", "backgroundtaskhost",
        "applicationframehost", "systemsettings", "lockapp", "widgets", "widgetservice",
    ];
    const DEVELOPER: &[&str] = &[
        "node", "nodejs", "cargo", "rustc", "rust-analyzer", "go", "dotnet", "bun", "deno",
        "php", "php-cgi", "ruby", "rails", "cloudflared", "docker", "code", "codium",
        "cursor", "devenv", "msbuild", "flutter", "dart", "gradle", "mvn", "mysqld",
        "postgres", "pg_ctl", "redis-server", "mongod", "ngrok", "nginx", "httpd", "caddy",
    ];
    const DEVELOPER_PREFIXES: &[&str] = &[
        "node", "python", "java", "vite", "webpack", "com.docker", "wsl",
    ];
    let lower = process.trim().to_ascii_lowercase();
    let name = lower.strip_suffix(".exe").unwrap_or(&lower);
    if SYSTEM.contains(&name) || lower.starts_with("pid ") {
        return PortKind::System;
    }
    if DEVELOPER.contains(&name) || DEVELOPER_PREFIXES.iter().any(|p| name.starts_with(p)) {
        return PortKind::Developer;
    }
    PortKind::Application
}

#[derive(Clone, Debug)]
pub struct PortJob {
    pub id: u64,
    pub name: String,
    pub command: String,
    pub cwd: PathBuf,
    pub pid: Option<u32>,
    pub expected_port: Option<u16>,
    /// Port detected from a listening socket owned by this job.
    pub port: Option<u16>,
    pub awaiting_port: bool,
    pub started: Instant,
    /// `Some(code)` once the process has exited (`None` = stopped by the user).
    pub exited: Option<Option<i32>>,
    pub stopped: bool,
    pub error: Option<String>,
    output: Arc<Mutex<String>>,
    child: Arc<Mutex<Option<Child>>>,
}

impl PortJob {
    pub fn running(&self) -> bool {
        self.exited.is_none() && self.pid.is_some()
    }

    pub fn output(&self) -> String {
        self.output.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn status_label(&self) -> String {
        if let Some(err) = &self.error {
            return format!("Could not start: {err}");
        }
        if self.running() {
            return "Running".to_string();
        }
        if self.stopped {
            return "Stopped".to_string();
        }
        match self.exited {
            Some(Some(code)) => format!("Exited with code {code}"),
            Some(None) => "Exited".to_string(),
            None => "Starting".to_string(),
        }
    }

    pub fn kill(&mut self) {
        self.stopped = true;
        if let Some(pid) = self.pid {
            kill_process_tree(pid);
        }
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            *guard = None;
        }
        if self.exited.is_none() {
            self.exited = Some(None);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TunnelState {
    Starting,
    Running,
    Stopped,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct CloudflareTunnel {
    pub id: u64,
    pub port: u16,
    pub job_id: Option<u64>,
    pub pid: Option<u32>,
    pub started: Instant,
    url: Arc<Mutex<Option<String>>>,
    output: Arc<Mutex<String>>,
    error: Arc<Mutex<Option<String>>>,
    stopped: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

impl CloudflareTunnel {
    pub fn url_text(&self) -> Option<String> {
        self.url.lock().ok().and_then(|u| u.clone())
    }

    pub fn output_text(&self) -> String {
        self.output.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn state(&self) -> TunnelState {
        if self.stopped.load(Ordering::Relaxed) {
            return TunnelState::Stopped;
        }
        if let Some(e) = self.error.lock().ok().and_then(|e| e.clone()) {
            return TunnelState::Failed(e);
        }
        if self.url_text().is_some() {
            return TunnelState::Running;
        }
        if self.exited.load(Ordering::Relaxed) {
            return TunnelState::Failed("cloudflared exited before a public URL was assigned.".to_string());
        }
        TunnelState::Starting
    }

    pub fn kill(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(pid) = self.pid {
            kill_process_tree(pid);
        }
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            *guard = None;
        }
    }
}

/// A quick command offered on the Ports screen.
#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub label: &'static str,
    pub command: &'static str,
    pub hint: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset { label: "npm run dev", command: "npm run dev", hint: "Node.js project dev server" },
    Preset { label: "Python :8000", command: "python -m http.server 8000", hint: "Static file server on port 8000" },
    Preset { label: "Python :3000", command: "python -m http.server 3000", hint: "Static file server on port 3000" },
    Preset { label: "Vite", command: "npx vite", hint: "Vite dev server" },
    Preset { label: "pnpm dev", command: "pnpm dev", hint: "pnpm dev script" },
    Preset { label: "yarn dev", command: "yarn dev", hint: "yarn dev script" },
    Preset { label: "cargo run", command: "cargo run", hint: "Run the Rust project in the repository" },
];

pub struct PortManager {
    pub listeners: Vec<Listener>,
    pub jobs: Vec<PortJob>,
    pub tunnels: Vec<CloudflareTunnel>,
    /// Resolved path to `cloudflared.exe` when available.
    pub     cloudflared: Option<String>,
    listener_ports: HashSet<u16>,
    /// When each currently listening port was first seen. Used so that jobs only claim ports
    /// that opened around the time the job started, never pre-existing services.
    first_seen: HashMap<u16, Instant>,
    next_job_id: u64,
    next_tunnel_id: u64,
}

impl Default for PortManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PortManager {
    fn drop(&mut self) {
        self.shutdown_all();
    }
}

impl PortManager {
    pub fn new() -> Self {
        PortManager {
            listeners: Vec::new(),
            jobs: Vec::new(),
            tunnels: Vec::new(),
            cloudflared: None,
            listener_ports: HashSet::new(),
            first_seen: HashMap::new(),
            next_job_id: 0,
            next_tunnel_id: 0,
        }
    }

    /// True when a listener belongs to a managed job or a shared tunnel port.
    pub fn is_managed_listener(&self, l: &Listener) -> bool {
        self.jobs.iter().any(|j| j.running() && (j.port == Some(l.port) || j.pid == Some(l.pid)))
            || self.tunnels.iter().any(|t| t.port == l.port && matches!(t.state(), TunnelState::Starting | TunnelState::Running))
    }

    /// Category for the Open ports filter: managed jobs and shared ports always count as developer ports.
    pub fn listener_kind(&self, l: &Listener) -> PortKind {
        if self.is_managed_listener(l) {
            PortKind::Developer
        } else {
            classify_process(&l.process)
        }
    }

    /// True when a listener is visible with the current filter (`show_all` reveals app and service ports).
    pub fn listener_visible(&self, l: &Listener, show_all: bool) -> bool {
        show_all || self.listener_kind(l) == PortKind::Developer
    }

    /// Resolves `cloudflared` from an explicit path, `PATH`, or the default install locations.
    pub fn detect_cloudflared(&mut self, preferred: &str) -> Option<String> {
        let pref = preferred.trim();
        let mut found: Option<String> = None;
        if !pref.is_empty() {
            let p = Path::new(pref);
            if p.is_file() {
                found = Some(p.to_string_lossy().into_owned());
            } else if let Some(exe) = crate::util::find_executable(pref) {
                found = Some(exe.to_string_lossy().into_owned());
            }
        }
        if found.is_none() {
            if let Some(exe) = crate::util::find_executable("cloudflared") {
                found = Some(exe.to_string_lossy().into_owned());
            }
        }
        if found.is_none() {
            for candidate in [r"C:\Program Files (x86)\cloudflared\cloudflared.exe", r"C:\Program Files\cloudflared\cloudflared.exe", r"C:\cloudflared\cloudflared.exe"] {
                if Path::new(candidate).is_file() {
                    found = Some(candidate.to_string());
                    break;
                }
            }
        }
        self.cloudflared = found.clone();
        found
    }

    /// Enters newly scanned listeners and assigns new ports to waiting jobs.
    ///
    /// A job only claims a port when the job process itself owns the listener, or when the
    /// port newly appeared in a scan after the job started (within a small clock slack).
    /// Pre-existing services on the same port are never claimed, and a job stops waiting
    /// for a port 60 seconds after it started.
    pub fn set_listeners(&mut self, listeners: Vec<Listener>) {
        // Only ports that were not listening in the previous scan count as "newly opened".
        // On the very first scan every listener is new, so that scan never assigns ports.
        let had_prior_scan = !self.listener_ports.is_empty();
        let now = Instant::now();
        let new_ports: HashSet<u16> = listeners.iter().map(|l| l.port).collect();
        let mut appeared: Vec<u16> = new_ports.difference(&self.listener_ports).copied().collect();
        appeared.sort_unstable();
        // Remember when ports were first seen; ports that disappeared are forgotten.
        self.first_seen.retain(|port, _| new_ports.contains(port));
        for port in &new_ports {
            self.first_seen.entry(*port).or_insert(now);
        }
        self.listeners = listeners;
        self.listener_ports = new_ports;

        let appeared_set: HashSet<u16> = if had_prior_scan { appeared.iter().copied().collect() } else { HashSet::new() };
        let fresh = |first_seen: Option<&Instant>, started: Instant| -> bool {
            // Slack covers the scan interval between process start and the first scan that sees it.
            first_seen.map(|t| *t + Duration::from_millis(600) >= started).unwrap_or(false)
        };

        // 1. Direct match: the job process itself owns a listening socket.
        for job in &mut self.jobs {
            if job.port.is_some() || !job.running() {
                continue;
            }
            let Some(pid) = job.pid else { continue };
            if let Some(l) = self.listeners.iter().find(|l| l.pid == pid) {
                job.port = Some(l.port);
                job.awaiting_port = false;
                continue;
            }
            // Stop waiting for a port after a minute so unrelated ports opened much later
            // are not attributed to a stalled job.
            if job.awaiting_port && job.started.elapsed() > Duration::from_secs(60) {
                job.awaiting_port = false;
            }
            if !job.awaiting_port {
                continue;
            }
            // 2. Expected port taken from the command line (`--port 3000`, `http.server 8000`):
            //    only when that port newly appeared after this job started.
            if let Some(ep) = job.expected_port {
                if appeared_set.contains(&ep)
                    && self.listeners.iter().any(|l| l.port == ep)
                    && fresh(self.first_seen.get(&ep), job.started)
                {
                    job.port = Some(ep);
                    job.awaiting_port = false;
                }
            }
        }
        // 3. Other newly opened ports go to the oldest waiting job (handles npm/vite spawning
        //    child processes that own the listener instead of the job process itself).
        for port in if had_prior_scan { appeared } else { Vec::new() } {
            if !self.listener_ports.contains(&port) {
                continue;
            }
            if let Some(job) = self.jobs.iter_mut().find(|j| j.running() && j.port.is_none() && j.awaiting_port) {
                if fresh(self.first_seen.get(&port), job.started) {
                    job.port = Some(port);
                    job.awaiting_port = false;
                }
            }
        }
    }

    pub fn start_job(&mut self, command: &str, cwd: &Path, label: Option<String>) -> Result<u64, String> {
        let command = command.trim();
        if command.is_empty() {
            return Err("Enter a command to run.".to_string());
        }
        if !cwd.is_dir() {
            return Err(format!("Folder not found: {}. Choose another folder with Change folder… or open a local repository.", cwd.display()));
        }
        let mut cmd = Command::new("cmd.exe");
        cmd.arg("/D").arg("/S").arg("/C").arg(command);
        cmd.current_dir(cwd);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| format!("Could not start `{command}`: {e}"))?;
        let pid = child.id();
        let output = Arc::new(Mutex::new(String::new()));
        if let Some(out) = child.stdout.take() {
            spawn_line_reader(out, output.clone());
        }
        if let Some(err) = child.stderr.take() {
            spawn_line_reader(err, output.clone());
        }
        self.next_job_id += 1;
        let id = self.next_job_id;
        let expected_port = parse_expected_port(command);
        let name = label.unwrap_or_else(|| command.to_string());
        self.jobs.push(PortJob {
            id,
            name,
            command: command.to_string(),
            cwd: cwd.to_path_buf(),
            pid: Some(pid),
            expected_port,
            port: None,
            awaiting_port: true,
            started: Instant::now(),
            exited: None,
            stopped: false,
            error: None,
            output,
            child: Arc::new(Mutex::new(Some(child))),
        });
        Ok(id)
    }

    pub fn stop_job(&mut self, id: u64) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.kill();
        }
    }

    pub fn remove_job(&mut self, id: u64) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.kill();
        }
        self.jobs.retain(|j| j.id != id);
    }

    pub fn clear_finished(&mut self) {
        self.jobs.retain(|j| j.running());
    }

    /// Starts a cloudflared quick tunnel for `port`. Requires `cloudflared`.
    pub fn start_tunnel(&mut self, port: u16, job_id: Option<u64>) -> Result<u64, String> {
        if port == 0 {
            return Err("Enter a port number between 1 and 65535.".to_string());
        }
        let Some(bin) = self.cloudflared.clone() else {
            return Err("cloudflared was not found. Install it from https://github.com/cloudflare/cloudflared/releases and set its path, or add it to PATH.".to_string());
        };
        let target = format!("http://127.0.0.1:{port}");
        let mut cmd = Command::new(&bin);
        cmd.arg("tunnel").arg("--no-autoupdate").arg("--url").arg(&target);
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = cmd.spawn().map_err(|e| format!("Could not start cloudflared ({bin}): {e}"))?;
        let pid = child.id();
        let output = Arc::new(Mutex::new(String::new()));
        let url = Arc::new(Mutex::new(None::<String>));
        let error = Arc::new(Mutex::new(None::<String>));
        if let Some(out) = child.stdout.take() {
            spawn_tunnel_reader(out, output.clone(), url.clone(), error.clone());
        }
        if let Some(err) = child.stderr.take() {
            spawn_tunnel_reader(err, output.clone(), url.clone(), error.clone());
        }
        self.next_tunnel_id += 1;
        let id = self.next_tunnel_id;
        self.tunnels.push(CloudflareTunnel {
            id,
            port,
            job_id,
            pid: Some(pid),
            started: Instant::now(),
            url,
            output,
            error,
            stopped: Arc::new(AtomicBool::new(false)),
            exited: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(Some(child))),
        });
        Ok(id)
    }

    pub fn stop_tunnel(&mut self, id: u64) {
        if let Some(t) = self.tunnels.iter_mut().find(|t| t.id == id) {
            t.kill();
        }
    }

    pub fn remove_tunnel(&mut self, id: u64) {
        if let Some(t) = self.tunnels.iter_mut().find(|t| t.id == id) {
            t.kill();
        }
        self.tunnels.retain(|t| t.id != id);
    }

    /// Polls child processes for exit status. Call once per UI tick.
    /// Stops every managed process and tunnel. Called when Patchwork exits so dev servers
    /// and public cloudflared tunnels never keep running invisibly.
    pub fn shutdown_all(&mut self) {
        for job in &mut self.jobs {
            if job.running() {
                job.kill();
            }
        }
        for tunnel in &mut self.tunnels {
            tunnel.kill();
        }
    }

    pub fn poll(&mut self) {
        for job in &mut self.jobs {
            if job.exited.is_some() {
                continue;
            }
            let mut guard = match job.child.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            if let Some(child) = guard.as_mut() {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        job.exited = Some(status.code());
                        *guard = None;
                    }
                    Ok(None) => {}
                    Err(e) => {
                        job.error = Some(e.to_string());
                        job.exited = Some(None);
                        *guard = None;
                    }
                }
            } else {
                job.exited = Some(None);
            }
        }
        for t in &mut self.tunnels {
            if t.stopped.load(Ordering::Relaxed) || t.exited.load(Ordering::Relaxed) {
                continue;
            }
            let mut guard = match t.child.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            if let Some(child) = guard.as_mut() {
                if let Ok(Some(_status)) = child.try_wait() {
                    t.exited.store(true, Ordering::Relaxed);
                    *guard = None;
                }
            } else {
                t.exited.store(true, Ordering::Relaxed);
            }
        }
    }
}

/// Kills a process and its children on Windows.
pub fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

// ---------- Output readers ----------

fn push_output(buf: &Arc<Mutex<String>>, line: &str) {
    if let Ok(mut s) = buf.lock() {
        s.push_str(line);
        s.push('\n');
        if s.len() > OUTPUT_CAP {
            let cut = s.len() - OUTPUT_CAP;
            let idx = s.char_indices().find(|(i, _)| *i >= cut).map(|(i, _)| i).unwrap_or(cut);
            s.drain(..idx);
        }
    }
}

fn spawn_line_reader<R: Read + Send + 'static>(reader: R, out: Arc<Mutex<String>>) {
    let _ = std::thread::Builder::new().name("patchwork-port-log".into()).spawn(move || {
        let mut br = BufReader::new(reader);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match br.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let line = String::from_utf8_lossy(&buf);
                    for part in line.trim_end_matches(['\r', '\n']).split('\r') {
                        push_output(&out, part);
                    }
                }
            }
        }
    });
}

fn spawn_tunnel_reader<R: Read + Send + 'static>(reader: R, out: Arc<Mutex<String>>, url: Arc<Mutex<Option<String>>>, error: Arc<Mutex<Option<String>>>) {
    let _ = std::thread::Builder::new().name("patchwork-tunnel-log".into()).spawn(move || {
        let mut br = BufReader::new(reader);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match br.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let raw = String::from_utf8_lossy(&buf);
                    for line in raw.trim_end_matches(['\r', '\n']).split('\r') {
                        push_output(&out, line);
                        if let Some(found) = parse_tunnel_url(line) {
                            if let Ok(mut u) = url.lock() {
                                if u.is_none() {
                                    *u = Some(found);
                                }
                            }
                        }
                        let lower = line.to_ascii_lowercase();
                        if lower.contains("failed to request quick tunnel") || lower.contains("failed to unmarshal") {
                            if let Ok(mut e) = error.lock() {
                                if e.is_none() {
                                    *e = Some(line.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
        }
    });
}

// ---------- Pure parsers (unit tested) ----------

/// Extracts a port number from a command line when it can be inferred.
pub fn parse_expected_port(command: &str) -> Option<u16> {
    let tokens: Vec<&str> = command.split_whitespace().collect();
    let check = |s: &str| -> Option<u16> {
        let cleaned = s.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | ')' | '('));
        let n: u32 = cleaned.parse().ok()?;
        if (1..=65535).contains(&n) { Some(n as u16) } else { None }
    };
    for (i, tok) in tokens.iter().enumerate() {
        let t = tok.trim_matches(|c: char| matches!(c, '"' | '\''));
        let lower = t.to_ascii_lowercase();
        let flagged = ["-p", "--port", "port"];
        if flagged.contains(&lower.as_str()) {
            if let Some(next) = tokens.get(i + 1) {
                if let Some(p) = check(next) {
                    return Some(p);
                }
            }
        }
        if lower.starts_with("--port=") || lower.starts_with("-p=") || lower.starts_with("port=") {
            if let Some((_, v)) = lower.split_once('=') {
                if let Some(p) = check(v) {
                    return Some(p);
                }
            }
        }
        if lower.contains("port=") {
            if let Some((_, v)) = lower.rsplit_once("port=") {
                let v = v.split(|c: char| c == '&' || c == ' ').next().unwrap_or("");
                if let Some(p) = check(v) {
                    return Some(p);
                }
            }
        }
        if lower.starts_with("-p") && lower.len() > 2 && lower[2..].chars().all(|c| c.is_ascii_digit()) {
            if let Some(p) = check(&lower[2..]) {
                return Some(p);
            }
        }
        if let Some((host, port)) = lower.rsplit_once(':') {
            if (host.contains("localhost") || host.contains("127.0.0.1") || host.contains("0.0.0.0") || host == "[::1]") && host.len() <= 20 {
                if let Some(p) = check(port) {
                    return Some(p);
                }
            }
        }
        if let Some(p) = check(&lower) {
            if i > 0 {
                let prev = tokens[i - 1].to_ascii_lowercase();
                if prev == "http.server" || prev == "serve" || prev == "server" || prev == "-p" || prev == "--port" {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Parses `netstat -ano -p tcp` output into `(local_address, port, pid)` tuples for
/// LISTENING sockets. Duplicate port/PID pairs (IPv4 + IPv6) are collapsed.
pub fn parse_netstat(text: &str) -> Vec<(String, u16, u32)> {
    let mut out: Vec<(String, u16, u32)> = Vec::new();
    let mut seen: HashSet<(u16, u32)> = HashSet::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 5 {
            continue;
        }
        if !cols.iter().any(|c| c.eq_ignore_ascii_case("LISTENING")) {
            continue;
        }
        // Proto Local Foreign State PID (State is localized on some Windows builds, so
        // take local = cols[1], PID = last column).
        let local = cols[1];
        let Some(pid) = cols.last().and_then(|p| p.parse::<u32>().ok()) else { continue };
        let Some(port) = local.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) else { continue };
        if seen.insert((port, pid)) {
            out.push((local.to_string(), port, pid));
        }
    }
    out.sort_by_key(|(_, port, pid)| (*port, *pid));
    out
}

/// Parses `tasklist /FO CSV /NH` output into a PID → image name map.
pub fn parse_tasklist_csv(text: &str) -> HashMap<u32, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        if !line.trim_start().starts_with('"') {
            continue;
        }
        let fields: Vec<String> = line.split("\",\"").map(|f| f.trim_matches('"').to_string()).collect();
        if fields.len() >= 2 {
            if let Ok(pid) = fields[1].trim().parse::<u32>() {
                map.insert(pid, fields[0].trim().to_string());
            }
        }
    }
    map
}

/// Scans the real Windows TCP table and maps PIDs to process names.
pub fn scan_listeners() -> Result<Vec<Listener>, String> {
    #[cfg(windows)]
    let flags = {
        use std::os::windows::process::CommandExt;
        0x0800_0000u32
    };
    let run = |program: &str, args: &[&str]| -> Result<String, String> {
        let mut cmd = Command::new(program);
        cmd.args(args).stdin(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(flags);
        }
        let out = cmd.output().map_err(|e| format!("Could not run {program}: {e}"))?;
        if !out.status.success() {
            return Err(format!("{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    let netstat = run("netstat", &["-ano", "-p", "tcp"])?;
    let names = run("tasklist", &["/FO", "CSV", "/NH"]).map(|t| parse_tasklist_csv(&t)).unwrap_or_default();
    let mut listeners: Vec<Listener> = parse_netstat(&netstat)
        .into_iter()
        .map(|(address, port, pid)| Listener {
            address,
            port,
            pid,
            process: names.get(&pid).cloned().unwrap_or_else(|| format!("PID {pid}")),
        })
        .collect();
    // Collapse the same port+process listed once per address family.
    let mut seen: HashSet<(u16, String)> = HashSet::new();
    listeners.retain(|l| seen.insert((l.port, l.process.clone())));
    listeners.sort_by_key(|l| (l.port, l.pid));
    Ok(listeners)
}

/// Finds a `https://<name>.trycloudflare.com` URL inside a cloudflared log line.
pub fn parse_tunnel_url(line: &str) -> Option<String> {
    let start = line.find("https://")?;
    let rest = &line[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '|' | '"' | '\'' | ')' | '(' | '>' | '<' | ',' | ';'))
        .unwrap_or(rest.len());
    let url = rest[..end].trim_end_matches(['.', ':', ',']);
    if url.contains(".trycloudflare.com") {
        Some(url.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_ports_are_parsed_from_common_commands() {
        assert_eq!(parse_expected_port("python -m http.server 8000"), Some(8000));
        assert_eq!(parse_expected_port("npm run dev -- --port 5173"), Some(5173));
        assert_eq!(parse_expected_port("vite --port=3000"), Some(3000));
        assert_eq!(parse_expected_port("PORT=8080 node server.js"), Some(8080));
        assert_eq!(parse_expected_port("npx serve -l 4000"), None);
        assert_eq!(parse_expected_port("php -S localhost:9000"), Some(9000));
        assert_eq!(parse_expected_port("-p3001 rails s"), Some(3001));
        assert_eq!(parse_expected_port("npm run dev"), None);
        assert_eq!(parse_expected_port("echo 99999"), None);
    }

    #[test]
    fn netstat_and_tasklist_are_parsed() {
        let sample = "\nActive Connections\n\n  Proto  Local Address          Foreign Address        State           PID\n  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1024\n  TCP    127.0.0.1:8000         0.0.0.0:0              LISTENING       4321\n  TCP    [::]:135               [::]:0                 LISTENING       1024\n  TCP    192.168.1.5:5000       1.2.3.4:443            ESTABLISHED     555\n";
        let parsed = parse_netstat(sample);
        assert_eq!(parsed, vec![("0.0.0.0:135".to_string(), 135, 1024), ("127.0.0.1:8000".to_string(), 8000, 4321)]);
        let tasks = "\"python.exe\",\"4321\",\"Console\",\"1\",\"50,000 K\"\r\n\"svchost.exe\",\"1024\",\"Services\",\"0\",\"20,000 K\"\r\n";
        let names = parse_tasklist_csv(tasks);
        assert_eq!(names.get(&4321).map(String::as_str), Some("python.exe"));
        assert_eq!(names.get(&1024).map(String::as_str), Some("svchost.exe"));
    }

    #[test]
    fn tunnel_urls_are_extracted_from_logs() {
        let line = "2026-01-01T00:00:00Z INF |  https://soft-words-sing.trycloudflare.com  |";
        assert_eq!(parse_tunnel_url(line).as_deref(), Some("https://soft-words-sing.trycloudflare.com"));
        assert_eq!(parse_tunnel_url("INF Requesting new quick Tunnel on trycloudflare.com..."), None);
        let line2 = "Your quick Tunnel has been created! Visit it at (it may take some time to be reachable): https://example-test.trycloudflare.com.";
        assert_eq!(parse_tunnel_url(line2).as_deref(), Some("https://example-test.trycloudflare.com"));
    }

    #[test]
    fn listener_assignment_tracks_new_ports() {
        let mut pm = PortManager::new();
        let l = |port, pid, name: &str| Listener { address: format!("127.0.0.1:{port}"), port, pid, process: name.into() };
        // Start a job without an expected port; it cannot be spawned in tests, so build a fake running job.
        let out = Arc::new(Mutex::new(String::new()));
        pm.next_job_id = 1;
        pm.jobs.push(PortJob {
            id: 1,
            name: "npm run dev".into(),
            command: "npm run dev".into(),
            cwd: std::env::temp_dir(),
            pid: Some(999_999),
            expected_port: Some(5173),
            port: None,
            awaiting_port: true,
            started: Instant::now(),
            exited: None,
            stopped: false,
            error: None,
            output: out.clone(),
            child: Arc::new(Mutex::new(None)),
        });
        pm.set_listeners(vec![l(135, 4, "svchost.exe"), l(8000, 5, "python.exe")]);
        // No port matches the job yet.
        assert_eq!(pm.jobs[0].port, None);
        // A new listener appears while the job is running without its expected port.
        pm.set_listeners(vec![l(135, 4, "svchost.exe"), l(8000, 5, "python.exe"), l(5173, 6, "node.exe")]);
        assert_eq!(pm.jobs[0].port, Some(5173));
    }

    #[test]
    fn preexisting_expected_port_is_not_claimed() {
        let mut pm = PortManager::new();
        let l = |port, pid, name: &str| Listener { address: format!("127.0.0.1:{port}"), port, pid, process: name.into() };
        // Scan before any job exists: the service on port 135 is already listening.
        pm.set_listeners(vec![l(135, 4, "svchost.exe")]);
        let out = Arc::new(Mutex::new(String::new()));
        pm.next_job_id = 1;
        pm.jobs.push(PortJob {
            id: 1,
            name: "python -m http.server 135".into(),
            command: "python -m http.server 135".into(),
            cwd: std::env::temp_dir(),
            pid: Some(999_998),
            expected_port: Some(135),
            port: None,
            awaiting_port: true,
            started: Instant::now(),
            exited: None,
            stopped: false,
            error: None,
            output: out.clone(),
            child: Arc::new(Mutex::new(None)),
        });
        // Port 135 is still the pre-existing service, not the job: it must not be claimed.
        pm.set_listeners(vec![l(135, 4, "svchost.exe")]);
        assert_eq!(pm.jobs[0].port, None);
        // A brand new port opened by a child process is attributed to the waiting job.
        pm.set_listeners(vec![l(135, 4, "svchost.exe"), l(9001, 77, "node.exe")]);
        assert_eq!(pm.jobs[0].port, Some(9001));
    }

    #[test]
    fn processes_are_classified_for_the_port_filter() {
        assert_eq!(classify_process("node.exe"), PortKind::Developer);
        assert_eq!(classify_process("python3.12.exe"), PortKind::Developer);
        assert_eq!(classify_process("cloudflared.exe"), PortKind::Developer);
        assert_eq!(classify_process("svchost.exe"), PortKind::System);
        assert_eq!(classify_process("System"), PortKind::System);
        assert_eq!(classify_process("PID 123"), PortKind::System);
        assert_eq!(classify_process("Spotify.exe"), PortKind::Application);
        assert_eq!(classify_process("Discord.exe"), PortKind::Application);
        assert_eq!(classify_process("Nextcloud.exe"), PortKind::Application);
        assert_eq!(classify_process("sshd.exe"), PortKind::Application);
        assert_eq!(classify_process("my-server.exe"), PortKind::Application);
    }

    #[test]
    fn default_port_filter_hides_app_and_service_ports() {
        let pm = PortManager::new();
        let l = |port, pid, name: &str| Listener { address: format!("127.0.0.1:{port}"), port, pid, process: name.into() };
        let svc = l(135, 4, "svchost.exe");
        let spotify = l(57621, 50, "Spotify.exe");
        let node = l(3000, 60, "node.exe");
        assert!(pm.listener_visible(&node, false));
        assert!(!pm.listener_visible(&spotify, false));
        assert!(!pm.listener_visible(&svc, false));
        assert!(pm.listener_visible(&spotify, true));
        let shown = [&svc, &spotify, &node].into_iter().filter(|l| pm.listener_visible(l, false)).count();
        assert_eq!(shown, 1);
    }

    #[test]
    fn managed_ports_are_always_developer_ports() {
        let mut pm = PortManager::new();
        let l = |port, pid, name: &str| Listener { address: format!("127.0.0.1:{port}"), port, pid, process: name.into() };
        let svc = l(135, 4, "svchost.exe");
        let spotify = l(57621, 50, "Spotify.exe");
        let custom = l(9999, 42, "my-server.exe");
        assert_eq!(pm.listener_kind(&svc), PortKind::System);
        assert_eq!(pm.listener_kind(&spotify), PortKind::Application);
        assert_eq!(pm.listener_kind(&custom), PortKind::Application);
        let out = Arc::new(Mutex::new(String::new()));
        pm.next_job_id = 1;
        pm.jobs.push(PortJob {
            id: 1,
            name: "custom".into(),
            command: "my-server".into(),
            cwd: std::env::temp_dir(),
            pid: Some(42),
            expected_port: None,
            port: Some(9999),
            awaiting_port: false,
            started: Instant::now(),
            exited: None,
            stopped: false,
            error: None,
            output: out,
            child: Arc::new(Mutex::new(None)),
        });
        assert_eq!(pm.listener_kind(&custom), PortKind::Developer);
        assert_eq!(pm.listener_kind(&svc), PortKind::System);
        assert_eq!(pm.listener_kind(&spotify), PortKind::Application);
    }
}

//! Port manager handlers: listener scans, dev-command jobs, cloudflared quick tunnels.

use crate::app::App;
use crate::message::Message;
use crate::state::PortsMsg;
use crate::update::run_blocking;
use iced::Task;
use std::path::PathBuf;
use std::time::Instant;

impl App {
    /// Folder used for new port jobs: the open local repository, or the first workspace repository.
    pub(crate) fn ports_cwd(&self) -> Option<PathBuf> {
        if let Some(cur) = &self.local.current {
            return Some(cur.path.clone());
        }
        self.workspace_paths().into_iter().next()
    }

    pub(crate) fn ports_scan_task(&mut self) -> Task<Message> {
        self.ports_ui.scanning = true;
        self.ports_ui.last_scan = Some(Instant::now());
        Task::perform(
            async move { run_blocking(crate::ports::scan_listeners).await.and_then(|r| r) },
            |r| Message::Ports(PortsMsg::ListenersLoaded(r)),
        )
    }

    pub(crate) fn update_ports(&mut self, msg: PortsMsg) -> Task<Message> {
        match msg {
            PortsMsg::RefreshListeners => self.ports_scan_task(),
            PortsMsg::ListenersLoaded(result) => {
                self.ports_ui.scanning = false;
                match result {
                    Ok(list) => self.ports.set_listeners(list),
                    Err(e) => {
                        self.toast_error(format!("Could not read open ports: {e}"));
                    }
                }
                Task::none()
            }
            PortsMsg::CommandChanged(v) => {
                self.ports_ui.command_input = v;
                Task::none()
            }
            PortsMsg::RunCommand => {
                let command = self.ports_ui.command_input.trim().to_string();
                self.start_port_job(command, None)
            }
            PortsMsg::RunPreset(command) => self.start_port_job(command.to_string(), None),
            PortsMsg::StopJob(id) => {
                self.ports.stop_job(id);
                self.toast_success("Stopped process.");
                Task::none()
            }
            PortsMsg::RemoveJob(id) => {
                if let Some(j) = self.ports.jobs.iter().find(|j| j.id == id) {
                    if j.running() {
                        self.ports.stop_job(id);
                    }
                }
                self.ports.remove_job(id);
                if self.ports_ui.expanded_job == Some(id) {
                    self.ports_ui.expanded_job = None;
                }
                Task::none()
            }
            PortsMsg::ToggleJob(id) => {
                self.ports_ui.expanded_job = if self.ports_ui.expanded_job == Some(id) { None } else { Some(id) };
                self.ports_ui.expanded_at = Instant::now();
                Task::none()
            }
            PortsMsg::AskShare(port) => {
                self.ports_ui.share_confirm = Some(port);
                Task::none()
            }
            PortsMsg::CancelShare => {
                self.ports_ui.share_confirm = None;
                Task::none()
            }
            PortsMsg::ClearFinished => {
                self.ports.clear_finished();
                Task::none()
            }
            PortsMsg::StartTunnel { port, job_id } => {
                self.ports_ui.share_confirm = None;
                if port == 0 {
                    self.toast_error("Enter a port number between 1 and 65535.");
                    return Task::none();
                }
                match self.ports.start_tunnel(port, job_id) {
                    Ok(id) => {
                        self.toast_success(format!("Starting a cloudflared quick tunnel for port {port}."));
                        self.ports_ui.expanded_tunnel = Some(id);
                        self.ports_ui.expanded_at = Instant::now();
                    }
                    Err(e) => self.toast_error(e),
                }
                Task::none()
            }
            PortsMsg::StopTunnel(id) => {
                self.ports.stop_tunnel(id);
                self.toast_success("Stopped tunnel.");
                Task::none()
            }
            PortsMsg::RemoveTunnel(id) => {
                self.ports.remove_tunnel(id);
                if self.ports_ui.expanded_tunnel == Some(id) {
                    self.ports_ui.expanded_tunnel = None;
                }
                Task::none()
            }
            PortsMsg::ToggleTunnel(id) => {
                self.ports_ui.expanded_tunnel = if self.ports_ui.expanded_tunnel == Some(id) { None } else { Some(id) };
                self.ports_ui.expanded_at = Instant::now();
                Task::none()
            }
            PortsMsg::TunnelPortChanged(v) => {
                self.ports_ui.tunnel_port = v.chars().filter(|c| c.is_ascii_digit()).take(5).collect();
                Task::none()
            }
            PortsMsg::TunnelPortStart => {
                let port: u16 = self.ports_ui.tunnel_port.trim().parse().unwrap_or(0);
                self.update_ports(PortsMsg::StartTunnel { port, job_id: None })
            }
            PortsMsg::CloudflaredPathChanged(v) => {
                self.ports_ui.cloudflared_input = v;
                Task::none()
            }
            PortsMsg::SaveCloudflaredPath => {
                let path = self.ports_ui.cloudflared_input.trim().to_string();
                self.settings.cloudflared_path = path.clone();
                self.save_settings();
                match self.ports.detect_cloudflared(&path) {
                    Some(found) => {
                        self.toast_success(format!("cloudflared is ready: {found}"));
                    }
                    None => {
                        self.toast_error("cloudflared was not found. Download it from https://github.com/cloudflare/cloudflared/releases, then set the path to cloudflared.exe.");
                    }
                }
                Task::none()
            }
            PortsMsg::RefreshCloudflared => {
                let path = self.ports_ui.cloudflared_input.clone();
                match self.ports.detect_cloudflared(&path) {
                    Some(found) => {
                        self.toast_success(format!("cloudflared found: {found}"));
                    }
                    None => {
                        self.toast_error("cloudflared was not found in PATH or the given path.");
                    }
                }
                Task::none()
            }
        }
    }

    fn start_port_job(&mut self, command: String, label: Option<String>) -> Task<Message> {
        if command.trim().is_empty() {
            self.toast_error("Enter a command to run.");
            return Task::none();
        }
        let Some(cwd) = self.ports_cwd() else {
            self.toast_error("Open a local repository or workspace first. Development commands run inside that folder.");
            return Task::none();
        };
        match self.ports.start_job(&command, &cwd, label.clone()) {
            Ok(id) => {
                if label.is_none() {
                    self.ports_ui.command_input.clear();
                }
                self.ports_ui.expanded_job = Some(id);
                self.ports_ui.expanded_at = Instant::now();
                // Take a quick listener snapshot so a new port can be matched right away.
                self.ports_ui.last_scan = Some(Instant::now());
                self.toast_success(format!("Started `{command}` in {}", cwd.display()));
            }
            Err(e) => self.toast_error(e),
        }
        Task::none()
    }
}

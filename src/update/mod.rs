//! Update handlers. `mod.rs` owns shell behaviour (window, keyboard, palette, commands, ticks)
//! and re-exports the feature-specific handlers implemented in submodules.

use crate::app::App;
use crate::config::{shortcut_description, Binding, DEFAULT_SHORTCUTS};
use crate::message::Message;
use crate::state::*;
use crate::windows;
use iced::keyboard::key::Named;
use iced::keyboard::{self, Key};
use iced::window;
use iced::Task;
use std::time::{Duration, Instant};

pub(crate) mod auth;
pub(crate) mod cloudflare;
pub(crate) mod editor;
pub(crate) mod github_a;
pub(crate) mod github_b;
pub(crate) mod local;
pub(crate) mod misc;
pub(crate) mod ports;
pub(crate) mod self_update;
pub(crate) mod templates;

/// Runs a blocking closure (git, file I/O) on tokio's blocking thread pool.
pub(crate) async fn run_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tokio::task::spawn_blocking(f).await.map_err(|e| format!("Background task failed: {e}"))
}

pub(crate) fn api_err(e: crate::github::ApiError) -> String {
    e.user_message()
}

/// Background update checks run at most once per day.
const BACKGROUND_UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);

/// True when no update check has run yet, or the 24-hour interval has elapsed.
fn background_update_due(last: Option<Instant>, now: Instant) -> bool {
    last.map(|t| now.duration_since(t) >= BACKGROUND_UPDATE_INTERVAL)
        .unwrap_or(true)
}

/// Palette groups shown by Ctrl+P quick open: repositories, branches and settings.
fn palette_group_in_quick_open(group: &str) -> bool {
    matches!(group, "Repositories" | "Local repositories" | "Branches" | "Settings")
}

impl App {
    // ---------- Ticks & periodic work ----------

    pub(crate) fn handle_tick(&mut self, now: Instant) -> Task<Message> {
        self.tick_count = self.tick_count.wrapping_add(1);
        let _ = windows::apply_window_icon();
        let mut tasks: Vec<Task<Message>> = Vec::new();

        // Expire toasts.
        self.toasts.retain(|t| now.duration_since(t.created) < crate::state::TOAST_LIFETIME);
        if let Some((_, at)) = &self.editor.status {
            if now.duration_since(*at) > Duration::from_secs(4) {
                self.editor.status = None;
            }
        }

        // Apply terminal size requests and detect exited processes.
        let mut exited: Vec<(u64, u64)> = Vec::new();
        for s in &mut self.terminals.sessions {
            s.apply_pending_resize();
            if s.alive.load(std::sync::atomic::Ordering::Relaxed) == false {
                exited.push((s.id, s.id));
            }
        }
        let _ = exited;

        // Port manager: always poll job exits and tunnel URLs; scan listeners only while the
        // Ports & tunnels screen is open so idle sessions do not spawn netstat/tasklist constantly.
        self.ports.poll();
        if matches!(self.route, Route::Ports)
            && !self.ports_ui.scanning
            && now.duration_since(self.ports_ui.last_scan.unwrap_or(now - Duration::from_secs(10))) > Duration::from_secs(3)
        {
            tasks.push(self.ports_scan_task());
        }

        // System theme awareness.
        if now.duration_since(self.last_system_theme_check) > Duration::from_secs(4) {
            self.last_system_theme_check = now;
            let dark = windows::system_prefers_dark();
            if dark != self.system_dark {
                self.system_dark = dark;
                if self.settings.theme == crate::config::ThemeChoice::System {
                    self.apply_theme();
                }
            }
        }

        // Deep-link inbox from other instances (throttled).
        if now.duration_since(self.last_inbox_poll) > Duration::from_millis(600) {
            self.last_inbox_poll = now;
            tasks.push(self.check_inbox());
        }

        // Auth expiration surfaced by the API layer.
        if crate::github::auth_expired() {
            crate::github::clear_auth_expired();
            self.toast_error("GitHub rejected the saved credential (401). Sign in again to continue.");
        }

        // Device flow polling.
        if let Some(due) = self.login.next_poll {
            if now >= due && self.login.device.is_some() && !self.login.busy {
                tasks.push(self.poll_device_once());
            }
        }

        // Periodic background notification polling.
        if self.signed_in() && self.settings.notifications_enabled {
            let interval = Duration::from_secs(self.settings.notification_poll_secs.max(30));
            let due = self.notifications.last_poll.map(|t| now.duration_since(t) >= interval).unwrap_or(true);
            if due {
                self.notifications.last_poll = Some(now);
                let gh = self.github.clone();
                tasks.push(Task::perform(
                    async move {
                        tokio::time::timeout(Duration::from_secs(20), gh.notifications(false, false))
                            .await
                            .unwrap_or_else(|_| Err(crate::github::ApiError::network("Notification request timed out.")))
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Notifications(NotificationsMsg::Polled(r)),
                ));
            }
        }

        // Background auto-fetch for the active local repository.
        if self.settings.auto_fetch_minutes > 0 {
            let interval = Duration::from_secs(self.settings.auto_fetch_minutes * 60);
            if now.duration_since(self.last_auto_fetch) >= interval {
                self.last_auto_fetch = now;
                if let Some(git) = self.local_git() {
                    if self.remote_has_any(&git) && !self.local.busy {
                        tasks.push(Task::perform(
                            run_blocking(move || git.fetch(None, true).map_err(|e| e.to_string())),
                            |r| match r {
                                Ok(Ok(out)) => Message::Local(LocalMsg::OpDone { label: "Auto-fetch".into(), result: Ok(out), reload: true }),
                                Ok(Err(e)) => Message::Local(LocalMsg::OpDone { label: "Auto-fetch".into(), result: Err(e), reload: false }),
                                Err(e) => Message::Local(LocalMsg::OpDone { label: "Auto-fetch".into(), result: Err(e), reload: false }),
                            },
                        ));
                    }
                }
            }
        }

        // Background update check: once after startup, then once every 24 hours while open.
        // Failures stay silent; a newer release only shows the title-bar update button.
        if !self.update.checking
            && !self.update.downloading
            && !self.update.installing
            && background_update_due(self.last_update_check, now)
        {
            self.last_update_check = Some(now);
            tasks.push(self.check_updates_task_silent());
        }

        // Auto-refresh the workflow view (and live logs) while the run or the selected job is active.
        if let Some(detail) = &self.actions.run_detail {
            let run_active = detail
                .run
                .ready()
                .map(|r| r.status.as_deref().map(|s| s != "completed").unwrap_or(false))
                .unwrap_or(false);
            let job_active = detail
                .selected_job
                .and_then(|id| detail.jobs.ready().and_then(|jobs| jobs.iter().find(|j| j.id == id)))
                .map(|j| j.status.as_deref().map(|s| s != "completed").unwrap_or(false))
                .unwrap_or(false);
            if (run_active || job_active) && self.tick_count % 20 == 0 {
                tasks.push(self.update_actions(ActionsMsg::RefreshRun));
            }
        }
        // Poll a running workflow list while it is visible.
        if matches!(self.route, Route::Actions) && self.tick_count % 25 == 0 && self.actions.run_detail.is_none() {
            if let Some((owner, repo)) = self.actions.repo.clone() {
                let gh = self.github.clone();
                let wf = self.actions.selected_workflow;
                let status = self.actions.status_filter.clone();
                let branch = self.actions.branch_filter.clone();
                let page = self.actions.page;
                tasks.push(Task::perform(
                    async move {
                        gh.workflow_runs(&owner, &repo, wf, Some(status.as_str()), Some(branch.as_str()), page)
                            .await
                            .map_err(|e| e.user_message())
                    },
                    move |result| Message::Actions(ActionsMsg::RunsLoaded { page, result }),
                ));
            }
        }

        Task::batch(tasks)
    }

    fn remote_has_any(&self, git: &crate::git::Git) -> bool {
        git.remotes().map(|r| !r.is_empty()).unwrap_or(false)
    }

    // ---------- Window events ----------

    pub(crate) fn handle_window_event(&mut self, _id: window::Id, event: window::Event) -> Task<Message> {
        match event {
            window::Event::FileHovered(_) => {
                if matches!(self.modal, Some(Modal::NewIssue(_)) | Some(Modal::NewPull(_))) {
                    return self.update_modal(ModalMsg::ComposerHover(true));
                }
                Task::none()
            }
            window::Event::FileDropped(path) => {
                if matches!(self.modal, Some(Modal::NewIssue(_)) | Some(Modal::NewPull(_))) {
                    return self.update_modal(ModalMsg::ComposerFileDropped(path));
                }
                Task::none()
            }
            window::Event::FilesHoveredLeft => {
                if matches!(self.modal, Some(Modal::NewIssue(_)) | Some(Modal::NewPull(_))) {
                    return self.update_modal(ModalMsg::ComposerHover(false));
                }
                Task::none()
            }
            window::Event::CloseRequested => {
                if !self.editor.bypass_leave_guard && self.editor.files.iter().any(|f| f.is_dirty()) {
                    self.confirm(
                        "Close Patchwork with unsaved changes?",
                        "One or more editor files have unsaved changes. Save them before closing, or close without saving.",
                        "Close without saving",
                        true,
                        PendingAction::CloseApp,
                    );
                    return Task::none();
                }
                self.editor.bypass_leave_guard = false;
                self.save_settings();
                crate::clone::cancel();
                self.terminal_ui.focused = false;
                if let Some(id) = self.window_id {
                    return window::close(id);
                }
                Task::none()
            }
            window::Event::Closed => {
                self.save_settings();
                crate::clone::cancel();
                self.terminals.close_all();
                // Never leave dev servers or public tunnels running invisibly after exit.
                self.ports.shutdown_all();
                iced::exit()
            }
            _ => Task::none(),
        }
    }

    // ---------- Keyboard ----------

    pub(crate) fn handle_keyboard(&mut self, event: keyboard::Event) -> Task<Message> {
        let (key, modifiers, text) = match event {
            keyboard::Event::KeyPressed { key, modifiers, text, .. } => (key, modifiers, text),
            keyboard::Event::KeyReleased { .. } => return Task::none(),
            _ => return Task::none(),
        };
        let ctrl = modifiers.control();
        let shift = modifiers.shift();
        let alt = modifiers.alt();
        let name = key_name(&key);
        let text_str = text.as_deref();

        // 0. Welcome tour overlay: arrow keys and Enter move through the pages, Esc closes it.
        if self.tutorial.open {
            match name.as_str() {
                "escape" => return self.update_tutorial(TutorialMsg::Skip),
                "arrowright" => return self.update_tutorial(TutorialMsg::Next),
                "arrowleft" => return self.update_tutorial(TutorialMsg::Back),
                "enter" if !ctrl && !alt => return self.update_tutorial(TutorialMsg::Next),
                _ => return Task::none(),
            }
        }

        // 1. Shortcut capture in Settings.
        if let Some(action) = self.settings_ui.capture_action.clone() {
            if name == "escape" {
                self.settings_ui.capture_action = None;
                self.settings_ui.capture_error = None;
                return Task::none();
            }
            if matches!(name.as_str(), "control" | "shift" | "alt" | "super" | "meta") {
                return Task::none();
            }
            if ctrl || alt {
                let label = format_binding(ctrl, shift, alt, &name);
                if Binding::parse(&label).is_some() {
                    self.settings.shortcuts.insert(action.clone(), label.clone());
                    self.settings_ui.capture_action = None;
                    self.settings_ui.capture_error = None;
                    self.save_settings();
                    self.toast_success(format!("Shortcut set to {label}"));
                } else {
                    self.settings_ui.capture_error = Some("That key combination cannot be used. Press a key with Ctrl or Alt.".into());
                }
            } else {
                self.settings_ui.capture_error = Some("Shortcuts need Ctrl or Alt. Press Esc to cancel.".into());
            }
            return Task::none();
        }

        // 2. Login screen. Text inputs handle Enter themselves. Keep only the command
        // palette shortcut available so appearance can be changed before sign-in; the
        // palette is an overlay, so its own navigation runs when it is open.
        if !self.signed_in() && !self.login.guest && !self.palette.open {
            if (ctrl || alt) && binding_hit(&self.settings, "open_palette", &name, ctrl, shift, alt) {
                return self.handle_command(CommandId::OpenPalette);
            }
            return Task::none();
        }

        // 3. Command palette navigation.
        if self.palette.open {
            if ctrl && !shift && !alt && name == "p" {
                return self.update_palette(PaletteMsg::OpenQuick);
            }
            if ctrl && !shift && !alt && name == "k" {
                return self.update_palette(PaletteMsg::Open);
            }
            match name.as_str() {
                "escape" => return self.update_palette(PaletteMsg::Close),
                "arrowdown" => return self.update_palette(PaletteMsg::MoveDown),
                "arrowup" => return self.update_palette(PaletteMsg::MoveUp),
                "enter" => return self.update_palette(PaletteMsg::Execute),
                _ => return Task::none(),
            }
        }

        // 4. Modal navigation.
        if self.modal.is_some() {
            if name == "escape" && !ctrl && !alt {
                return self.update_modal(ModalMsg::Close);
            }
            if name == "enter" && ctrl {
                return self.update_modal(ModalMsg::Confirm);
            }
            return Task::none();
        }

        // 5. Panel overlays (issue / pull / run detail): Escape closes them.
        if name == "escape" && self.actions.run_detail.is_some() {
            return self.update_actions(ActionsMsg::CloseRun);
        }
        if name == "escape" && (self.issue_view.is_some() || self.pull_view.is_some()) {
            return self.go_back();
        }

        // 6. Terminal focused: send the key to the PTY.
        if matches!(self.route, Route::Terminal)
            && self.terminal_ui.search_open
            && name == "escape"
            && !ctrl
            && !alt
            && !self.terminal_ui.focused
        {
            return self.update_terminal_ui(TerminalMsg::CloseSearch);
        }
        if self.terminal_ui.focused && matches!(self.route, Route::Terminal) {
            if let Some(session_id) = self.terminal_ui.active {
                // Ctrl+Shift+C copies the selected rows, or the visible screen when nothing is selected.
                if ctrl && shift && name == "c" {
                    if self.terminal_ui.selection.is_some() {
                        self.copy_terminal_selection(session_id);
                    } else {
                        let copied = self.terminals.get(session_id).map(|s| s.with_screen(|sc| sc.contents())).unwrap_or_default();
                        if !copied.trim().is_empty() {
                            if arboard::Clipboard::new().and_then(|mut c| c.set_text(copied)).is_ok() {
                                self.toast(BadgeKind::Info, "Copied terminal screen text.");
                            }
                        }
                    }
                    return Task::none();
                }
                if ctrl && shift && name == "f" {
                    return self.update_terminal_ui(TerminalMsg::ToggleSearch);
                }
                if ctrl && shift && name == "v" {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        if let Ok(text) = cb.get_text() {
                            if let Some(s) = self.terminals.get(session_id) {
                                s.write(text.replace('\n', "\r").as_bytes());
                            }
                        }
                    }
                    return Task::none();
                }
                // Ctrl+Shift+Escape releases keyboard focus back to the UI.
                if ctrl && shift && name == "escape" {
                    return self.update_terminal_ui(TerminalMsg::Blur);
                }
                if let Some(bytes) = crate::terminal::encode_key(&key, modifiers, text_str) {
                    if let Some(s) = self.terminals.get(session_id) {
                        s.write(&bytes);
                    }
                }
                return Task::none();
            }
        }

        // 7. Global shortcut table.
        if name == "f5" && !ctrl && !alt {
            return self.update_palette(PaletteMsg::Close).chain(self.refresh_current());
        }
        if alt && !ctrl && name == "arrowleft" {
            return self.go_back();
        }
        // Editor-specific bindings act only while the editor route is visible.
        if matches!(self.route, Route::Editor) {
            if name == "tab" && !ctrl && !alt && !shift && !self.editor.find_open && !self.editor.goto_open {
                return self.update_editor(EditorMsg::InsertTab);
            }
            if binding_hit(&self.settings, "save_file", &name, ctrl, shift, alt) {
                return self.update_editor(EditorMsg::SaveActive);
            }
            if binding_hit(&self.settings, "save_all_files", &name, ctrl, shift, alt) {
                return self.update_editor(EditorMsg::SaveAll);
            }
            if binding_hit(&self.settings, "find_in_file", &name, ctrl, shift, alt) {
                return self.update_editor(EditorMsg::ToggleFind);
            }
            if binding_hit(&self.settings, "goto_line", &name, ctrl, shift, alt) {
                return self.update_editor(EditorMsg::ToggleGoto);
            }
            if self.editor.goto_open && name == "enter" && !ctrl && !alt {
                return self.update_editor(EditorMsg::GotoLineSubmit);
            }
            if name == "escape" && self.editor.goto_open {
                return self.update_editor(EditorMsg::CloseGoto);
            }
            if name == "escape" && self.editor.find_open {
                return self.update_editor(EditorMsg::CloseFind);
            }
        }

        if ctrl || alt {
            for (action, _) in DEFAULT_SHORTCUTS {
                if matches!(*action, "save_file" | "save_all_files" | "find_in_file" | "goto_line") {
                    continue;
                }
                if binding_hit(&self.settings, action, &name, ctrl, shift, alt) {
                    if let Some(command) = shortcut_command(action) {
                        return self.handle_command(command);
                    }
                }
            }
        }
        Task::none()
    }

    // ---------- Palette ----------

    pub(crate) fn filtered_palette(&self) -> Vec<PaletteEntry> {
        let entries: Vec<PaletteEntry> = self
            .palette_entries()
            .into_iter()
            .filter(|e| !self.palette.quick_open || palette_group_in_quick_open(e.group))
            .collect();
        let q = self.palette.query.trim();
        if q.is_empty() {
            return entries.into_iter().take(80).collect();
        }
        let mut scored: Vec<(i32, PaletteEntry)> = entries
            .into_iter()
            .filter_map(|e| {
                let hay = format!("{} {}", e.label, e.group);
                let score = crate::util::fuzzy_match(q, &hay)?;
                // Prefer matches starting at a word boundary in the label.
                let bonus = if e.label.to_lowercase().starts_with(&q.to_lowercase()) { 50 } else { 0 };
                Some((score + bonus, e))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.into_iter().take(60).map(|(_, e)| e).collect()
    }

    fn open_palette(&mut self, quick_open: bool) -> Task<Message> {
        self.palette.open = true;
        self.palette.quick_open = quick_open;
        self.palette.query.clear();
        self.palette.selected = 0;
        self.anim.begin_palette();
        let mut tasks: Vec<Task<Message>> = vec![iced::widget::text_input::focus(
            iced::widget::text_input::Id::new("patchwork-palette-query"),
        )];
        // Quick open lists the current repository's branches. Load them on demand so the list
        // is useful even when the Local screen was not opened in this session.
        if let Some(cur) = self.local.current.clone() {
            if matches!(self.local.branches, Load::Idle | Load::Failed(_)) {
                self.local.branches = Load::Loading;
                let path = cur.path;
                tasks.push(local::git_task(
                    path,
                    |g| g.branches().map_err(|e| e.to_string()),
                    |r| Message::Local(LocalMsg::BranchesLoaded(r)),
                ));
            }
        }
        Task::batch(tasks)
    }

    pub(crate) fn update_palette(&mut self, msg: PaletteMsg) -> Task<Message> {
        match msg {
            PaletteMsg::Open => self.open_palette(false),
            PaletteMsg::OpenQuick => self.open_palette(true),
            PaletteMsg::Close => {
                self.close_palette_animated();
                Task::none()
            }
            PaletteMsg::Query(q) => {
                if self.palette.open {
                    self.palette.query = q;
                    self.palette.selected = 0;
                }
                Task::none()
            }
            PaletteMsg::Select(i) => {
                if self.palette.open {
                    self.palette.selected = i;
                }
                Task::none()
            }
            PaletteMsg::MoveUp => {
                if self.palette.open && self.palette.selected > 0 {
                    self.palette.selected -= 1;
                }
                Task::none()
            }
            PaletteMsg::MoveDown => {
                if self.palette.open {
                    let len = self.filtered_palette().len();
                    if self.palette.selected + 1 < len {
                        self.palette.selected += 1;
                    }
                }
                Task::none()
            }
            PaletteMsg::Execute => {
                if !self.palette.open {
                    return Task::none();
                }
                let entries = self.filtered_palette();
                if let Some(e) = entries.get(self.palette.selected).or_else(|| entries.first()) {
                    let command = e.command.clone();
                    self.close_palette_animated();
                    return self.handle_command(command);
                }
                Task::none()
            }
            PaletteMsg::ExecuteIndex(i) => {
                if !self.palette.open {
                    return Task::none();
                }
                let entries = self.filtered_palette();
                if let Some(e) = entries.get(i) {
                    let command = e.command.clone();
                    self.close_palette_animated();
                    return self.handle_command(command);
                }
                Task::none()
            }
        }
    }

    // ---------- Welcome tour ----------

    pub(crate) fn update_tutorial(&mut self, msg: TutorialMsg) -> Task<Message> {
        match msg {
            TutorialMsg::Open => {
                self.close_palette_animated();
                let guest = !self.signed_in() && self.login.guest;
                self.open_tutorial(guest);
                Task::none()
            }
            TutorialMsg::Next => {
                if !self.tutorial.open {
                    return Task::none();
                }
                if self.tutorial.advance() {
                    self.finish_tutorial();
                }
                Task::none()
            }
            TutorialMsg::Back => {
                if self.tutorial.open {
                    self.tutorial.retreat();
                }
                Task::none()
            }
            TutorialMsg::Skip => {
                if self.tutorial.open {
                    self.finish_tutorial();
                }
                Task::none()
            }
            TutorialMsg::Noop => Task::none(),
        }
    }

    fn finish_tutorial(&mut self) {
        self.close_tutorial();
        if !self.settings.tutorial_done {
            self.settings.tutorial_done = true;
            self.save_settings();
        }
    }

    // ---------- Commands ----------

    pub(crate) fn handle_command(&mut self, cmd: CommandId) -> Task<Message> {
        match cmd {
            CommandId::Navigate(route) => self.navigate(route),
            CommandId::Refresh => self.refresh_current().chain(Task::done(Message::ToastDismiss(0))),
            CommandId::ToggleSidebar => {
                self.sidebar_visible = !self.sidebar_visible;
                self.settings.sidebar_visible = self.sidebar_visible;
                self.save_settings();
                Task::none()
            }
            CommandId::OpenPalette => self.update_palette(PaletteMsg::Open),
            CommandId::QuickOpen => self.update_palette(PaletteMsg::OpenQuick),
            CommandId::SwitchBranch(name) => self.update_local(LocalMsg::SwitchBranch(name)),
            CommandId::NewTerminal => {
                let nav = self.navigate(Route::Terminal);
                let new = self.update_terminal_ui(TerminalMsg::New);
                Task::batch(vec![nav, new])
            }
            CommandId::TerminalInRepo => {
                let nav = self.navigate(Route::Terminal);
                let new = self.update_terminal_ui(TerminalMsg::NewInCwd);
                Task::batch(vec![nav, new])
            }
            CommandId::OpenSettingsSection(section) => {
                self.settings_ui.section = section;
                self.navigate(Route::Settings)
            }
            CommandId::OpenTutorial => self.update_tutorial(TutorialMsg::Open),
            CommandId::Theme(theme) => {
                self.settings.theme = theme;
                self.apply_theme();
                self.save_settings();
                self.toast_success(format!("Theme set to {}", theme.label()));
                Task::none()
            }
            CommandId::Accent(accent) => {
                self.settings.accent = accent;
                self.apply_theme();
                self.save_settings();
                self.toast_success(format!("Accent set to {}", accent.label()));
                Task::none()
            }
            CommandId::SwitchAccount(id) => self.switch_account(id),
            CommandId::LogoutCurrent => {
                if let Some(acc) = self.active_account.clone() {
                    self.confirm(
                        &format!("Sign out of @{}?", acc.login),
                        "The saved token for this account will be removed from Windows Credential Manager. Local repositories are not affected.",
                        "Sign out",
                        true,
                        PendingAction::Logout { id: acc.id, login: acc.login.clone() },
                    );
                }
                Task::none()
            }
            CommandId::SwitchWorkspace(id) => self.update_workspace(WorkspaceMsg::Select(id)),
            CommandId::OpenLocalRepo(path) => self.update_local(LocalMsg::OpenRepo(path)),
            CommandId::LocalFetch => self.update_local(LocalMsg::Fetch),
            CommandId::LocalPull => self.update_local(LocalMsg::Pull),
            CommandId::LocalPush => self.update_local(LocalMsg::Push),
            CommandId::LocalPublish => self.update_local(LocalMsg::PublishBranch),
            CommandId::LocalCommit => self.update_local(LocalMsg::Commit),
            CommandId::LocalRefresh => self.update_local(LocalMsg::Refresh),
            CommandId::OpenRepository => self.update_local(LocalMsg::AddExisting),
            CommandId::NewBranchDialog => self.update_local(LocalMsg::NewBranchDialog),
            CommandId::NewWorkspaceDialog => self.update_workspace(WorkspaceMsg::New),
            CommandId::AddCurrentRepoToWorkspace => {
                if let Some(r) = self.local.current.clone() {
                    self.update_workspace(WorkspaceMsg::AddRepoPath { workspace_id: self.workspace.active.unwrap_or(0), path: r.path.to_string_lossy().into_owned() })
                } else {
                    self.toast(BadgeKind::Warning, "Open a local repository first.");
                    Task::none()
                }
            }
            CommandId::OpenCurrentInExplorer => self.update_local(LocalMsg::OpenInExplorer),
            CommandId::OpenCurrentInEditor => self.update_local(LocalMsg::OpenInEditor),
            CommandId::OpenCurrentInTerminal => self.update_local(LocalMsg::OpenInTerminal),
            CommandId::SaveEditorFile => self.update_editor(EditorMsg::SaveActive),
            CommandId::SaveAllEditorFiles => self.update_editor(EditorMsg::SaveAll),
            CommandId::EditorGoToLine => self.update_editor(EditorMsg::ToggleGoto),
            CommandId::ToggleEditorPreview => self.update_editor(EditorMsg::ToggleMarkdownPreview),
            CommandId::CloseEditorFile => match self.editor.active {
                Some(id) => self.update_editor(EditorMsg::Close(id)),
                None => Task::none(),
            },
            CommandId::OpenFileDialog => self.update_editor(EditorMsg::OpenDialog),
            CommandId::CheckUpdates => self.update_settings(SettingsMsg::CheckUpdates),
            CommandId::ClearHttpCache => self.update_settings(SettingsMsg::ClearHttpCache),
            CommandId::OpenInBrowser(url) => {
                if let Err(e) = crate::util::open_url(&url) {
                    self.toast_error(format!("Could not open the browser: {e}"));
                }
                Task::none()
            }
            CommandId::CopyText(label, text) => {
                match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
                    Ok(()) => self.toast_success(format!("Copied {label}.")),
                    Err(e) => self.toast_error(format!("Could not copy: {e}")),
                }
                Task::none()
            }
            CommandId::GoBack => self.go_back(),
            CommandId::DismissAuthExpired => {
                self.auth_banner = None;
                Task::none()
            }
            CommandId::CopyDiagnostics => {
                let text = self.diagnostics_text();
                match arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
                    Ok(()) => self.toast_success("Diagnostics copied to the clipboard."),
                    Err(e) => self.toast_error(format!("Could not copy diagnostics: {e}")),
                }
                Task::none()
            }
        }
    }

    pub(crate) fn diagnostics_text(&self) -> String {
        let rate = crate::github::current_rate();
        format!(
            "Patchwork {}\nWindows: {}\nGit: {}\nTheme: {} / {}\nSigned in: {}\nAccounts: {}\nAPI {} remaining: {}/{} (resets {})\nLocal repository: {}\nTerminal sessions: {}\n",
            env!("CARGO_PKG_VERSION"),
            windows::windows_version(),
            crate::git::git_version().unwrap_or_else(|| "not found".into()),
            self.settings.theme.label(),
            self.settings.accent.label(),
            if self.signed_in() { self.login_name() } else { "no".into() },
            self.accounts.len(),
            rate.resource,
            rate.remaining,
            rate.limit,
            crate::util::format_timestamp_time(rate.reset_at),
            self.local.current.as_ref().map(|r| r.path.display().to_string()).unwrap_or_else(|| "none".into()),
            self.terminals.sessions.len(),
        )
    }
}

/// Lower-case key identifier used by the shortcut binding parser.
pub(crate) fn key_name(key: &Key) -> String {
    match key {
        Key::Character(s) => s.to_lowercase(),
        Key::Named(named) => match named {
            Named::Space => "space".into(),
            Named::Enter => "enter".into(),
            Named::Tab => "tab".into(),
            Named::Escape => "escape".into(),
            Named::Backspace => "backspace".into(),
            Named::Delete => "delete".into(),
            Named::Insert => "insert".into(),
            Named::Home => "home".into(),
            Named::End => "end".into(),
            Named::PageUp => "pageup".into(),
            Named::PageDown => "pagedown".into(),
            Named::ArrowUp => "arrowup".into(),
            Named::ArrowDown => "arrowdown".into(),
            Named::ArrowLeft => "arrowleft".into(),
            Named::ArrowRight => "arrowright".into(),
            Named::F1 => "f1".into(),
            Named::F2 => "f2".into(),
            Named::F3 => "f3".into(),
            Named::F4 => "f4".into(),
            Named::F5 => "f5".into(),
            Named::F6 => "f6".into(),
            Named::F7 => "f7".into(),
            Named::F8 => "f8".into(),
            Named::F9 => "f9".into(),
            Named::F10 => "f10".into(),
            Named::F11 => "f11".into(),
            Named::F12 => "f12".into(),
            Named::Control => "control".into(),
            Named::Shift => "shift".into(),
            Named::Alt => "alt".into(),
            Named::Super => "super".into(),
            other => format!("{other:?}").to_lowercase(),
        },
        Key::Unidentified => "unidentified".into(),
    }
}

pub(crate) fn format_binding(ctrl: bool, shift: bool, alt: bool, key: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    let display_key = match key {
        "space" => "Space".to_string(),
        "enter" => "Enter".to_string(),
        "tab" => "Tab".to_string(),
        "escape" => "Escape".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" => "Delete".to_string(),
        "insert" => "Insert".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "arrowup" => "Up".to_string(),
        "arrowdown" => "Down".to_string(),
        "arrowleft" => "Left".to_string(),
        "arrowright" => "Right".to_string(),
        other if other.len() == 1 => other.to_uppercase(),
        other => {
            // F1..F12 keep their name.
            let mut chars = other.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    };
    parts.push(&display_key);
    parts.join("+")
}

pub(crate) fn binding_hit(settings: &crate::config::Settings, action: &str, key: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
    settings.binding(action).map(|b| b.matches(key, ctrl, shift, alt)).unwrap_or(false)
}

/// Maps a shortcut action id to the command it runs. Returns `None` for actions handled elsewhere
/// (editor-local bindings) or unknown custom action ids.
pub(crate) fn shortcut_command(action: &str) -> Option<CommandId> {
    Some(match action {
        "open_palette" => CommandId::OpenPalette,
        "quick_open" => CommandId::QuickOpen,
        "show_shortcuts" => CommandId::OpenSettingsSection(SettingsSection::Shortcuts),
        "toggle_sidebar" => CommandId::ToggleSidebar,
        "open_settings" => CommandId::Navigate(Route::Settings),
        "refresh" => CommandId::Refresh,
        "refresh_repo" => CommandId::LocalRefresh,
        "open_repository" => CommandId::OpenRepository,
        "new_terminal" => CommandId::NewTerminal,
        "go_dashboard" => CommandId::Navigate(Route::Dashboard),
        "go_local" => CommandId::Navigate(Route::Local),
        "go_branches" => CommandId::Navigate(Route::Branches),
        "go_stashes" => CommandId::Navigate(Route::Stashes),
        "go_history" => CommandId::Navigate(Route::History),
        "go_repositories" => CommandId::Navigate(Route::Repositories),
        "go_templates" => CommandId::Navigate(Route::Templates),
        "go_issues" => CommandId::Navigate(Route::Issues),
        "go_pulls" => CommandId::Navigate(Route::Pulls),
        "go_notifications" => CommandId::Navigate(Route::Notifications),
        "go_cloudflare" => CommandId::Navigate(Route::Cloudflare),
        "local_commit" => CommandId::LocalCommit,
        "local_fetch" => CommandId::LocalFetch,
        "local_pull" => CommandId::LocalPull,
        "local_push" => CommandId::LocalPush,
        "new_branch" => CommandId::NewBranchDialog,
        "save_all_files" => CommandId::SaveAllEditorFiles,
        "goto_line" => CommandId::EditorGoToLine,
        "command_line" => CommandId::TerminalInRepo,
        _ => return None,
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_update_check_runs_once_then_every_24_hours() {
        let start = Instant::now();
        assert!(background_update_due(None, start));
        assert!(!background_update_due(Some(start), start + Duration::from_secs(60)));
        assert!(!background_update_due(Some(start), start + Duration::from_secs(23 * 60 * 60)));
        assert!(background_update_due(Some(start), start + Duration::from_secs(24 * 60 * 60)));
    }

    #[test]
    fn quick_open_groups_keep_repos_branches_and_settings() {
        assert!(palette_group_in_quick_open("Repositories"));
        assert!(palette_group_in_quick_open("Local repositories"));
        assert!(palette_group_in_quick_open("Branches"));
        assert!(palette_group_in_quick_open("Settings"));
        assert!(!palette_group_in_quick_open("Actions"));
        assert!(!palette_group_in_quick_open("Appearance"));
    }
}

//! Root application state, construction, subscriptions and shared helpers.
//! Update logic lives in `crate::update::*`; rendering lives in `crate::ui::*`.

use crate::auth::{self, Secret};
use crate::config::Settings;
use crate::db::{pick_resume_repo, AccountRow, Db, LocalRepoRow, RecentRepo};
use crate::git::Git;
use crate::github::GitHub;
use crate::message::Message;
use crate::state::*;
use crate::terminal::TerminalManager;
use crate::theme::{iced_theme, Colors};
use crate::windows::{self, DeepLink};
use iced::keyboard;
use iced::window;
use iced::{Element, Subscription, Task, Theme};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

pub struct App {
    pub window_id: Option<window::Id>,
    pub maximized: bool,
    pub colors: Colors,
    pub theme: Theme,
    pub system_dark: bool,
    pub settings: Settings,
    pub db: Arc<Db>,
    // Accounts
    pub accounts: Vec<AccountRow>,
    pub active_account: Option<AccountRow>,
    pub token: Option<Secret>,
    pub github: GitHub,
    pub login: LoginUi,
    pub auth_banner: Option<String>,
    // Shell
    pub route: Route,
    pub route_history: Vec<Route>,
    pub sidebar_visible: bool,
    pub palette: PaletteState,
    pub tutorial: TutorialState,
    pub global_search: String,
    pub toasts: Vec<Toast>,
    pub next_toast_id: u64,
    pub modal: Option<Modal>,
    pub tick_count: u64,
    /// Short eased transitions for overlays, toasts and screen changes.
    pub anim: crate::anim::AnimState,
    pub titlebar_last_press: Option<Instant>,
    pub unread_notifications: usize,
    pub login_required: bool,
    pub update: UpdateState,
    // Overlays
    pub issue_view: Option<IssueViewState>,
    pub pull_view: Option<PullViewState>,
    // Feature state
    pub recent_repos: Vec<RecentRepo>,
    /// Live chain push progress shown as a bar under the header; None when no chain push is active.
    pub chain_push: Option<crate::git::ChainPushProgress>,
    /// Id of the active push task; progress from any other push is ignored.
    pub chain_push_id: Option<u64>,
    pub chain_push_next_id: u64,
    /// Cached Home "Where you left off" repository; recomputed when the open repository or list changes.
    pub resume_repo: Option<LocalRepoRow>,
    /// VS Code executable detected for the Home screen "Open in VS Code" offer.
    pub vscode: Option<PathBuf>,
    pub repos: ReposState,
    pub remote: RemoteRepoState,
    pub issues: IssuesState,
    pub pulls: PullsState,
    pub actions: ActionsState,
    pub notifications: NotificationsState,
    pub search: SearchState,
    pub social: SocialState,
    pub activity: ActivityState,
    pub local: LocalState,
    pub history: HistoryState,
    pub compare: CompareState,
    pub workspace: WorkspaceState,
    pub terminal_ui: TerminalUiState,
    pub terminals: TerminalManager,
    pub editor: EditorState,
    pub settings_ui: SettingsUiState,
    pub ports: crate::ports::PortManager,
    pub ports_ui: PortsUiState,
    pub clone_ui: CloneUiState,
    /// Live Markdown composer content for the New issue / New pull request modals.
    pub composer: crate::composer::ComposerState,
    pub git_history: GitHistoryState,
    pub templates: TemplatesState,
    pub cloudflare: CloudflareState,
    /// GitHub avatar images keyed by URL (public image downloads, never sent a token).
    /// Decoded avatar image handles, created once per URL (handles keep a stable image id, so
    /// the GPU texture cache is reused across renders instead of decoding every tick).
    pub avatars: std::collections::HashMap<String, Load<iced::widget::image::Handle>>,
    // Internal timers
    pub last_notification_poll: Instant,
    pub last_auto_fetch: Instant,
    pub last_alert_poll: Instant,
    pub last_inbox_poll: Instant,
    pub last_system_theme_check: Instant,
    pub last_update_check: Option<Instant>,
    pub pending_terminal_notice: bool,
}

impl App {
    pub fn new() -> (App, Task<Message>) {
        // Remove installers and helper scripts left behind by earlier in-place updates.
        crate::update::self_update::cleanup_stale_files(&crate::update::self_update::updates_dir());
        let (db, db_error) = match Db::open(&crate::util::db_path()) {
            Ok(db) => (db, None),
            Err(e) => {
                let fallback = Db::open_in_memory().expect("in-memory SQLite must open");
                (fallback, Some(format!("Local database could not be opened ({e}). Changes will not persist this session.")))
            }
        };
        let db = Arc::new(db);

        let mut settings: Settings = db
            .get_setting("settings")
            .and_then(|raw| serde_json::from_str::<Settings>(&raw).ok())
            .unwrap_or_default();
        settings.validate_and_clamp();

        let accounts = db.accounts();
        let active_account = settings
            .active_account
            .and_then(|id| accounts.iter().find(|a| a.id == id).cloned())
            .or_else(|| accounts.first().cloned());

        let mut auth_banner: Option<String> = db_error.clone();
        let token = match &active_account {
            Some(acc) => match auth::load_token(&acc.token_ref) {
                Ok(t) if !t.is_empty() => Some(t),
                Ok(_) => {
                    auth_banner = Some("No saved credential was found for this account. Sign in again.".into());
                    None
                }
                Err(e) => {
                    auth_banner = Some(format!("{e} Sign in again to continue."));
                    None
                }
            },
            None => None,
        };
        crate::github::clear_auth_expired();

        let github = GitHub::new(token.as_ref().map(|t| t.expose().to_string()), Some(db.clone()));
        let system_dark = windows::system_prefers_dark();
        let colors = Colors::build(&settings, system_dark);
        let theme = iced_theme(&colors);

        let route = if settings.restore_route {
            Route::from_key(&settings.last_route).unwrap_or(Route::Dashboard)
        } else {
            Route::Dashboard
        };

        // Local repositories: detect Git repositories in the clone folder and restore the last
        // opened repository. An empty or missing saved path opens the Local list page.
        crate::update::local::register_clone_folder(&db, &settings.clone_dir);
        let repo_list = db.local_list();
        let last_local = match db.get_setting("last_local_repo") {
            Some(saved) if !saved.trim().is_empty() => {
                let path = PathBuf::from(&saved);
                if path.is_dir() {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "repository".to_string());
                    Some(LocalRepo { path, name })
                } else {
                    None
                }
            }
            _ => None,
        };

        // Workspaces
        let workspaces = db.workspaces();
        let active_ws = settings.active_workspace.and_then(|id| workspaces.iter().find(|w| w.id == id).map(|w| w.id));
        let (ws_repos, ws_shell, ws_editor, ws_command) = match active_ws {
            Some(id) => (
                db.workspace_repos(id),
                db.workspace_setting_get(id, "shell").unwrap_or_default(),
                db.workspace_setting_get(id, "editor").unwrap_or_default(),
                db.workspace_setting_get(id, "command").unwrap_or_default(),
            ),
            None => (Vec::new(), String::new(), String::new(), String::new()),
        };

        let login = LoginUi { client_id_input: settings.oauth_client_id.clone(), ..Default::default() };
        let settings_ui = SettingsUiState { clone_dir_input: settings.clone_dir.clone(), ..Default::default() };
        let recent = db.recent_list(12);
        let vscode = windows::detect_vscode();
        let mut terminal_ui = TerminalUiState::default();
        if let Some(local) = &last_local {
            terminal_ui.cwd = local.path.clone();
        }

        let mut ports = crate::ports::PortManager::new();
        ports.detect_cloudflared(&settings.cloudflared_path);
        let ports_ui = PortsUiState { cloudflared_input: settings.cloudflared_path.clone(), ..PortsUiState::default() };

        let mut app = App {
            window_id: None,
            maximized: false,
            colors,
            theme,
            system_dark,
            settings,
            db,
            accounts,
            active_account,
            token,
            github,
            login,
            auth_banner,
            route: Route::Dashboard,
            route_history: Vec::new(),
            sidebar_visible: true,
            palette: PaletteState::default(),
            tutorial: TutorialState::default(),
            global_search: String::new(),
            toasts: Vec::new(),
            next_toast_id: 1,
            modal: None,
            tick_count: 0,
            anim: crate::anim::AnimState::new(),
            titlebar_last_press: None,
            unread_notifications: 0,
            login_required: false,
            update: UpdateState::default(),
            issue_view: None,
            pull_view: None,
            recent_repos: recent,
            chain_push: None,
            chain_push_id: None,
            chain_push_next_id: 0,
            resume_repo: None,
            vscode,
            repos: ReposState::default(),
            remote: RemoteRepoState::default(),
            issues: IssuesState::default(),
            pulls: PullsState::default(),
            actions: ActionsState::default(),
            notifications: NotificationsState::default(),
            search: SearchState::default(),
            social: SocialState::default(),
            activity: ActivityState::default(),
            local: LocalState { current: last_local, repo_list, ..Default::default() },
            history: HistoryState::default(),
            compare: CompareState::default(),
            workspace: WorkspaceState {
                active: active_ws,
                repos: ws_repos,
                shell_override: ws_shell,
                editor_override: ws_editor,
                command: ws_command,
                settings_loaded_for: active_ws,
                list: workspaces,
                ..Default::default()
            },
            terminal_ui,
            terminals: TerminalManager::default(),
            editor: EditorState::default(),
            settings_ui,
            ports,
            ports_ui,
            clone_ui: CloneUiState::default(),
            composer: crate::composer::ComposerState::default(),
            git_history: GitHistoryState::default(),
            templates: TemplatesState::default(),
            cloudflare: CloudflareState::default(),
            avatars: std::collections::HashMap::new(),
            last_notification_poll: Instant::now(),
            last_auto_fetch: Instant::now(),
            last_alert_poll: Instant::now(),
            last_inbox_poll: Instant::now(),
            last_system_theme_check: Instant::now(),
            last_update_check: None,
            pending_terminal_notice: false,
        };
        app.sidebar_visible = app.settings.sidebar_visible;
        app.recompute_resume_repo();
        app.maybe_open_tutorial_after_sign_in();
        app.templates.local_dest = app.settings.clone_dir.clone();
        app.terminals.preferred_shell = app.settings.terminal_shell.clone();
        app.terminals.workspace_shell = if app.workspace.shell_override.trim().is_empty() { None } else { Some(app.workspace.shell_override.clone()) };

        let mut tasks: Vec<Task<Message>> = Vec::new();
        if let Some(acc) = app.active_account.clone() {
            tasks.push(app.ensure_avatar(&acc.avatar_url));
        }
        tasks.push(Task::done(Message::WindowId(None))); // replaced below by get_latest
        tasks.pop();
        tasks.push(window::get_latest().map(|id| Message::WindowId(id)));

        // Restore the saved route (without pushing history).
        let restored = app.route.clone();
        app.route = route.clone();
        tasks.push(app.apply_route_load(&route));
        let _ = restored;

        // Startup deep link (patchwork://...).
        if let Some(arg) = windows::deep_link_from_args(std::env::args()) {
            if let Some(link) = windows::parse_deep_link(&arg) {
                tasks.push(app.handle_deep_link(link));
            }
        }

        let task = Task::batch(tasks);
        (app, task)
    }

    // ---------- Avatars ----------

    /// Returns the decoded image handle for a cached avatar URL, if it has finished loading.
    pub fn avatar_handle(&self, url: &str) -> Option<iced::widget::image::Handle> {
        match self.avatars.get(url) {
            Some(Load::Ready(handle)) => Some(handle.clone()),
            _ => None,
        }
    }

    /// Starts avatar downloads for the owners of the given repositories (cached URLs are skipped).
    pub(crate) fn ensure_repo_avatars(&mut self, repos: &[crate::github::types::Repo]) -> Task<Message> {
        let urls: Vec<String> = repos
            .iter()
            .map(|r| r.owner.avatar_url.clone())
            .filter(|u| !u.trim().is_empty())
            .collect();
        let mut tasks: Vec<Task<Message>> = Vec::new();
        for url in urls {
            tasks.push(self.ensure_avatar(&url));
        }
        Task::batch(tasks)
    }

    /// Starts a public, unauthenticated download of an avatar image if it is not cached yet.
    pub fn ensure_avatar(&mut self, url: &str) -> Task<Message> {
        let url = url.trim();
        if url.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
            return Task::none();
        }
        if self.avatars.contains_key(url) {
            return Task::none();
        }
        self.avatars.insert(url.to_string(), Load::Loading);
        let u = url.to_string();
        let u_done = url.to_string();
        Task::perform(
            async move {
                let client = reqwest::Client::builder()
                    .user_agent(format!("Patchwork/{}", env!("CARGO_PKG_VERSION")))
                    .timeout(std::time::Duration::from_secs(15))
                    .build()
                    .map_err(|e| format!("HTTP client error: {e}"))?;
                let resp = client.get(&u).send().await.map_err(|e| format!("Avatar download failed: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!("Avatar download failed (HTTP {})", resp.status().as_u16()));
                }
                let bytes = resp.bytes().await.map_err(|e| format!("Avatar download failed: {e}"))?;
                if bytes.len() > 4 * 1024 * 1024 {
                    return Err("Avatar image is larger than 4 MB.".to_string());
                }
                Ok(bytes.to_vec())
            },
            move |result| Message::AvatarLoaded { url: u_done.clone(), result },
        )
    }

    // ---------- Account helpers ----------

    pub fn signed_in(&self) -> bool {
        self.active_account.is_some() && self.token.is_some()
    }

    pub fn login_name(&self) -> String {
        self.active_account.as_ref().map(|a| a.login.clone()).unwrap_or_else(|| "guest".into())
    }

    /// Rebuilds the GitHub client for the active account.
    pub fn reset_github(&mut self) {
        let token = self.token.as_ref().map(|t| t.expose().to_string());
        self.github = GitHub::new(token, Some(self.db.clone()));
    }

    pub fn save_settings(&self) {
        if let Ok(json) = serde_json::to_string(&self.settings) {
            let _ = self.db.set_setting("settings", &json);
        }
    }

    pub fn apply_theme(&mut self) {
        self.colors = Colors::build(&self.settings, self.system_dark);
        self.theme = iced_theme(&self.colors);
    }

    pub fn toast(&mut self, kind: BadgeKind, text: impl Into<String>) {
        let id = self.next_toast_id;
        self.next_toast_id += 1;
        self.toasts.push(Toast { id, kind, text: text.into(), created: Instant::now() });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    pub fn toast_error(&mut self, text: impl Into<String>) {
        self.toast(BadgeKind::Danger, text);
    }

    pub fn toast_success(&mut self, text: impl Into<String>) {
        self.toast(BadgeKind::Success, text);
    }

    pub fn open_modal(&mut self, modal: Modal) {
        match &modal {
            Modal::NewIssue(f) => self.composer.reset(&f.body),
            Modal::NewPull(f) => self.composer.reset(&f.body),
            _ => {}
        }
        self.modal = Some(modal);
        self.anim.begin_modal();
    }

    /// Opens the welcome tour at its first step. Guests get a small sign-in hint in the GitHub step.
    pub fn open_tutorial(&mut self, from_guest: bool) {
        self.tutorial.open = true;
        self.tutorial.step = 0;
        self.tutorial.is_guest = from_guest;
    }

    /// Auto-opens the tour once for a signed-in user who has not finished or skipped it yet.
    /// Called on startup, sign-in, account switch and automatic account fallback.
    pub fn maybe_open_tutorial_after_sign_in(&mut self) {
        if self.signed_in() && !self.settings.tutorial_done {
            self.open_tutorial(false);
        }
    }

    /// Resets the tour overlay without changing the saved completion flag.
    pub fn close_tutorial(&mut self) {
        self.tutorial.open = false;
        self.tutorial.step = 0;
        self.tutorial.is_guest = false;
    }

    /// Closes the open modal and keeps a short snapshot so it can fade out smoothly.
    pub fn close_modal_animated(&mut self) {
        if let Some(modal) = self.modal.take() {
            self.anim.stock_closing_modal(modal);
        }
    }

    /// Closes the command palette with a short fade-out. The query is kept so the
    /// closing frame looks like the open palette; `Open` clears it next time.
    pub fn close_palette_animated(&mut self) {
        let was_open = self.palette.open;
        self.palette.open = false;
        if was_open {
            self.anim.stock_closing_palette();
        }
    }

    pub fn confirm(&mut self, title: &str, body: &str, confirm_label: &str, danger: bool, action: PendingAction) {
        self.open_modal(Modal::Confirm(ConfirmDialog {
            title: title.to_string(),
            body: body.to_string(),
            confirm_label: confirm_label.to_string(),
            danger,
            action,
        }));
    }

    // ---------- Navigation ----------

    pub fn navigate(&mut self, route: Route) -> Task<Message> {
        if matches!(self.route, Route::Editor)
            && route != Route::Editor
            && !self.editor.bypass_leave_guard
            && self.editor.files.iter().any(|f| f.is_dirty())
        {
            self.confirm(
                "Leave editor with unsaved changes?",
                "One or more editor files have unsaved changes. Use Save all before leaving, or leave without saving.",
                "Leave without saving",
                true,
                PendingAction::LeaveEditor { route },
            );
            return Task::none();
        }
        if self.route != route {
            self.route_history.push(self.route.clone());
            if self.route_history.len() > 60 {
                self.route_history.remove(0);
            }
            self.anim.begin_route();
        }
        self.route = route.clone();
        self.issue_view = None;
        self.pull_view = None;
        self.actions.run_detail = None;
        self.terminal_ui.focused = false;
        self.settings.last_route = route.to_key();
        if route == Route::Settings {
            self.settings_ui.cache_size = self.db.cache_len();
        }
        let task = self.apply_route_load(&route);
        if matches!(
            route,
            Route::Local
                | Route::Branches
                | Route::Stashes
                | Route::GitHistory
                | Route::Terminal
                | Route::Editor
                | Route::Templates
                | Route::Cloudflare
                | Route::Settings
        ) {
            self.save_settings();
        }
        task
    }

    pub fn go_back(&mut self) -> Task<Message> {
        if self.issue_view.is_some() {
            self.issue_view = None;
            self.anim.begin_route();
            return Task::none();
        }
        if self.pull_view.is_some() {
            self.pull_view = None;
            self.anim.begin_route();
            return Task::none();
        }
        if matches!(self.route, Route::Editor)
            && !self.editor.bypass_leave_guard
            && self.editor.files.iter().any(|f| f.is_dirty())
        {
            if let Some(prev) = self.route_history.last().cloned() {
                self.confirm(
                    "Leave editor with unsaved changes?",
                    "One or more editor files have unsaved changes. Use Save all before leaving, or leave without saving.",
                    "Leave without saving",
                    true,
                    PendingAction::LeaveEditor { route: prev },
                );
            }
            return Task::none();
        }
        if let Some(prev) = self.route_history.pop() {
            if self.route == prev {
                return Task::none();
            }
            self.route = prev.clone();
            self.settings.last_route = prev.to_key();
            self.terminal_ui.focused = false;
            self.anim.begin_route();
            return self.apply_route_load(&prev);
        }
        Task::none()
    }

    /// Triggers the data loads needed when a route becomes visible.
    pub fn apply_route_load(&mut self, route: &Route) -> Task<Message> {
        match route {
            // The dashboard is the minimal landing page; it needs no GitHub data, but it
            // refreshes the saved repositories and VS Code detection for the resume card.
            Route::Dashboard => {
                self.sync_detected_repos();
                self.recompute_resume_repo();
                self.vscode = windows::detect_vscode();
                Task::none()
            }
            Route::Repositories => {
                if self.signed_in() {
                    self.update_repos(ReposMsg::Refresh)
                } else {
                    Task::none()
                }
            }
            Route::RemoteRepo { owner, name } => {
                let (o, n) = (owner.clone(), name.clone());
                self.update_remote(RemoteMsg::Open { owner: o, name: n })
            }
            Route::Issues => self.update_issues(IssuesMsg::Refresh),
            Route::Pulls => self.update_pulls(PullsMsg::Refresh),
            Route::Actions => self.update_actions(ActionsMsg::Refresh),
            Route::Notifications => self.update_notifications(NotificationsMsg::Refresh),
            Route::Gists => self.update_social(SocialMsg::LoadGists),
            Route::Organizations => self.update_social(SocialMsg::LoadOrgs),
            Route::Profile { login } => {
                let l = login.clone();
                self.update_social(SocialMsg::LoadProfile(l))
            }
            Route::Activity => self.update_activity(ActivityMsg::Refresh),
            Route::Local => {
                self.local.tab = LocalTab::Changes;
                self.sync_detected_repos();
                self.update_local(LocalMsg::Refresh)
            }
            Route::Branches => {
                self.local.tab = LocalTab::Branches;
                self.sync_detected_repos();
                self.update_local(LocalMsg::Refresh)
            }
            Route::Stashes => {
                self.local.tab = LocalTab::Stashes;
                self.sync_detected_repos();
                self.update_local(LocalMsg::Refresh)
            }
            Route::GitHistory => self.update_git_history(GitHistoryMsg::Refresh),
            Route::Templates => self.update_templates(TemplatesMsg::Refresh),
            Route::Cloudflare => self.update_cloudflare(CloudflareMsg::Refresh),
            Route::History => self.update_history(HistoryMsg::Load),
            Route::Compare => self.update_compare(CompareMsg::Load),
            Route::Workspace => self.update_workspace(WorkspaceMsg::RefreshStatuses),
            Route::Terminal => self.update_terminal_ui(TerminalMsg::New),
            Route::Ports => self.ports_scan_task(),
            _ => Task::none(),
        }
    }

    pub fn refresh_current(&mut self) -> Task<Message> {
        if self.issue_view.is_some() {
            return self.update_issue(IssueMsg::Refresh);
        }
        if self.pull_view.is_some() {
            return self.update_pull(PullMsg::Refresh);
        }
        match self.route.clone() {
            Route::Dashboard => Task::none(),
            Route::Repositories => self.update_repos(ReposMsg::Refresh),
            Route::RemoteRepo { owner, name } => self.update_remote(RemoteMsg::Open { owner, name }),
            Route::Issues => self.update_issues(IssuesMsg::Refresh),
            Route::Pulls => self.update_pulls(PullsMsg::Refresh),
            Route::Actions => self.update_actions(ActionsMsg::Refresh),
            Route::Notifications => self.update_notifications(NotificationsMsg::Refresh),
            Route::Search => self.update_search(SearchMsg::Submit),
            Route::Gists => self.update_social(SocialMsg::LoadGists),
            Route::Organizations => self.update_social(SocialMsg::LoadOrgs),
            Route::Profile { login } => self.update_social(SocialMsg::LoadProfile(login)),
            Route::Activity => self.update_activity(ActivityMsg::Refresh),
            Route::Local => self.update_local(LocalMsg::Refresh),
            Route::Branches => self.update_local(LocalMsg::Refresh),
            Route::Stashes => self.update_local(LocalMsg::Refresh),
            Route::GitHistory => self.update_git_history(GitHistoryMsg::Refresh),
            Route::Templates => self.update_templates(TemplatesMsg::Refresh),
            Route::Cloudflare => self.update_cloudflare(CloudflareMsg::Refresh),
            Route::History => self.update_history(HistoryMsg::Load),
            Route::Compare => self.update_compare(CompareMsg::Load),
            Route::Workspace => self.update_workspace(WorkspaceMsg::RefreshStatuses),
            Route::Ports => self.ports_scan_task(),
            _ => Task::none(),
        }
    }

    pub fn open_remote_repo(&mut self, owner: &str, name: &str) -> Task<Message> {
        if matches!(self.route, Route::Editor)
            && !self.editor.bypass_leave_guard
            && self.editor.files.iter().any(|f| f.is_dirty())
        {
            self.confirm(
                "Leave editor with unsaved changes?",
                "One or more editor files have unsaved changes. Use Save all before leaving, or leave without saving.",
                "Leave without saving",
                true,
                PendingAction::LeaveEditor { route: Route::RemoteRepo { owner: owner.to_string(), name: name.to_string() } },
            );
            return Task::none();
        }
        self.issue_view = None;
        self.pull_view = None;
        self.actions.run_detail = None;
        self.terminal_ui.focused = false;
        let route = Route::RemoteRepo { owner: owner.to_string(), name: name.to_string() };
        if self.route != route {
            self.route_history.push(self.route.clone());
        }
        self.route = route.clone();
        self.settings.last_route = route.to_key();
        self.update_remote(RemoteMsg::Open { owner: owner.to_string(), name: name.to_string() })
    }

    pub fn open_issue(&mut self, owner: &str, repo: &str, number: u64) -> Task<Message> {
        self.pull_view = None;
        self.terminal_ui.focused = false;
        self.update_issue(IssueMsg::Open { owner: owner.to_string(), repo: repo.to_string(), number })
    }

    pub fn open_pull(&mut self, owner: &str, repo: &str, number: u64) -> Task<Message> {
        self.issue_view = None;
        self.terminal_ui.focused = false;
        self.update_pull(PullMsg::Open { owner: owner.to_string(), repo: repo.to_string(), number })
    }

    /// Makes `path` the active local repository and refreshes its state.
    pub fn open_local_repo(&mut self, path: PathBuf, navigate: bool) -> Task<Message> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "repository".into());
        self.local.current = Some(LocalRepo { path: path.clone(), name: name.clone() });
        self.local.staged_limit = CHANGES_PAGE_SIZE;
        self.local.unstaged_limit = CHANGES_PAGE_SIZE;
        self.local.conflict_limit = CHANGES_PAGE_SIZE;
        self.terminal_ui.cwd = path.clone();
        self.history.loaded_for = None;
        self.compare.repo_path = None;
        let _ = self.db.local_touch(&path.to_string_lossy(), &name);
        self.local.repo_list = self.db.local_list();
        self.recompute_resume_repo();
        let _ = self.db.set_setting("last_local_repo", &path.to_string_lossy());
        let refresh = self.update_local(LocalMsg::Refresh);
        if navigate {
            Task::batch(vec![self.navigate(Route::Local), refresh])
        } else {
            refresh
        }
    }

    pub fn local_git(&self) -> Option<Git> {
        self.local.current.as_ref().map(|r| Git::new(r.path.clone()))
    }

    /// Recomputes the cached repository shown on the Home resume card. Call this when the
    /// open repository or saved repository list changes instead of checking folders while drawing.
    pub fn recompute_resume_repo(&mut self) {
        let current = self.local.current.as_ref().map(|r| r.path.to_string_lossy().into_owned());
        self.resume_repo = pick_resume_repo(current.as_deref(), &self.local.repo_list, |p| std::path::Path::new(p).is_dir());
    }

    /// Starts a new chain push progress scope. Events from older pushes are ignored.
    pub fn begin_chain_push(&mut self) -> u64 {
        self.chain_push_next_id = self.chain_push_next_id.wrapping_add(1).max(1);
        let id = self.chain_push_next_id;
        self.chain_push_id = Some(id);
        self.chain_push = None;
        id
    }

    /// Clears the progress bar and rejects late progress events from the finished push.
    pub fn end_chain_push(&mut self) {
        self.chain_push = None;
        self.chain_push_id = None;
    }

    pub fn workspace_paths(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self.workspace.repos.iter().map(|r| PathBuf::from(&r.path)).collect();
        if out.is_empty() {
            if let Some(r) = &self.local.current {
                out.push(r.path.clone());
            }
        }
        out
    }

    pub fn history_repo(&self) -> Option<PathBuf> {
        self.history.repo_path.clone().or_else(|| self.local.current.as_ref().map(|r| r.path.clone()))
    }

    pub fn compare_repo(&self) -> Option<PathBuf> {
        self.compare.repo_path.clone().or_else(|| self.local.current.as_ref().map(|r| r.path.clone()))
    }

    // ---------- Deep links & inbox ----------

    pub fn handle_deep_link(&mut self, link: DeepLink) -> Task<Message> {
        match link {
            DeepLink::Repo { owner, repo } => self.open_remote_repo(&owner, &repo),
            DeepLink::Issue { owner, repo, number } => {
                let nav = self.navigate(Route::Issues);
                let open = self.open_issue(&owner, &repo, number);
                Task::batch(vec![nav, open])
            }
            DeepLink::PullRequest { owner, repo, number } => {
                let nav = self.navigate(Route::Pulls);
                let open = self.open_pull(&owner, &repo, number);
                Task::batch(vec![nav, open])
            }
            DeepLink::Clone { url } => {
                self.open_modal(Modal::Clone(CloneForm { url, dest_dir: self.settings.clone_dir.clone(), ..Default::default() }));
                Task::none()
            }
            DeepLink::Settings => self.navigate(Route::Settings),
            DeepLink::Focus => self.focus_window(),
        }
    }

    pub fn focus_window(&self) -> Task<Message> {
        match self.window_id {
            Some(id) => window::gain_focus(id),
            None => Task::none(),
        }
    }

    pub fn check_inbox(&mut self) -> Task<Message> {
        let messages = windows::take_inbox_messages();
        let mut tasks = Vec::new();
        for m in messages {
            match windows::parse_deep_link(&m) {
                Some(DeepLink::Focus) | None => tasks.push(self.focus_window()),
                Some(link) => {
                    tasks.push(self.focus_window());
                    tasks.push(self.handle_deep_link(link));
                }
            }
        }
        Task::batch(tasks)
    }

    // ---------- Command palette ----------

    pub fn palette_entries(&self) -> Vec<PaletteEntry> {
        let mut entries: Vec<PaletteEntry> = Vec::new();
        let mut add = |label: &str, hint: &str, icon: &'static str, group: &'static str, command: CommandId| {
            entries.push(PaletteEntry { label: label.to_string(), hint: hint.to_string(), icon, group, command });
        };
        // Navigation
        for route in [
            Route::Dashboard,
            Route::Activity,
            Route::Notifications,
            Route::Search,
            Route::Repositories,
            Route::Templates,
            Route::Issues,
            Route::Pulls,
            Route::Actions,
            Route::Gists,
            Route::Organizations,
            Route::Local,
            Route::Branches,
            Route::Stashes,
            Route::History,
            Route::GitHistory,
            Route::Compare,
            Route::Workspace,
            Route::Terminal,
            Route::Ports,
            Route::Cloudflare,
            Route::Editor,
            Route::Settings,
        ] {
            let icon = match &route {
                Route::Dashboard => "home",
                Route::Activity => "activity",
                Route::Notifications => "bell",
                Route::Search => "search",
                Route::Repositories => "repo",
                Route::Templates => "archive",
                Route::Issues => "issue",
                Route::Pulls => "pr",
                Route::Actions => "actions",
                Route::Gists => "file",
                Route::Organizations => "building",
                Route::Local => "edit",
                Route::Branches => "branch",
                Route::Stashes => "layers",
                Route::History => "commit",
                Route::GitHistory => "clock",
                Route::Compare => "merge",
                Route::Workspace => "layers",
                Route::Terminal => "terminal",
                Route::Ports => "globe",
                Route::Cloudflare => "cloud",
                Route::Editor => "code",
                Route::Settings => "settings",
                _ => "dot",
            };
            let label = format!("Go to {}", route.title());
            let key = self.settings_binding_label_for_route(&route);
            add(&label, &key, icon, "Navigation", CommandId::Navigate(route));
        }
        if let Some(acc) = &self.active_account {
            add(&format!("View profile @{}", acc.login), "", "user", "Navigation", CommandId::Navigate(Route::Profile { login: acc.login.clone() }));
        }
        // App actions
        add("Refresh current view", "F5", "refresh", "Actions", CommandId::Refresh);
        add("Keyboard shortcuts", "Ctrl+/", "help", "Actions", CommandId::OpenSettingsSection(SettingsSection::Shortcuts));
        add("Show welcome tour", "", "fa-graduation-cap", "Help", CommandId::OpenTutorial);
        add("Toggle sidebar", "Ctrl+B", "panels", "Actions", CommandId::ToggleSidebar);
        add("Open local repository…", "Ctrl+O", "folder-open", "Actions", CommandId::OpenRepository);
        add("New terminal session", "Ctrl+Shift+T", "terminal", "Actions", CommandId::NewTerminal);
        add("Go back", "Alt+Left", "chevron-left", "Actions", CommandId::GoBack);
        add("Check for updates", "", "download", "Actions", CommandId::CheckUpdates);
        // Themes
        for theme in crate::config::ThemeChoice::ALL {
            add(&format!("Theme: {}", theme.label()), "", "sun", "Appearance", CommandId::Theme(theme));
        }
        for accent in crate::config::AccentChoice::ALL {
            add(&format!("Accent: {}", accent.label()), "", "dot", "Appearance", CommandId::Accent(accent));
        }
        // Repositories (remote)
        let mut seen: HashSet<String> = HashSet::new();
        let mut remote_repos: Vec<(String, String)> = Vec::new();
        for r in self.db.recent_list(20) {
            remote_repos.push((r.owner, r.name));
        }
        for list in [self.repos.mine.ready(), self.repos.starred.ready(), self.repos.explore.ready()] {
            if let Some(list) = list {
                for r in list.iter().take(30) {
                    remote_repos.push((r.owner_login().to_string(), r.repo_name().to_string()));
                }
            }
        }
        if let Route::RemoteRepo { owner, name } = &self.route {
            remote_repos.push((owner.clone(), name.clone()));
        }
        for (owner, name) in remote_repos {
            if seen.insert(format!("{owner}/{name}")) {
                add(&format!("Open repository {owner}/{name}"), "GitHub", "repo", "Repositories", CommandId::Navigate(Route::RemoteRepo { owner, name }));
            }
        }
        // Local repositories
        for row in &self.local.repo_list {
            add(&format!("Open local repository {}", row.name), &row.path, "folder", "Local repositories", CommandId::OpenLocalRepo(row.path.clone()));
        }
        // Current repository branches (populated when the palette opens / Local loads).
        if let Some(branches) = self.local.branches.ready() {
            let repo = self.local.current.as_ref().map(|r| r.name.clone()).unwrap_or_default();
            for b in branches.iter().take(40) {
                add(
                    &format!("Switch to branch {}", b.name),
                    &repo,
                    "branch",
                    "Branches",
                    CommandId::SwitchBranch(b.name.clone()),
                );
            }
        }
        // Workspaces
        for ws in &self.workspace.list {
            add(&format!("Switch to workspace {}", ws.name), "", "layers", "Workspaces", CommandId::SwitchWorkspace(ws.id));
        }
        add("New workspace", "", "plus", "Workspaces", CommandId::NewWorkspaceDialog);
        // Local git actions
        if self.local.current.is_some() {
            add("Create commit", "Ctrl+Shift+M", "commit", "Local Git", CommandId::LocalCommit);
            add("Fetch origin", "Ctrl+Shift+F", "download", "Local Git", CommandId::LocalFetch);
            add("Pull", "Ctrl+Shift+L", "download", "Local Git", CommandId::LocalPull);
            add("Push", "Ctrl+Shift+U", "upload", "Local Git", CommandId::LocalPush);
            add("Publish branch", "", "upload", "Local Git", CommandId::LocalPublish);
            add("New branch", "Ctrl+Shift+B", "branch", "Local Git", CommandId::NewBranchDialog);
            add("Refresh repository status", "", "refresh", "Local Git", CommandId::LocalRefresh);
            add("Open repository in Explorer", "", "folder-open", "Local Git", CommandId::OpenCurrentInExplorer);
            add("Open repository in editor", "", "code", "Local Git", CommandId::OpenCurrentInEditor);
            add("Open repository in terminal", "", "terminal", "Local Git", CommandId::OpenCurrentInTerminal);
            add("Add repository to active workspace", "", "layers", "Local Git", CommandId::AddCurrentRepoToWorkspace);
        }
        // Accounts
        for acc in &self.accounts {
            if Some(acc.id) != self.active_account.as_ref().map(|a| a.id) {
                add(&format!("Switch to account @{}", acc.login), "", "user", "Accounts", CommandId::SwitchAccount(acc.id));
            }
        }
        // Editor
        add("Open file in editor", "", "file", "Editor", CommandId::OpenFileDialog);
        add("Save current file", "Ctrl+S", "save", "Editor", CommandId::SaveEditorFile);
        add("Save all files", "Ctrl+Shift+S", "save", "Editor", CommandId::SaveAllEditorFiles);
        add("Go to line", "Ctrl+G", "search", "Editor", CommandId::EditorGoToLine);
        add("Toggle editor preview", "", "eye", "Editor", CommandId::ToggleEditorPreview);
        // Settings sections
        for section in SettingsSection::ALL {
            add(
                &format!("Settings: {}", section.label()),
                section.label(),
                section.icon(),
                "Settings",
                CommandId::OpenSettingsSection(section),
            );
        }
        // Settings helpers
        add("Clear HTTP cache", "", "trash", "Settings", CommandId::ClearHttpCache);
        if let Route::RemoteRepo { .. } = &self.route {
            add("Go to Remote repository settings", "", "settings", "Actions", CommandId::Navigate(self.route.clone()));
        }
        entries
    }

    fn settings_binding_label_for_route(&self, route: &Route) -> String {
        let action = match route {
            Route::Dashboard => "go_dashboard",
            Route::Local => "go_local",
            Route::Branches => "go_branches",
            Route::Stashes => "go_stashes",
            Route::History => "go_history",
            Route::Repositories => "go_repositories",
            Route::Templates => "go_templates",
            Route::Issues => "go_issues",
            Route::Pulls => "go_pulls",
            Route::Notifications => "go_notifications",
            Route::Cloudflare => "go_cloudflare",
            _ => return String::new(),
        };
        self.settings.shortcuts.get(action).cloned().unwrap_or_default()
    }

    // ---------- Events ----------

    pub fn title(&self) -> String {
        if let Some(iv) = &self.issue_view {
            return format!("Patchwork — Issue #{} · {}/{}", iv.number, iv.owner, iv.repo);
        }
        if let Some(pv) = &self.pull_view {
            return format!("Patchwork — PR #{} · {}/{}", pv.number, pv.owner, pv.repo);
        }
        format!("Patchwork — {}", self.route.title())
    }

    pub fn app_theme(&self) -> Theme {
        self.theme.clone()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            iced::time::every(Duration::from_millis(200)).map(Message::Tick),
            Subscription::run(terminal_stream),
            Subscription::run(clone_event_stream),
            Subscription::run(chain_push_stream),
            Subscription::run(markdown_image_stream),
            iced::event::listen_with(|event, _status, _window| match event {
                iced::Event::Keyboard(k) => Some(Message::Keyboard(k)),
                _ => None,
            }),
            window::events().map(|(id, event)| Message::WindowEvent(id, event)),
        ];
        // 30 fps frames only while something is moving, so the app stays idle otherwise.
        let toast_moving = self.toasts.iter().any(|t| {
            t.created.elapsed() < crate::anim::DUR_TOAST_IN
                || crate::state::TOAST_LIFETIME.saturating_sub(t.created.elapsed()) < crate::anim::DUR_TOAST_OUT
        });
        if self.anim.active() || toast_moving || self.ports_ui.expanded_at.elapsed() < crate::anim::DUR_EXPAND {
            subscriptions.push(iced::time::every(Duration::from_millis(16)).map(Message::AnimTick));
        }
        Subscription::batch(subscriptions)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick(now) => self.handle_tick(now),
            Message::AnimTick(_now) => {
                self.anim.prune();
                Task::none()
            }
            Message::TermEvent(ev) => self.handle_term_event(ev),
            Message::Keyboard(event) => self.handle_keyboard(event),
            Message::WindowEvent(id, event) => self.handle_window_event(id, event),
            Message::WindowId(id) => {
                self.window_id = id;
                let _ = windows::apply_window_icon();
                Task::none()
            }
            Message::WindowDrag => match self.window_id {
                Some(id) => window::drag(id),
                None => Task::none(),
            },
            Message::WindowMinimize => match self.window_id {
                Some(id) => window::minimize(id, true),
                None => Task::none(),
            },
            Message::WindowToggleMaximize => match self.window_id {
                Some(id) => window::toggle_maximize(id),
                None => Task::none(),
            },
            Message::WindowClose => {
                if !self.editor.bypass_leave_guard && self.editor.files.iter().any(|f| f.is_dirty()) {
                    self.confirm(
                        "Close Patchwork with unsaved changes?",
                        "One or more editor files have unsaved changes. Save them before closing, or close without saving.",
                        "Close without saving",
                        true,
                        PendingAction::CloseApp,
                    );
                    Task::none()
                } else {
                    match self.window_id {
                        Some(id) => window::close(id),
                        None => Task::none(),
                    }
                }
            }
            Message::Nav(route) => {
                if route == Route::Local && self.route == Route::Local && self.local.current.is_some() {
                    self.update_local(LocalMsg::ShowHome)
                } else {
                    self.navigate(route)
                }
            }
            Message::NavBack => self.go_back(),
            Message::OpenUrl(url) => {
                if let Err(e) = crate::util::open_url(&url) {
                    self.toast_error(format!("Could not open link: {e}"));
                }
                Task::none()
            }
            Message::SidebarToggle => {
                self.sidebar_visible = !self.sidebar_visible;
                self.settings.sidebar_visible = self.sidebar_visible;
                self.save_settings();
                Task::none()
            }
            Message::Palette(msg) => self.update_palette(msg),
            Message::Tutorial(msg) => self.update_tutorial(msg),
            Message::GlobalSearchChanged(q) => {
                self.global_search = q;
                Task::none()
            }
            Message::GlobalSearchSubmit => {
                let q = self.global_search.trim().to_string();
                self.search.query = q;
                self.search.search();
                let nav = self.navigate(Route::Search);
                let run = self.update_search(SearchMsg::Submit);
                Task::batch(vec![nav, run])
            }
            Message::ToastDismiss(id) => {
                self.toasts.retain(|t| t.id != id);
                Task::none()
            }
            Message::Modal(msg) => self.update_modal(msg),
            Message::Command(cmd) => self.handle_command(cmd),
            Message::Login(msg) => self.update_login(msg),
            Message::Repos(msg) => self.update_repos(msg),
            Message::Remote(msg) => self.update_remote(msg),
            Message::Issue(msg) => self.update_issue(msg),
            Message::Pull(msg) => self.update_pull(msg),
            Message::Issues(msg) => self.update_issues(msg),
            Message::Pulls(msg) => self.update_pulls(msg),
            Message::Actions(msg) => self.update_actions(msg),
            Message::Notifications(msg) => self.update_notifications(msg),
            Message::Search(msg) => self.update_search(msg),
            Message::Social(msg) => self.update_social(msg),
            Message::Activity(msg) => self.update_activity(msg),
            Message::Local(msg) => self.update_local(msg),
            Message::History(msg) => self.update_history(msg),
            Message::Compare(msg) => self.update_compare(msg),
            Message::Workspace(msg) => self.update_workspace(msg),
            Message::TerminalUi(msg) => self.update_terminal_ui(msg),
            Message::Editor(msg) => self.update_editor(msg),
            Message::SettingsUi(msg) => self.update_settings(msg),
            Message::Update(msg) => self.update_updater(msg),
            Message::Ports(msg) => self.update_ports(msg),
            Message::CloneStarted(result) => self.handle_clone_started(result),
            Message::CloneEvent(event) => self.handle_clone_event(event),
            Message::ChainPushProgress(progress) => {
                if progress.belongs_to(self.chain_push_id) {
                    self.chain_push = Some(progress);
                }
                Task::none()
            }
            Message::GitHistory(msg) => self.update_git_history(msg),
            Message::Templates(msg) => self.update_templates(msg),
            Message::Cloudflare(msg) => self.update_cloudflare(msg),
            Message::AvatarLoaded { url, result } => {
                self.avatars.insert(url, Load::from_result(result.map(iced::widget::image::Handle::from_bytes)));
                Task::none()
            }
            Message::MarkdownImageLoaded(_url) => Task::none(),
            Message::InboxCheck => self.check_inbox(),
        }
    }
}

fn terminal_stream() -> impl futures::Stream<Item = Message> {
    futures::stream::unfold(crate::terminal::term_events(), |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => return Some((Message::TermEvent(ev), rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    })
}

fn clone_event_stream() -> impl futures::Stream<Item = Message> {
    futures::stream::unfold(crate::clone::events(), |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => return Some((Message::CloneEvent(ev), rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    })
}

fn chain_push_stream() -> impl futures::Stream<Item = Message> {
    futures::stream::unfold(crate::git::chain_push_events(), |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(progress) => return Some((Message::ChainPushProgress(progress), rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    })
}

fn markdown_image_stream() -> impl futures::Stream<Item = Message> {
    futures::stream::unfold(crate::md_images::events(), |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(url) => return Some((Message::MarkdownImageLoaded(url), rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    })
}

/// Entry point used by `main.rs`.
pub fn run() -> iced::Result {
    iced::application(App::title, App::update, ui_view)
        .theme(App::app_theme)
        .subscription(App::subscription)
        .window(window::Settings {
            size: iced::Size::new(1440.0, 900.0),
            min_size: Some(iced::Size::new(1040.0, 660.0)),
            decorations: true,
            transparent: false,
            resizable: true,
            exit_on_close_request: false,
            icon: load_window_icon(),
            ..Default::default()
        })
        .antialiasing(true)
        .default_font(crate::theme::ui_font())
        .run_with(App::new)
}

fn ui_view(app: &App) -> Element<'_, Message> {
    crate::ui::shell::view(app)
}

/// Loads the Patchwork brand-kit app icon (`brandkit/app-icons/patchwork-icon-256.png`) as
/// the window/taskbar icon.
fn load_window_icon() -> Option<window::Icon> {
    let bytes = include_bytes!("../brandkit/app-icons/patchwork-icon-256.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    window::icon::from_rgba(img.into_raw(), w, h).ok()
}

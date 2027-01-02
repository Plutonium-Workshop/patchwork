//! Authentication: personal access tokens, OAuth device flow, accounts and session switching.

use crate::app::App;
use crate::auth::{self, Secret, TokenUser};
use crate::message::Message;
use crate::state::*;
use iced::Task;
use std::time::{Duration, Instant};

impl App {
    /// Returns the OAuth client ID: a saved override in Settings first, then the built-in
    /// Patchwork app, then the value typed on the login screen. A typed ID is saved to
    /// Settings only after GitHub accepts it (see `DeviceRequested`).
    fn effective_client_id(&self) -> Option<String> {
        let saved = self.settings.oauth_client_id.trim();
        let builtin = auth::builtin_client_id();
        let typed = self.login.client_id_input.trim();
        auth::resolve_client_id(saved, builtin, typed).map(str::to_string)
    }

    pub(crate) fn update_login(&mut self, msg: LoginMsg) -> Task<Message> {
        match msg {
            LoginMsg::SetMethod(method) => {
                self.login.method = method;
                self.login.error = None;
                Task::none()
            }
            LoginMsg::TokenInput(v) => {
                self.login.token_input = v;
                self.login.error = None;
                Task::none()
            }
            LoginMsg::ToggleShowToken => {
                self.login.show_token = !self.login.show_token;
                Task::none()
            }
            LoginMsg::ClientIdInput(v) => {
                self.login.client_id_input = v;
                self.login.error = None;
                Task::none()
            }
            LoginMsg::SubmitToken => {
                if self.login.busy {
                    return Task::none();
                }
                let raw = self.login.token_input.trim().to_string();
                if raw.is_empty() {
                    self.login.error = Some("Paste a GitHub personal access token first.".into());
                    return Task::none();
                }
                let token = Secret::new(raw);
                // Clear the input as soon as the token is captured in memory.
                self.login.token_input.clear();
                self.login.busy = true;
                self.login.error = None;
                self.login.status = "Checking the token with GitHub…".into();
                Task::perform(
                    async move {
                        let result = auth::validate_token(&token).await;
                        (token, result)
                    },
                    |(token, result)| Message::Login(LoginMsg::TokenValidated { token, result }),
                )
            }
            LoginMsg::StartDeviceFlow => {
                if self.login.busy {
                    return Task::none();
                }
                let Some(client_id) = self.effective_client_id() else {
                    self.login.error = Some(
                        "Sign in with GitHub needs a GitHub OAuth App client ID. Enter one on the sign-in screen, or use a personal access token.".into(),
                    );
                    return Task::none();
                };
                self.login.busy = true;
                self.login.error = None;
                self.login.status = "Requesting a device code from GitHub…".into();
                let request_id = client_id.clone();
                Task::perform(
                    async move { auth::request_device_code(&request_id, auth::SCOPES).await },
                    move |result| Message::Login(LoginMsg::DeviceRequested { client_id: client_id.clone(), result }),
                )
            }
            LoginMsg::DeviceFlowOpenBrowser => {
                if let Some(device) = &self.login.device {
                    let url = device.verification_uri.clone();
                    if let Err(e) = crate::util::open_url(&url) {
                        self.login.error = Some(format!("Could not open the browser: {e}. Open {url} manually."));
                    }
                }
                Task::none()
            }
            LoginMsg::DeviceFlowCancel => {
                self.login.device = None;
                self.login.next_poll = None;
                self.login.busy = false;
                self.login.status.clear();
                self.login.error = None;
                Task::none()
            }
            LoginMsg::ContinueAsGuest => {
                self.login.guest = true;
                self.login.error = None;
                // Guests always get the welcome tour, even if it was completed in an earlier session.
                self.open_tutorial(true);
                Task::none()
            }
            LoginMsg::BackToLogin => {
                self.login.guest = false;
                self.close_tutorial();
                Task::none()
            }
            LoginMsg::DismissError => {
                self.login.error = None;
                Task::none()
            }
            LoginMsg::DeviceRequested { client_id, result } => {
                self.login.busy = false;
                match result {
                    Ok(code) => {
                        let expires_at = chrono::Utc::now().timestamp() + code.expires_in as i64;
                        let interval = code.interval.max(5);
                        let uri = code.verification_uri.clone();
                        // Remember a client ID typed on the sign-in screen once GitHub accepts it.
                        if auth::builtin_client_id().is_empty() {
                            let typed = self.login.client_id_input.trim().to_string();
                            if !typed.is_empty() && self.settings.oauth_client_id != typed {
                                self.settings.oauth_client_id = typed;
                                self.save_settings();
                            }
                        }
                        self.login.device = Some(DeviceAuth {
                            device_code: code.device_code,
                            user_code: code.user_code.clone(),
                            verification_uri: code.verification_uri,
                            client_id,
                            expires_at,
                            interval,
                        });
                        self.login.next_poll = Some(Instant::now() + Duration::from_secs(interval));
                        let copied = arboard::Clipboard::new()
                            .and_then(|mut clipboard| clipboard.set_text(code.user_code.clone()))
                            .is_ok();
                        let mut status = if copied {
                            String::new()
                        } else {
                            format!("Enter code {} at {} to authorize Patchwork. Waiting for authorization…", code.user_code, uri)
                        };
                        if let Err(e) = crate::util::open_url(&uri) {
                            // Browser launch failed; the code and URL are still shown in the UI.
                            status = format!("Could not open the browser automatically: {e}. Open {uri} and enter code {}.", code.user_code);
                        }
                        self.login.status = status;
                        self.login.error = None;
                    }
                    Err(e) => {
                        self.login.error = Some(e);
                        self.login.status.clear();
                    }
                }
                Task::none()
            }
            LoginMsg::DevicePolled(result) => {
                self.login.busy = false;
                match result {
                    Ok(auth::TokenPoll::Pending) => {
                        let interval = self.login.device.as_ref().map(|d| d.interval).unwrap_or(5);
                        self.login.next_poll = Some(Instant::now() + Duration::from_secs(interval));
                    }
                    Ok(auth::TokenPoll::SlowDown) => {
                        if let Some(d) = self.login.device.as_mut() {
                            d.interval += 5;
                        }
                        let interval = self.login.device.as_ref().map(|d| d.interval).unwrap_or(10);
                        self.login.next_poll = Some(Instant::now() + Duration::from_secs(interval));
                    }
                    Ok(auth::TokenPoll::Expired) => {
                        self.login.device = None;
                        self.login.next_poll = None;
                        self.login.status.clear();
                        self.login.error = Some("The device code expired. Start again to get a new code.".into());
                    }
                    Ok(auth::TokenPoll::Denied) => {
                        self.login.device = None;
                        self.login.next_poll = None;
                        self.login.status.clear();
                        self.login.error = Some("Authorization was denied on GitHub.".into());
                    }
                    Ok(auth::TokenPoll::Error(e)) => {
                        self.login.device = None;
                        self.login.next_poll = None;
                        self.login.status.clear();
                        self.login.error = Some(e);
                    }
                    Ok(auth::TokenPoll::Authorized { token, scopes }) => {
                        self.login.device = None;
                        self.login.next_poll = None;
                        self.login.status = "Authorized. Loading your account…".into();
                        self.login.busy = true;
                        return Task::perform(
                            async move {
                                let result = auth::validate_token(&token).await;
                                (token, result)
                            },
                            |(token, result)| Message::Login(LoginMsg::TokenValidated { token, result }),
                        );
                    }
                    Err(e) => {
                        // Network errors: keep polling while the device code is still valid.
                        let still_valid = self.login.device.as_ref().map(|d| chrono::Utc::now().timestamp() < d.expires_at).unwrap_or(false);
                        if still_valid {
                            let interval = self.login.device.as_ref().map(|d| d.interval).unwrap_or(5);
                            self.login.next_poll = Some(Instant::now() + Duration::from_secs(interval));
                            self.login.error = Some(format!("Waiting for GitHub… ({e})"));
                        } else {
                            self.login.device = None;
                            self.login.next_poll = None;
                            self.login.status.clear();
                            self.login.error = Some(e);
                        }
                    }
                }
                Task::none()
            }
            LoginMsg::DeviceAuthorized { .. } => Task::none(),
            LoginMsg::TokenValidated { token, result } => {
                self.login.busy = false;
                match result {
                    Ok((user, scopes)) => self.finish_sign_in(token, user, scopes),
                    Err(e) => {
                        self.login.status.clear();
                        self.login.error = Some(e);
                        Task::none()
                    }
                }
            }
        }
    }

    /// Polls the token endpoint once for an in-flight device authorization.
    pub(crate) fn poll_device_once(&mut self) -> Task<Message> {
        let Some(device) = self.login.device.clone() else {
            return Task::none();
        };
        if chrono::Utc::now().timestamp() >= device.expires_at {
            self.login.device = None;
            self.login.next_poll = None;
            self.login.status.clear();
            self.login.error = Some("The device code expired. Start again to get a new code.".into());
            return Task::none();
        }
        let client_id = if device.client_id.trim().is_empty() {
            match self.effective_client_id() {
                Some(id) => id,
                None => return Task::none(),
            }
        } else {
            device.client_id.clone()
        };
        let code = device.device_code.clone();
        self.login.busy = true;
        Task::perform(async move { auth::poll_device_token(&client_id, &code).await }, |r| Message::Login(LoginMsg::DevicePolled(r)))
    }

    fn finish_sign_in(&mut self, token: Secret, user: TokenUser, scopes: Vec<String>) -> Task<Message> {
        let token_ref = format!("account-{}", user.id);
        if let Err(e) = auth::store_token(&token_ref, &token) {
            self.login.busy = false;
            self.login.error = Some(e);
            return Task::none();
        }
        let acc = crate::db::AccountRow {
            id: user.id,
            login: user.login.clone(),
            name: user.name.clone().unwrap_or_default(),
            avatar_url: user.avatar_url.clone().unwrap_or_default(),
            scopes: scopes.join(", "),
            token_ref,
            added_at: chrono::Utc::now().timestamp(),
        };
        if let Err(e) = self.db.upsert_account(&acc) {
            self.login.busy = false;
            self.login.error = Some(e);
            return Task::none();
        }
        self.accounts = self.db.accounts();
        self.active_account = self.accounts.iter().find(|a| a.id == acc.id).cloned().or(Some(acc.clone()));
        self.token = Some(token);
        self.settings.active_account = Some(acc.id);
        self.reset_github();
        // Reset per-account view state so nothing from a previous account remains visible.
        self.reset_account_scoped_state();
        self.login.token_input.clear();
        self.login.show_token = false;
        self.login.busy = false;
        self.login.error = None;
        self.login.status.clear();
        self.login.device = None;
        self.login.next_poll = None;
        self.login.guest = false;
        self.auth_banner = None;
        if self.login.client_id_input.trim().is_empty() {
            self.login.client_id_input = self.settings.oauth_client_id.clone();
        }
        self.maybe_open_tutorial_after_sign_in();
        self.save_settings();
        self.toast_success(format!("Signed in as @{}.", acc.login));
        let nav = self.navigate(Route::Dashboard);
        let avatar = match self.active_account.clone() {
            Some(a) => self.ensure_avatar(&a.avatar_url),
            None => Task::none(),
        };
        Task::batch(vec![nav, avatar])
    }

    fn reset_account_scoped_state(&mut self) {
        self.recent_repos = self.db.recent_list(12);
        self.repos.loaded_mine = false;
        self.repos.loaded_starred = false;
        self.repos.mine = Load::Idle;
        self.repos.starred = Load::Idle;
        self.issues.loaded_account = None;
        self.issues.items = Load::Idle;
        self.pulls.loaded_account = None;
        self.pulls.items = Load::Idle;
        self.notifications = NotificationsState { last_poll: Some(Instant::now()), ..Default::default() };
        self.unread_notifications = 0;
        self.activity = ActivityState::default();
        self.social = SocialState::default();
        self.issue_view = None;
        self.pull_view = None;
        self.actions.run_detail = None;
        self.search.results = Load::Idle;
        self.remote = RemoteRepoState::default();
        self.repos.explore = Load::Idle;
    }

    /// Switches to another saved account by reloading its token from Windows Credential Manager.
    pub(crate) fn switch_account(&mut self, id: i64) -> Task<Message> {
        let Some(acc) = self.accounts.iter().find(|a| a.id == id).cloned() else {
            self.toast_error("That account is no longer saved.");
            return Task::none();
        };
        if self.active_account.as_ref().map(|a| a.id) == Some(id) {
            return Task::none();
        }
        match auth::load_token(&acc.token_ref) {
            Ok(token) if !token.is_empty() => {
                self.token = Some(token);
                self.active_account = Some(acc.clone());
                self.settings.active_account = Some(id);
                self.reset_github();
                self.reset_account_scoped_state();
                self.auth_banner = None;
                self.maybe_open_tutorial_after_sign_in();
                self.save_settings();
                self.toast_success(format!("Switched to @{}.", acc.login));
                let route = self.route.clone();
                self.route_history.clear();
                let load = self.apply_route_load(&route);
                let avatar = self.ensure_avatar(&acc.avatar_url);
                Task::batch(vec![load, avatar])
            }
            Ok(_) => {
                self.toast_error(format!("No saved credential for @{}. Sign in again.", acc.login));
                Task::none()
            }
            Err(e) => {
                self.toast_error(format!("Could not load the credential for @{}: {e}", acc.login));
                Task::none()
            }
        }
    }

    /// Signs out of one account: deletes its token and account row.
    pub(crate) fn sign_out(&mut self, id: i64, login: &str) -> Task<Message> {
        let target = self.accounts.iter().find(|a| a.id == id).cloned();
        if let Some(acc) = &target {
            if let Err(e) = auth::delete_token(&acc.token_ref) {
                self.toast(BadgeKind::Warning, format!("Credential store: {e}"));
            }
        }
        if let Err(e) = self.db.remove_account(id) {
            self.toast_error(e);
            return Task::none();
        }
        self.accounts = self.db.accounts();
        let was_active = self.active_account.as_ref().map(|a| a.id) == Some(id);
        if was_active {
            self.token = None;
            self.active_account = None;
            self.settings.active_account = None;
            self.reset_github();
            self.reset_account_scoped_state();
            self.route = Route::Dashboard;
            self.route_history.clear();
            self.issue_view = None;
            self.pull_view = None;
            self.close_tutorial();
            // Switch to another saved account automatically when one exists.
            if let Some(next) = self.accounts.first().cloned() {
                self.settings.active_account = Some(next.id);
                match auth::load_token(&next.token_ref) {
                    Ok(token) if !token.is_empty() => {
                        self.token = Some(token);
                        self.active_account = Some(next);
                        self.reset_github();
                        self.maybe_open_tutorial_after_sign_in();
                        self.toast_success(format!("Signed out of @{login}. Now using @{}.", self.active_account.as_ref().map(|a| a.login.clone()).unwrap_or_default()));
                    }
                    _ => {
                        self.login.guest = false;
                        self.toast_success(format!("Signed out of @{login}."));
                    }
                }
            } else {
                self.login.guest = false;
                self.toast_success(format!("Signed out of @{login}."));
            }
            self.save_settings();
            if self.signed_in() {
                let route = self.route.clone();
                return self.apply_route_load(&route);
            }
            return Task::none();
        }
        self.save_settings();
        self.toast_success(format!("Signed out of @{login}."));
        Task::none()
    }

    /// Revalidates the active token's grants (`X-OAuth-Scopes`) without exposing it.
    pub(crate) fn refresh_active_scopes(&mut self) -> Task<Message> {
        let Some(token) = self.token.clone() else {
            return Task::none();
        };
        let Some(acc) = self.active_account.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth::validate_token(&token).await;
                (acc, result)
            },
            |(acc, result)| match result {
                Ok((user, scopes)) => Message::SettingsUi(SettingsMsg::ScopesRefreshed {
                    id: acc.id,
                    login: user.login,
                    name: user.name.unwrap_or_default(),
                    avatar_url: user.avatar_url.unwrap_or_default(),
                    scopes: scopes.join(", "),
                }),
                Err(e) => Message::SettingsUi(SettingsMsg::AccountError(e)),
            },
        )
    }
}

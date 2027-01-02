//! Update handlers for modals, confirmations, pending actions and settings.

use crate::app::App;
use crate::config::{shortcut_description, DEFAULT_SHORTCUTS};
use crate::github::types::*;
use crate::message::Message;
use crate::state::*;
use iced::Task;
use serde_json::json;

fn set_modal_busy(modal: &mut Option<Modal>, busy: bool) {
    match modal {
        Some(Modal::CreateRepo(f)) => f.busy = busy,
        Some(Modal::NewIssue(f)) => f.busy = busy,
        Some(Modal::NewPull(f)) => f.busy = busy,
        Some(Modal::Clone(f)) => f.busy = busy,
        Some(Modal::Branch(f)) => f.busy = busy,
        Some(Modal::Release(f)) => f.busy = busy,
        Some(Modal::Label(f)) => f.busy = busy,
        Some(Modal::Milestone(f)) => f.busy = busy,
        Some(Modal::Gist(f)) => f.busy = busy,
        Some(Modal::Webhook(f)) => f.busy = busy,
        Some(Modal::DeployKey(f)) => f.busy = busy,
        Some(Modal::Secret(f)) => f.busy = busy,
        Some(Modal::Variable(f)) => f.busy = busy,
        Some(Modal::Prompt(f)) => f.busy = busy,
        _ => {}
    }
}

fn set_modal_error(modal: &mut Option<Modal>, err: String) {
    match modal {
        Some(Modal::CreateRepo(f)) => f.error = Some(err),
        Some(Modal::NewIssue(f)) => f.error = Some(err),
        Some(Modal::NewPull(f)) => f.error = Some(err),
        Some(Modal::Clone(f)) => f.error = Some(err),
        Some(Modal::Branch(f)) => f.error = Some(err),
        Some(Modal::Release(f)) => f.error = Some(err),
        Some(Modal::Label(f)) => f.error = Some(err),
        Some(Modal::Milestone(f)) => f.error = Some(err),
        Some(Modal::Gist(f)) => f.error = Some(err),
        Some(Modal::Webhook(f)) => f.error = Some(err),
        Some(Modal::DeployKey(f)) => f.error = Some(err),
        Some(Modal::Secret(f)) => f.error = Some(err),
        Some(Modal::Variable(f)) => f.error = Some(err),
        Some(Modal::Prompt(f)) => f.error = Some(err),
        _ => {}
    }
}

fn cf_err_msg(e: crate::cloudflare::CloudflareError) -> String {
    match e.permission_hint() {
        Some(hint) if e.is_auth_error() || e.is_forbidden() => format!("{} {hint}", e.user_message()),
        _ => e.user_message(),
    }
}

impl App {
    // =====================================================================
    // Modal input & submission
    // =====================================================================

    /// Copies the live composer content back to the open issue / pull request form.
    fn sync_composer_body(&mut self) {
        let text = self.composer.text();
        self.sync_composer_body_text(text);
    }

    fn sync_composer_body_text(&mut self, text: String) {
        match self.modal.as_mut() {
            Some(Modal::NewIssue(f)) => f.body = text,
            Some(Modal::NewPull(f)) => f.body = text,
            _ => {}
        }
    }

    fn attach_composer_file(&mut self, path: std::path::PathBuf) {
        match crate::composer::read_attachment(&path) {
            Ok(attachment) => {
                let text = self.composer.append_attachment(attachment);
                self.sync_composer_body_text(text);
            }
            Err(e) => self.toast(BadgeKind::Warning, e),
        }
    }

    pub(crate) fn handle_clone_started(&mut self, result: Result<(), String>) -> Task<Message> {
        self.clone_ui.pending = false;
        match result {
            Ok(()) => {
                self.clone_ui.running = true;
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.busy = true;
                    f.error = None;
                }
                Task::none()
            }
            Err(e) => {
                self.clone_ui.running = false;
                self.clone_ui.stage.clear();
                self.clone_ui.detail.clear();
                self.clone_ui.percent = None;
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.busy = false;
                    f.error = Some(e.clone());
                }
                self.toast_error(e);
                Task::none()
            }
        }
    }

    pub(crate) fn handle_clone_event(&mut self, event: crate::clone::CloneEvent) -> Task<Message> {
        use crate::clone::CloneEvent;
        match event {
            CloneEvent::Started { url, destination } => {
                self.clone_ui.running = true;
                self.clone_ui.pending = false;
                self.clone_ui.url = url;
                self.clone_ui.destination = destination.display().to_string();
                self.clone_ui.stage = "Starting clone".into();
                self.clone_ui.detail = "Connecting to the repository…".into();
                if self.clone_ui.percent.is_none() {
                    self.clone_ui.percent = Some(0);
                }
                Task::none()
            }
            CloneEvent::Progress { percent, stage, detail } => {
                self.clone_ui.running = true;
                if percent.is_some() {
                    self.clone_ui.percent = percent;
                }
                self.clone_ui.stage = stage;
                self.clone_ui.detail = detail;
                Task::none()
            }
            CloneEvent::Done { destination, result } => {
                self.clone_ui = CloneUiState::default();
                match result {
                    Ok(()) => {
                        let dest_text = destination.display().to_string();
                        let _ = crate::git_history::record_command(
                            &self.db,
                            &destination,
                            "Clone repository",
                            true,
                            &format!("Cloned into {dest_text}."),
                        );
                        self.close_modal_animated();
                        self.toast_success(format!("Cloned into {dest_text}."));
                        self.open_local_repo(destination, true)
                    }
                    Err(e) => {
                        if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                            f.busy = false;
                            f.error = Some(e.clone());
                        }
                        self.toast_error(format!("Clone failed: {e}"));
                        Task::none()
                    }
                }
            }
            CloneEvent::Cancelled { .. } => {
                self.clone_ui = CloneUiState::default();
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.busy = false;
                    f.error = None;
                }
                self.toast(BadgeKind::Info, "Clone cancelled.");
                Task::none()
            }
        }
    }

    pub(crate) fn update_modal(&mut self, msg: ModalMsg) -> Task<Message> {
        match msg {
            ModalMsg::Close => {
                if matches!(self.modal, Some(Modal::Clone(_))) && (self.clone_ui.running || self.clone_ui.pending) {
                    self.toast(BadgeKind::Warning, "Cancel the active clone before closing this dialog.");
                    return Task::none();
                }
                self.close_modal_animated();
                Task::none()
            }
            ModalMsg::CloneStarted(result) => self.handle_clone_started(result),
            ModalMsg::Confirm => {
                match self.modal.clone() {
                    Some(Modal::Confirm(d)) => {
                        self.close_modal_animated();
                        self.execute_pending(d.action)
                    }
                    Some(_) => self.modal_submit(),
                    None => Task::none(),
                }
            }
            ModalMsg::CreateRepoName(v) => {
                if let Some(Modal::CreateRepo(f)) = self.modal.as_mut() {
                    f.name = v;
                }
                Task::none()
            }
            ModalMsg::CreateRepoDescription(v) => {
                if let Some(Modal::CreateRepo(f)) = self.modal.as_mut() {
                    f.description = v;
                }
                Task::none()
            }
            ModalMsg::CreateRepoPrivate(b) => {
                if let Some(Modal::CreateRepo(f)) = self.modal.as_mut() {
                    f.private = b;
                }
                Task::none()
            }
            ModalMsg::CreateRepoAutoInit(b) => {
                if let Some(Modal::CreateRepo(f)) = self.modal.as_mut() {
                    f.auto_init = b;
                }
                Task::none()
            }
            ModalMsg::CreateRepoGitignore(v) => {
                if let Some(Modal::CreateRepo(f)) = self.modal.as_mut() {
                    f.gitignore = v;
                }
                Task::none()
            }
            ModalMsg::CreateRepoLicense(v) => {
                if let Some(Modal::CreateRepo(f)) = self.modal.as_mut() {
                    f.license = v;
                }
                Task::none()
            }
            ModalMsg::CreateRepoSubmit => {
                let Some(Modal::CreateRepo(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy {
                    return Task::none();
                }
                let name = f.name.trim().to_string();
                if name.is_empty() {
                    set_modal_error(&mut self.modal, "Enter a repository name.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to create repositories.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                if let Some(Modal::CreateRepo(m)) = self.modal.as_mut() {
                    m.error = None;
                }
                Task::perform(
                    async move {
                        let gitignore = if f.gitignore.trim().is_empty() || f.gitignore == "None" { None } else { Some(f.gitignore.as_str()) };
                        let license = if f.license.trim().is_empty() || f.license == "None" { None } else { Some(f.license.as_str()) };
                        let repo = gh.create_repo(&name, f.description.trim(), f.private, f.auto_init, gitignore, license).await.map_err(|e| e.user_message())?;
                        Ok::<(String, String), String>((repo.owner_login().to_string(), repo.repo_name().to_string()))
                    },
                    |r| Message::Modal(ModalMsg::CreateRepoDone(r)),
                )
            }
            ModalMsg::CreateRepoDone(result) => match result {
                Ok((owner, name)) => {
                    self.close_modal_animated();
                    self.toast_success(format!("Created repository {owner}/{name}."));
                    self.repos.loaded_mine = false;
                    self.open_remote_repo(&owner, &name)
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- New issue ----------
            ModalMsg::IssueTitle(v) => {
                if let Some(Modal::NewIssue(f)) = self.modal.as_mut() {
                    f.title = v;
                }
                Task::none()
            }
            ModalMsg::IssueBody(v) => {
                if let Some(Modal::NewIssue(f)) = self.modal.as_mut() {
                    f.body = v;
                }
                Task::none()
            }
            ModalMsg::IssueLabels(v) => {
                if let Some(Modal::NewIssue(f)) = self.modal.as_mut() {
                    f.labels_input = v;
                }
                Task::none()
            }
            ModalMsg::IssueAssignee(v) => {
                if let Some(Modal::NewIssue(f)) = self.modal.as_mut() {
                    f.assignee = v;
                }
                Task::none()
            }
            ModalMsg::IssueUseTemplate(i) => {
                let mut applied = None;
                if let Some(Modal::NewIssue(f)) = self.modal.as_mut() {
                    if let Some((name, _desc, body)) = f.templates.get(i).cloned() {
                        if f.title.trim().is_empty() {
                            f.title = name;
                        }
                        f.body = body.clone();
                        applied = Some(body);
                    }
                }
                if let Some(body) = applied {
                    self.composer.set_text(&body);
                }
                Task::none()
            }
            ModalMsg::ComposerAction(action) => {
                self.composer.content.perform(action);
                self.sync_composer_body();
                Task::none()
            }
            ModalMsg::ComposerPreview(on) => {
                self.composer.preview = on;
                Task::none()
            }
            ModalMsg::ComposerHeight(h) => {
                self.composer.height = h.clamp(crate::composer::MIN_HEIGHT, crate::composer::MAX_HEIGHT);
                Task::none()
            }
            ModalMsg::ComposerHover(hover) => {
                self.composer.drop_hover = hover;
                Task::none()
            }
            ModalMsg::ComposerAttach => Task::perform(
                async move {
                    crate::update::run_blocking(|| rfd::FileDialog::new().set_title("Attach file to composer").pick_file())
                        .await
                        .ok()
                        .flatten()
                },
                |path| Message::Modal(ModalMsg::ComposerFilePicked(path)),
            ),
            ModalMsg::ComposerFilePicked(Some(path)) | ModalMsg::ComposerFileDropped(path) => {
                self.composer.drop_hover = false;
                self.attach_composer_file(path);
                Task::none()
            }
            ModalMsg::ComposerFilePicked(None) => Task::none(),
            ModalMsg::ComposerRemoveAttachment(i) => {
                if let Some(text) = self.composer.remove_attachment(i) {
                    self.sync_composer_body_text(text);
                }
                Task::none()
            }
            ModalMsg::IssueTemplatesLoaded(result) => {
                if let Some(Modal::NewIssue(f)) = self.modal.as_mut() {
                    f.templates = result.unwrap_or_default();
                    f.template_loading = false;
                }
                Task::none()
            }
            ModalMsg::IssueSubmit => {
                let Some(Modal::NewIssue(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy {
                    return Task::none();
                }
                if f.title.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter an issue title.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to create issues.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        let labels: Vec<String> = f.labels_input.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                        let assign: Vec<String> = f.assignee.split(',').map(|s| s.trim().trim_start_matches('@').to_string()).filter(|s| !s.is_empty()).collect();
                        let issue = gh.create_issue(&f.owner, &f.repo, f.title.trim(), f.body.trim(), &labels, &assign, None).await.map_err(|e| e.user_message())?;
                        Ok::<(String, String, u64), String>((f.owner.clone(), f.repo.clone(), issue.number))
                    },
                    |r| Message::Modal(ModalMsg::CreateIssueDone(r)),
                )
            }
            ModalMsg::CreateIssueDone(result) => match result {
                Ok((owner, repo, number)) => {
                    self.close_modal_animated();
                    self.toast_success(format!("Issue #{number} created."));
                    if matches!(self.route, Route::Issues) {
                        let r = self.update_issues(IssuesMsg::Refresh);
                        let o = self.open_issue(&owner, &repo, number);
                        Task::batch(vec![r, o])
                    } else {
                        self.open_issue(&owner, &repo, number)
                    }
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- New pull request ----------
            ModalMsg::PullTitle(v) => {
                if let Some(Modal::NewPull(f)) = self.modal.as_mut() {
                    f.title = v;
                }
                Task::none()
            }
            ModalMsg::PullBody(v) => {
                if let Some(Modal::NewPull(f)) = self.modal.as_mut() {
                    f.body = v;
                }
                Task::none()
            }
            ModalMsg::PullHead(v) => {
                if let Some(Modal::NewPull(f)) = self.modal.as_mut() {
                    f.head = v;
                }
                Task::none()
            }
            ModalMsg::PullBase(v) => {
                if let Some(Modal::NewPull(f)) = self.modal.as_mut() {
                    f.base = v;
                }
                Task::none()
            }
            ModalMsg::PullDraft(b) => {
                if let Some(Modal::NewPull(f)) = self.modal.as_mut() {
                    f.draft = b;
                }
                Task::none()
            }
            ModalMsg::PullTemplateLoaded(result) => {
                let mut applied = None;
                if let Some(Modal::NewPull(f)) = self.modal.as_mut() {
                    if let Ok(Some(body)) = result {
                        if f.body.trim().is_empty() {
                            f.body = body.clone();
                            applied = Some(body);
                        }
                    }
                    f.template_loaded = true;
                }
                if let Some(body) = applied {
                    self.composer.set_text(&body);
                }
                Task::none()
            }
            ModalMsg::PullBranchesLoaded(result) => {
                if let Some(Modal::NewPull(f)) = self.modal.as_mut() {
                    match result {
                        Ok((branches, default_branch)) => {
                            f.branches = branches;
                            if f.base.trim().is_empty() {
                                f.base = default_branch;
                            }
                            // Pre-select a sensible head branch: the first branch that is not the base.
                            if f.head.trim().is_empty() {
                                f.head = f.branches.iter().find(|b| **b != f.base).cloned().unwrap_or_default();
                            }
                            f.error = None;
                        }
                        Err(e) => f.error = Some(e),
                    }
                }
                Task::none()
            }
            ModalMsg::PullSubmit => {
                let Some(Modal::NewPull(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy {
                    return Task::none();
                }
                let title = if f.title.trim().is_empty() { f.head.clone() } else { f.title.trim().to_string() };
                if f.head.trim().is_empty() || f.base.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Choose a head branch and a base branch.".into());
                    return Task::none();
                }
                if f.head == f.base {
                    set_modal_error(&mut self.modal, "The head branch and base branch must be different.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to create pull requests.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        let pr = gh.create_pull(&f.owner, &f.repo, &title, f.head.trim(), f.base.trim(), f.body.trim(), f.draft).await.map_err(|e| e.user_message())?;
                        Ok::<(String, String, u64), String>((f.owner.clone(), f.repo.clone(), pr.number))
                    },
                    |r| Message::Modal(ModalMsg::CreatePullDone(r)),
                )
            }
            ModalMsg::CreatePullDone(result) => match result {
                Ok((owner, repo, number)) => {
                    self.close_modal_animated();
                    self.toast_success(format!("Pull request #{number} created."));
                    let refresh = if matches!(self.route, Route::Pulls) { self.update_pulls(PullsMsg::Refresh) } else { Task::none() };
                    let open = self.open_pull(&owner, &repo, number);
                    Task::batch(vec![refresh, open])
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- Clone ----------
            ModalMsg::CloneUrl(v) => {
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.url = v;
                }
                Task::none()
            }
            ModalMsg::CloneDest(v) => {
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.dest_dir = v;
                }
                Task::none()
            }
            ModalMsg::CloneBranch(v) => {
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.branch = v;
                }
                Task::none()
            }
            ModalMsg::CloneDepth(v) => {
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.depth = v;
                }
                Task::none()
            }
            ModalMsg::CloneSubmodules(b) => {
                if let Some(Modal::Clone(f)) = self.modal.as_mut() {
                    f.submodules = b;
                }
                Task::none()
            }
            ModalMsg::CloneSubmit => {
                let Some(Modal::Clone(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy || self.clone_ui.running || self.clone_ui.pending {
                    return Task::none();
                }
                let url = f.url.trim().to_string();
                if url.is_empty() {
                    set_modal_error(&mut self.modal, "Enter a repository URL or owner/name.".into());
                    return Task::none();
                }
                let url = normalize_clone_url(&url);
                let options = match crate::clone::CloneOptions::from_input(&f.branch, &f.depth, f.submodules) {
                    Ok(options) => options,
                    Err(e) => {
                        set_modal_error(&mut self.modal, e);
                        return Task::none();
                    }
                };
                let dest_dir = if f.dest_dir.trim().is_empty() { self.settings.clone_dir.clone() } else { f.dest_dir.trim().to_string() };
                let folder = if f.folder_name.trim().is_empty() {
                    url.trim_end_matches('/').trim_end_matches(".git").rsplit('/').next().unwrap_or("repository").to_string()
                } else {
                    f.folder_name.trim().to_string()
                };
                let dest = std::path::Path::new(&dest_dir).join(&folder);
                if dest.exists() {
                    set_modal_error(&mut self.modal, format!("Destination already exists: {}", dest.display()));
                    return Task::none();
                }
                if let Some(parent) = dest.parent() {
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        set_modal_error(&mut self.modal, format!("Could not create {}: {e}", parent.display()));
                        return Task::none();
                    }
                }
                set_modal_busy(&mut self.modal, true);
                if let Some(Modal::Clone(form)) = self.modal.as_mut() {
                    form.error = None;
                }
                self.clone_ui = CloneUiState {
                    pending: true,
                    running: false,
                    url: crate::clone::sanitize_url(&url),
                    destination: dest.display().to_string(),
                    stage: "Starting clone".into(),
                    detail: "Preparing destination…".into(),
                    percent: Some(0),
                };
                Task::perform(async move { crate::clone::start(url, dest, options) }, |r| Message::CloneStarted(r))
            }
            ModalMsg::CloneCancelled => {
                crate::clone::cancel();
                if self.clone_ui.running && self.clone_ui.stage != "Cancelling…" {
                    self.clone_ui.stage = "Cancelling…".into();
                    self.clone_ui.detail = "Stopping the git process and cleaning up…".into();
                }
                Task::none()
            }
            ModalMsg::CloneDone(result) => match result {
                Ok(path) => {
                    self.close_modal_animated();
                    self.toast_success(format!("Cloned into {path}"));
                    self.open_local_repo(std::path::PathBuf::from(path), true)
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- Branch / tag forms ----------
            ModalMsg::BranchName(v) => {
                if let Some(Modal::Branch(f)) = self.modal.as_mut() {
                    f.name = v;
                }
                Task::none()
            }
            ModalMsg::BranchCheckout(b) => {
                if let Some(Modal::Branch(f)) = self.modal.as_mut() {
                    f.checkout = b;
                }
                Task::none()
            }
            ModalMsg::BranchSubmit => {
                let Some(Modal::Branch(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy {
                    return Task::none();
                }
                let name = f.name.trim().to_string();
                if name.is_empty() {
                    set_modal_error(&mut self.modal, "Enter a name.".into());
                    return Task::none();
                }
                set_modal_busy(&mut self.modal, true);
                match f.mode {
                    BranchFormMode::Create | BranchFormMode::Rename(_) => {
                        let Some(cur) = self.local.current.clone() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Open a local repository first.".into());
                            return Task::none();
                        };
                        let mode = f.mode.clone();
                        let checkout = f.checkout;
                        let remote = matches!(mode, BranchFormMode::Rename(ref old) if old.starts_with("remote:"));
                        if remote {
                            // Renaming a branch on GitHub is an API call.
                            if let BranchFormMode::Rename(old) = &mode {
                                let old = old.trim_start_matches("remote:").to_string();
                                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                                let Some(gh) = self.api_client() else {
                                    set_modal_busy(&mut self.modal, false);
                                    set_modal_error(&mut self.modal, "Sign in to rename remote branches.".into());
                                    return Task::none();
                                };
                                let new_name = name.clone();
                                return Task::perform(
                                    async move { gh.rename_branch(&owner, &repo, &old, &new_name).await.map(|_| format!("Renamed {old} to {new_name}.")).map_err(|e| e.user_message()) },
                                    |result| Message::Modal(ModalMsg::BranchDone { result, remote: true }),
                                );
                            }
                            Task::none()
                        } else {
                            let p = cur.path.clone();
                            let db = self.db.clone();
                            let action_label = match mode {
                                BranchFormMode::Create => "Create branch",
                                BranchFormMode::Rename(_) => "Rename branch",
                                _ => "Branch operation",
                            };
                            Task::perform(
                                crate::update::run_blocking(move || {
                                    let g = crate::git::Git::new(&p);
                                    let outcome: Result<String, String> = match &mode {
                                        BranchFormMode::Create => g
                                            .create_branch(&name, None, checkout)
                                            .map(|_| if checkout { format!("Created and switched to {name}.") } else { format!("Created branch {name}.") })
                                            .map_err(|e| e.to_string()),
                                        BranchFormMode::Rename(old) => g
                                            .rename_branch(old, &name)
                                            .map(|_| format!("Renamed {old} to {name}."))
                                            .map_err(|e| e.to_string()),
                                        _ => Err("Unsupported branch operation.".to_string()),
                                    };
                                    match &outcome {
                                        Ok(msg) => {
                                            let _ = crate::git_history::record_command(&db, &p, action_label, true, msg);
                                        }
                                        Err(e) => {
                                            let _ = crate::git_history::record_command(&db, &p, action_label, false, e);
                                        }
                                    }
                                    outcome
                                }),
                                |r| Message::Modal(ModalMsg::BranchDone { result: r.and_then(|x| x), remote: false }),
                            )
                        }
                    }
                    BranchFormMode::CreateRemote { owner, repo, start_sha, start_point } => {
                        let Some(gh) = self.api_client() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Sign in to create branches on GitHub.".into());
                            return Task::none();
                        };
                        let n = name.clone();
                        Task::perform(
                            async move { gh.create_branch(&owner, &repo, &n, &start_sha).await.map(|_| format!("Created remote branch {n} from {start_point}.")).map_err(|e| e.user_message()) },
                            |result| Message::Modal(ModalMsg::BranchDone { result, remote: true }),
                        )
                    }
                    BranchFormMode::CreateTag { owner, repo, start_sha } => {
                        let Some(gh) = self.api_client() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Sign in to create tags on GitHub.".into());
                            return Task::none();
                        };
                        let n = name.clone();
                        let tag_ref = if n.starts_with("refs/tags/") { n.clone() } else { format!("refs/tags/{n}") };
                        Task::perform(
                            async move { gh.create_tag_ref(&owner, &repo, &tag_ref, &start_sha).await.map(|_| format!("Created tag {n}.")).map_err(|e| e.user_message()) },
                            |result| Message::Modal(ModalMsg::BranchDone { result, remote: true }),
                        )
                    }
                }
            }
            ModalMsg::BranchDone { result, remote } => match result {
                Ok(msg) => {
                    self.close_modal_animated();
                    self.toast_success(msg);
                    if remote {
                        let tab = self.remote.tab;
                        let (owner, name) = (self.remote.owner.clone(), self.remote.name.clone());
                        let open = self.update_remote(RemoteMsg::OpenTab(tab));
                        let _ = (owner, name);
                        open
                    } else {
                        self.local_refresh()
                    }
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- Workspace form ----------
            ModalMsg::WorkspaceName(v) => {
                if let Some(Modal::Workspace(f)) = self.modal.as_mut() {
                    f.name = v;
                }
                Task::none()
            }
            ModalMsg::WorkspaceSubmit => {
                let Some(Modal::Workspace(f)) = self.modal.clone() else {
                    return Task::none();
                };
                let name = f.name.trim().to_string();
                if name.is_empty() {
                    if let Some(Modal::Workspace(m)) = self.modal.as_mut() {
                        m.error = Some("Enter a workspace name.".into());
                    }
                    return Task::none();
                }
                let res = match f.id {
                    Some(id) => self.db.workspace_rename(id, &name).map(|_| id),
                    None => self.db.workspace_create(&name),
                };
                match res {
                    Ok(id) => {
                        self.close_modal_animated();
                        self.workspace.list = self.db.workspaces();
                        self.toast_success(if f.id.is_some() { format!("Renamed workspace to {name}.") } else { format!("Created workspace {name}.") });
                        let select = self.update_workspace(WorkspaceMsg::Select(id));
                        select
                    }
                    Err(e) => {
                        if let Some(Modal::Workspace(m)) = self.modal.as_mut() {
                            m.error = Some(e);
                        }
                        Task::none()
                    }
                }
            }
            // ---------- Release form ----------
            ModalMsg::ReleaseTag(v) => {
                if let Some(Modal::Release(f)) = self.modal.as_mut() {
                    f.tag = v;
                }
                Task::none()
            }
            ModalMsg::ReleaseTarget(v) => {
                if let Some(Modal::Release(f)) = self.modal.as_mut() {
                    f.target = v;
                }
                Task::none()
            }
            ModalMsg::ReleasePreviousTag(v) => {
                if let Some(Modal::Release(f)) = self.modal.as_mut() {
                    f.previous_tag = v;
                }
                Task::none()
            }
            ModalMsg::ReleaseGenerateNotes => {
                let Some(Modal::Release(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy || f.generating_notes {
                    return Task::none();
                }
                if f.tag.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter a tag name first so GitHub knows where the new release ends.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to generate release notes.".into());
                    return Task::none();
                };
                if let Some(Modal::Release(form)) = self.modal.as_mut() {
                    form.generating_notes = true;
                    form.error = None;
                }
                let (owner, repo, tag, target, prev) = (
                    f.owner.clone(),
                    f.repo.clone(),
                    f.tag.trim().to_string(),
                    f.target.trim().to_string(),
                    f.previous_tag.trim().to_string(),
                );
                Task::perform(
                    async move {
                        let target = if target.is_empty() { None } else { Some(target.as_str()) };
                        let prev = if prev.is_empty() { None } else { Some(prev.as_str()) };
                        gh.generate_release_notes(&owner, &repo, &tag, target, prev).await.map_err(|e| e.user_message())
                    },
                    |r| Message::Modal(ModalMsg::ReleaseNotesGenerated(r)),
                )
            }
            ModalMsg::ReleaseNotesGenerated(result) => {
                match result {
                    Ok(notes) => {
                        if let Some(Modal::Release(form)) = self.modal.as_mut() {
                            form.generating_notes = false;
                            if form.name.trim().is_empty() && !notes.name.trim().is_empty() {
                                form.name = notes.name.clone();
                            }
                            let generated = notes.body.trim();
                            if !generated.is_empty() {
                                if form.body.trim().is_empty() {
                                    form.body = generated.to_string();
                                } else {
                                    form.body = format!("{}\n\n{generated}", form.body.trim_end());
                                }
                            }
                            form.error = None;
                        }
                        self.toast_success("Release notes generated from commits and merged pull requests.");
                        Task::none()
                    }
                    Err(e) => {
                        if let Some(Modal::Release(form)) = self.modal.as_mut() {
                            form.generating_notes = false;
                        }
                        set_modal_error(&mut self.modal, e);
                        Task::none()
                    }
                }
            }
            ModalMsg::ReleaseName(v) => {
                if let Some(Modal::Release(f)) = self.modal.as_mut() {
                    f.name = v;
                }
                Task::none()
            }
            ModalMsg::ReleaseBody(v) => {
                if let Some(Modal::Release(f)) = self.modal.as_mut() {
                    f.body = v;
                }
                Task::none()
            }
            ModalMsg::ReleaseDraft(b) => {
                if let Some(Modal::Release(f)) = self.modal.as_mut() {
                    f.draft = b;
                }
                Task::none()
            }
            ModalMsg::ReleasePrerelease(b) => {
                if let Some(Modal::Release(f)) = self.modal.as_mut() {
                    f.prerelease = b;
                }
                Task::none()
            }
            ModalMsg::ReleaseSubmit => {
                let Some(Modal::Release(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy || f.generating_notes {
                    return Task::none();
                }
                if f.tag.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter a tag name.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage releases.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        match f.id {
                            Some(id) => {
                                let patch = json!({
                                    "tag_name": f.tag.trim(),
                                    "target_commitish": f.target.trim(),
                                    "name": f.name.trim(),
                                    "body": f.body,
                                    "draft": f.draft,
                                    "prerelease": f.prerelease,
                                });
                                gh.update_release(&f.owner, &f.repo, id, patch).await.map(|_| "Release updated.".to_string()).map_err(|e| e.user_message())
                            }
                            None => {
                                let target = if f.target.trim().is_empty() { None } else { Some(f.target.trim()) };
                                gh.create_release(&f.owner, &f.repo, f.tag.trim(), target, f.name.trim(), &f.body, f.draft, f.prerelease).await.map(|_| "Release published.".to_string()).map_err(|e| e.user_message())
                            }
                        }
                    },
                    |r| Message::Modal(ModalMsg::ReleaseDone(r)),
                )
            }
            ModalMsg::ReleaseDone(result) => match result {
                Ok(msg) => {
                    self.close_modal_animated();
                    self.toast_success(msg);
                    let tab = if self.remote.tab == RemoteTab::Releases { RemoteTab::Releases } else { self.remote.tab };
                    self.update_remote(RemoteMsg::OpenTab(tab))
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- Label ----------
            ModalMsg::LabelName(v) => {
                if let Some(Modal::Label(f)) = self.modal.as_mut() {
                    f.name = v;
                }
                Task::none()
            }
            ModalMsg::LabelColor(v) => {
                if let Some(Modal::Label(f)) = self.modal.as_mut() {
                    f.color = v;
                }
                Task::none()
            }
            ModalMsg::LabelDescription(v) => {
                if let Some(Modal::Label(f)) = self.modal.as_mut() {
                    f.description = v;
                }
                Task::none()
            }
            ModalMsg::LabelSubmit => {
                let Some(Modal::Label(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.name.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter a label name.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage labels.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move { gh.create_label(&f.owner, &f.repo, f.name.trim(), f.color.trim(), f.description.trim()).await.map(|_| format!("Label \"{}\" created.", f.name.trim())).map_err(|e| e.user_message()) },
                    |r| Message::Modal(ModalMsg::AdminDone(r)),
                )
            }
            // ---------- Milestone ----------
            ModalMsg::MilestoneTitle(v) => {
                if let Some(Modal::Milestone(f)) = self.modal.as_mut() {
                    f.title = v;
                }
                Task::none()
            }
            ModalMsg::MilestoneDescription(v) => {
                if let Some(Modal::Milestone(f)) = self.modal.as_mut() {
                    f.description = v;
                }
                Task::none()
            }
            ModalMsg::MilestoneDue(v) => {
                if let Some(Modal::Milestone(f)) = self.modal.as_mut() {
                    f.due_on = v;
                }
                Task::none()
            }
            ModalMsg::MilestoneSubmit => {
                let Some(Modal::Milestone(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.title.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter a milestone title.".into());
                    return Task::none();
                }
                let due = f.due_on.trim().to_string();
                if !due.is_empty() && !is_date_like(&due) {
                    set_modal_error(&mut self.modal, "Due date must look like 2027-03-31T00:00:00Z (ISO 8601).".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage milestones.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        let due = if due.is_empty() { None } else { Some(due.as_str()) };
                        gh.create_milestone(&f.owner, &f.repo, f.title.trim(), f.description.trim(), due).await.map(|_| format!("Milestone \"{}\" created.", f.title.trim())).map_err(|e| e.user_message())
                    },
                    |r| Message::Modal(ModalMsg::AdminDone(r)),
                )
            }
            // ---------- Gist ----------
            ModalMsg::GistDescription(v) => {
                if let Some(Modal::Gist(f)) = self.modal.as_mut() {
                    f.description = v;
                }
                Task::none()
            }
            ModalMsg::GistPublic(b) => {
                if let Some(Modal::Gist(f)) = self.modal.as_mut() {
                    f.public = b;
                }
                Task::none()
            }
            ModalMsg::GistFileName(i, v) => {
                if let Some(Modal::Gist(f)) = self.modal.as_mut() {
                    if let Some(file) = f.files.get_mut(i) {
                        file.name = v;
                    }
                }
                Task::none()
            }
            ModalMsg::GistFileContent(i, v) => {
                if let Some(Modal::Gist(f)) = self.modal.as_mut() {
                    if let Some(file) = f.files.get_mut(i) {
                        file.content = v;
                    }
                }
                Task::none()
            }
            ModalMsg::GistFileAdd => {
                if let Some(Modal::Gist(f)) = self.modal.as_mut() {
                    let n = f.files.len() + 1;
                    f.files.push(GistFileEdit { name: format!("gistfile{n}.txt"), content: String::new(), original_name: None, removed: false });
                }
                Task::none()
            }
            ModalMsg::GistFileRemove(i) => {
                if let Some(Modal::Gist(f)) = self.modal.as_mut() {
                    if let Some(file) = f.files.get(i) {
                        if file.original_name.is_some() {
                            // Existing file: mark for deletion so the update call removes it.
                            if let Some(file) = f.files.get_mut(i) {
                                file.removed = true;
                            }
                        } else {
                            f.files.remove(i);
                        }
                    }
                }
                Task::none()
            }
            ModalMsg::GistSubmit => {
                let Some(Modal::Gist(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy {
                    return Task::none();
                }
                let active: Vec<&GistFileEdit> = f.files.iter().filter(|x| !x.removed).collect();
                if active.is_empty() || active.iter().all(|x| x.name.trim().is_empty()) {
                    set_modal_error(&mut self.modal, "Add at least one file with a name.".into());
                    return Task::none();
                }
                if active.iter().any(|x| x.name.trim().is_empty()) {
                    set_modal_error(&mut self.modal, "Every file needs a name.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage gists.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        match &f.id {
                            None => {
                                let files: Vec<(String, String)> = f.files.iter().filter(|x| !x.removed).map(|x| (x.name.trim().to_string(), x.content.clone())).collect();
                                gh.create_gist(f.description.trim(), f.public, &files).await.map(|_| "Gist created.".to_string()).map_err(|e| e.user_message())
                            }
                            Some(id) => {
                                let mut files: Vec<(String, Option<String>)> = Vec::new();
                                for file in &f.files {
                                    if file.removed {
                                        if let Some(orig) = &file.original_name {
                                            files.push((orig.clone(), None));
                                        }
                                    } else {
                                        let new_name = file.name.trim().to_string();
                                        if let Some(orig) = &file.original_name {
                                            if orig != &new_name {
                                                files.push((orig.clone(), None));
                                            }
                                        }
                                        files.push((new_name, Some(file.content.clone())));
                                    }
                                }
                                gh.update_gist(id, Some(f.description.trim()), &files).await.map(|_| "Gist updated.".to_string()).map_err(|e| e.user_message())
                            }
                        }
                    },
                    |r| Message::Modal(ModalMsg::GistDone(r)),
                )
            }
            ModalMsg::GistDone(result) => match result {
                Ok(msg) => {
                    self.close_modal_animated();
                    self.toast_success(msg);
                    self.update_social(SocialMsg::LoadGists)
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- Webhook ----------
            ModalMsg::WebhookUrl(v) => {
                if let Some(Modal::Webhook(f)) = self.modal.as_mut() {
                    f.url = v;
                }
                Task::none()
            }
            ModalMsg::WebhookContentType(v) => {
                if let Some(Modal::Webhook(f)) = self.modal.as_mut() {
                    f.content_type = v;
                }
                Task::none()
            }
            ModalMsg::WebhookSecret(v) => {
                if let Some(Modal::Webhook(f)) = self.modal.as_mut() {
                    f.secret = v;
                }
                Task::none()
            }
            ModalMsg::WebhookEvents(v) => {
                if let Some(Modal::Webhook(f)) = self.modal.as_mut() {
                    f.events = v;
                }
                Task::none()
            }
            ModalMsg::WebhookActive(b) => {
                if let Some(Modal::Webhook(f)) = self.modal.as_mut() {
                    f.active = b;
                }
                Task::none()
            }
            ModalMsg::WebhookSubmit => {
                let Some(Modal::Webhook(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.url.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter the payload URL.".into());
                    return Task::none();
                }
                let events: Vec<String> = f.events.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                if events.is_empty() {
                    set_modal_error(&mut self.modal, "List at least one event (for example: push, pull_request).".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage webhooks.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        let secret = f.secret.trim();
                        let secret = if secret.is_empty() { None } else { Some(secret) };
                        gh.create_webhook(&f.owner, &f.repo, f.url.trim(), f.content_type.trim(), secret, &events, f.active)
                            .await
                            .map(|_| "Webhook created.".to_string())
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Modal(ModalMsg::AdminDone(r)),
                )
            }
            // ---------- Deploy key ----------
            ModalMsg::DeployKeyTitle(v) => {
                if let Some(Modal::DeployKey(f)) = self.modal.as_mut() {
                    f.title = v;
                }
                Task::none()
            }
            ModalMsg::DeployKeyKey(v) => {
                if let Some(Modal::DeployKey(f)) = self.modal.as_mut() {
                    f.key = v;
                }
                Task::none()
            }
            ModalMsg::DeployKeyReadOnly(b) => {
                if let Some(Modal::DeployKey(f)) = self.modal.as_mut() {
                    f.read_only = b;
                }
                Task::none()
            }
            ModalMsg::DeployKeySubmit => {
                let Some(Modal::DeployKey(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.title.trim().is_empty() || f.key.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter a title and the public key.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage deploy keys.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move { gh.add_deploy_key(&f.owner, &f.repo, f.title.trim(), f.key.trim(), f.read_only).await.map(|_| "Deploy key added.".to_string()).map_err(|e| e.user_message()) },
                    |r| Message::Modal(ModalMsg::AdminDone(r)),
                )
            }
            // ---------- Actions secret ----------
            ModalMsg::SecretName(v) => {
                if let Some(Modal::Secret(f)) = self.modal.as_mut() {
                    f.name = v;
                }
                Task::none()
            }
            ModalMsg::SecretValue(v) => {
                if let Some(Modal::Secret(f)) = self.modal.as_mut() {
                    f.value = v;
                }
                Task::none()
            }
            ModalMsg::SecretSubmit => {
                let Some(Modal::Secret(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.name.trim().is_empty() || f.value.is_empty() {
                    set_modal_error(&mut self.modal, "Enter a secret name and value.".into());
                    return Task::none();
                }
                if f.name.trim().chars().next().map(|c| c.is_ascii_digit()).unwrap_or(true) || !f.name.trim().chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    set_modal_error(&mut self.modal, "Secret names may contain only letters, numbers and underscores, and cannot start with a number.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage secrets.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        let name = f.name.trim().to_string();
                        // The plaintext value is sealed with the repository public key and never logged.
                        gh.put_actions_secret(&f.owner, &f.repo, &name, &f.value).await.map(|_| format!("Secret {name} saved.")).map_err(|e| e.user_message())
                    },
                    |r| Message::Modal(ModalMsg::AdminDone(r)),
                )
            }
            // ---------- Actions variable ----------
            ModalMsg::VariableName(v) => {
                if let Some(Modal::Variable(f)) = self.modal.as_mut() {
                    f.name = v;
                }
                Task::none()
            }
            ModalMsg::VariableValue(v) => {
                if let Some(Modal::Variable(f)) = self.modal.as_mut() {
                    f.value = v;
                }
                Task::none()
            }
            ModalMsg::VariableSubmit => {
                let Some(Modal::Variable(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.name.trim().is_empty() {
                    set_modal_error(&mut self.modal, "Enter a variable name.".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    set_modal_error(&mut self.modal, "Sign in to manage variables.".into());
                    return Task::none();
                };
                set_modal_busy(&mut self.modal, true);
                Task::perform(
                    async move {
                        let name = f.name.trim().to_string();
                        if f.editing {
                            gh.update_actions_variable(&f.owner, &f.repo, &name, &f.value).await.map(|_| format!("Variable {name} updated.")).map_err(|e| e.user_message())
                        } else {
                            gh.create_actions_variable(&f.owner, &f.repo, &name, &f.value).await.map(|_| format!("Variable {name} created.")).map_err(|e| e.user_message())
                        }
                    },
                    |r| Message::Modal(ModalMsg::AdminDone(r)),
                )
            }
            // ---------- Generic prompt ----------
            ModalMsg::PromptValue(v) => {
                if let Some(Modal::Prompt(f)) = self.modal.as_mut() {
                    f.value = v;
                }
                Task::none()
            }
            ModalMsg::PromptSubmit => {
                let Some(Modal::Prompt(f)) = self.modal.clone() else {
                    return Task::none();
                };
                if f.busy {
                    return Task::none();
                }
                let value = f.value.trim().to_string();
                if value.is_empty() {
                    set_modal_error(&mut self.modal, "This field is required.".into());
                    return Task::none();
                }
                set_modal_busy(&mut self.modal, true);
                match f.action.clone() {
                    PromptAction::TransferRepo { owner, repo } => {
                        let Some(gh) = self.api_client() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Sign in to transfer repositories.".into());
                            return Task::none();
                        };
                        let (new_owner, new_name) = match value.split_once('/') {
                            Some((o, n)) => (o.trim().to_string(), Some(n.trim().to_string())),
                            None => (value.clone(), None),
                        };
                        let target_name = new_name.clone().unwrap_or_else(|| repo.clone());
                        let old_repo = repo.clone();
                        Task::perform(
                            async move {
                                gh.transfer_repo(&owner, &repo, &new_owner, new_name.as_deref()).await.map_err(|e| e.user_message())?;
                                Ok::<String, String>(format!("Transfer of {owner}/{old_repo} to {new_owner} requested. GitHub sends the new owner a confirmation."))
                            },
                            move |result| {
                                Message::Modal(ModalMsg::PromptDone {
                                    result,
                                    target_repo: None,
                                    target_local: None,
                                    refresh_local: false,
                                })
                            },
                        )
                    }
                    PromptAction::NewRemote => {
                        let Some(cur) = self.local.current.clone() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Open a local repository first.".into());
                            return Task::none();
                        };
                        let mut parts = value.split_whitespace();
                        let name = parts.next().unwrap_or("").to_string();
                        let url = parts.collect::<Vec<_>>().join(" ");
                        if name.is_empty() || url.is_empty() {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Enter: name URL (for example: upstream https://github.com/owner/repo.git)".into());
                            return Task::none();
                        }
                        let p = cur.path.clone();
                        Task::perform(
                            crate::update::run_blocking(move || crate::git::Git::new(&p).add_remote(&name, &url).map(|_| format!("Remote {name} added.")).map_err(|e| e.to_string())),
                            |r| Message::Modal(ModalMsg::PromptDone { result: r.and_then(|x| x), target_repo: None, target_local: None, refresh_local: true }),
                        )
                    }
                    PromptAction::EditRemote { name } => {
                        let Some(cur) = self.local.current.clone() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Open a local repository first.".into());
                            return Task::none();
                        };
                        let p = cur.path.clone();
                        let remote_name = name.clone();
                        Task::perform(
                            crate::update::run_blocking(move || {
                                crate::git::Git::new(&p)
                                    .set_remote_url(&remote_name, &value)
                                    .map(|_| format!("Remote {remote_name} updated."))
                                    .map_err(|e| e.to_string())
                            }),
                            |r| Message::Modal(ModalMsg::PromptDone { result: r.and_then(|x| x), target_repo: None, target_local: None, refresh_local: true }),
                        )
                    }
                    PromptAction::NewTag => {
                        let Some(cur) = self.local.current.clone() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Open a local repository first.".into());
                            return Task::none();
                        };
                        let p = cur.path.clone();
                        Task::perform(
                            crate::update::run_blocking(move || crate::git::Git::new(&p).create_tag(&value, None, None).map(|_| format!("Tag {value} created.")).map_err(|e| e.to_string())),
                            |r| Message::Modal(ModalMsg::PromptDone { result: r.and_then(|x| x), target_repo: None, target_local: None, refresh_local: true }),
                        )
                    }
                    PromptAction::NewRemoteFile { owner, repo, branch } => {
                        let Some(gh) = self.api_client() else {
                            set_modal_busy(&mut self.modal, false);
                            set_modal_error(&mut self.modal, "Sign in to create files on GitHub.".into());
                            return Task::none();
                        };
                        let path = value.clone();
                        let (o, r) = (owner.clone(), repo.clone());
                        let (oc, rc) = (owner.clone(), repo.clone());
                        Task::perform(
                            async move {
                                let br = if branch.trim().is_empty() { None } else { Some(branch.as_str()) };
                                gh.put_file(&o, &r, &path, &format!("Create {path}"), b"", None, br).await.map_err(|e| e.user_message())?;
                                Ok::<String, String>(format!("Created {path}. Open it from the repository file list to edit it."))
                            },
                            move |result| Message::Modal(ModalMsg::PromptDone { result, target_repo: Some((oc.clone(), rc.clone())), target_local: None, refresh_local: false }),
                        )
                    }
                    PromptAction::InitRepo => {
                        let pb = std::path::PathBuf::from(&value);
                        let branch = self.settings.default_branch.clone();
                        let pb2 = pb.clone();
                        Task::perform(
                            crate::update::run_blocking(move || {
                                std::fs::create_dir_all(&pb2).map_err(|e| format!("Could not create {}: {e}", pb2.display()))?;
                                crate::git::init(&pb2, &branch).map(|_| format!("Initialized repository in {}.", pb2.display())).map_err(|e| e.to_string())
                            }),
                            move |r| Message::Modal(ModalMsg::PromptDone { result: r.and_then(|x| x), target_repo: None, target_local: Some(pb.to_string_lossy().into_owned()), refresh_local: false }),
                        )
                    }
                }
            }
            ModalMsg::PromptDone { result, target_repo, target_local, refresh_local } => match result {
                Ok(msg) => {
                    self.close_modal_animated();
                    self.toast_success(msg);
                    if let Some(path) = target_local {
                        return self.open_local_repo(std::path::PathBuf::from(path), true);
                    }
                    if let Some((o, n)) = target_repo {
                        return self.open_remote_repo(&o, &n);
                    }
                    if refresh_local {
                        return self.local_refresh();
                    }
                    Task::none()
                }
                Err(e) => {
                    set_modal_busy(&mut self.modal, false);
                    set_modal_error(&mut self.modal, e);
                    Task::none()
                }
            },
            // ---------- Generic remote admin completion ----------
            ModalMsg::AdminDone(result) => match result {
                Ok(msg) => {
                    let was_modal = self.modal.is_some();
                    self.close_modal_animated();
                    self.toast_success(msg);
                    if was_modal {
                        let mut tasks = vec![];
                        if self.remote.repo.ready().is_some() {
                            let tab = self.remote.tab;
                            tasks.push(self.update_remote(RemoteMsg::OpenTab(tab)));
                        }
                        if self.issue_view.is_some() {
                            tasks.push(self.update_issue(IssueMsg::Refresh));
                        }
                        return Task::batch(tasks);
                    }
                    Task::none()
                }
                Err(e) => {
                    if self.modal.is_some() {
                        set_modal_busy(&mut self.modal, false);
                        set_modal_error(&mut self.modal, e);
                    } else {
                        self.toast_error(e);
                    }
                    Task::none()
                }
            },
        }
    }

    /// Submits the currently open form modal (Ctrl+Enter).
    fn modal_submit(&mut self) -> Task<Message> {
        match self.modal.clone() {
            Some(Modal::CreateRepo(_)) => self.update_modal(ModalMsg::CreateRepoSubmit),
            Some(Modal::NewIssue(_)) => self.update_modal(ModalMsg::IssueSubmit),
            Some(Modal::NewPull(_)) => self.update_modal(ModalMsg::PullSubmit),
            Some(Modal::Clone(_)) => self.update_modal(ModalMsg::CloneSubmit),
            Some(Modal::Branch(_)) => self.update_modal(ModalMsg::BranchSubmit),
            Some(Modal::Workspace(_)) => self.update_modal(ModalMsg::WorkspaceSubmit),
            Some(Modal::Release(_)) => self.update_modal(ModalMsg::ReleaseSubmit),
            Some(Modal::Label(_)) => self.update_modal(ModalMsg::LabelSubmit),
            Some(Modal::Milestone(_)) => self.update_modal(ModalMsg::MilestoneSubmit),
            Some(Modal::Gist(_)) => self.update_modal(ModalMsg::GistSubmit),
            Some(Modal::Webhook(_)) => self.update_modal(ModalMsg::WebhookSubmit),
            Some(Modal::DeployKey(_)) => self.update_modal(ModalMsg::DeployKeySubmit),
            Some(Modal::Secret(_)) => self.update_modal(ModalMsg::SecretSubmit),
            Some(Modal::Variable(_)) => self.update_modal(ModalMsg::VariableSubmit),
            Some(Modal::Prompt(_)) => self.update_modal(ModalMsg::PromptSubmit),
            _ => Task::none(),
        }
    }

    // =====================================================================
    // Pending actions (after confirmation)
    // =====================================================================

    pub(crate) fn execute_pending(&mut self, action: PendingAction) -> Task<Message> {
        match action {
            PendingAction::InstallUpdate => self.download_update_task(),
            PendingAction::UndoLastCommit => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                crate::update::local::git_task(
                    cur.path,
                    move |g| g.undo_last_commit().map_err(|e| e.to_string()),
                    |r| Message::Local(LocalMsg::OpDone { label: "Undo last commit".into(), result: r, reload: true }),
                )
            }
            PendingAction::LeaveEditor { route } => {
                self.editor.bypass_leave_guard = true;
                let task = self.navigate(route);
                self.editor.bypass_leave_guard = false;
                task
            }
            PendingAction::CloseApp => {
                if let Some(id) = self.window_id {
                    self.editor.bypass_leave_guard = true;
                    iced::window::close(id)
                } else {
                    Task::none()
                }
            }
            PendingAction::DeleteRepo { owner, repo } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (o, r) = (owner.clone(), repo.clone());
                Task::perform(
                    async move { gh.delete_repo(&o, &r).await.map(|_| format!("Deleted {o}/{r}.")).map_err(|e| e.user_message()) },
                    move |result| Message::Modal(ModalMsg::AdminDone(result)),
                )
            }
            PendingAction::ArchiveRepo { owner, repo, archived } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (o, r) = (owner.clone(), repo.clone());
                Task::perform(
                    async move { gh.archive_repo(&o, &r, archived).await.map(|_| if archived { "Repository archived." } else { "Repository unarchived." }.to_string()).map_err(|e| e.user_message()) },
                    |result| Message::Modal(ModalMsg::AdminDone(result)),
                )
            }
            PendingAction::DeleteRelease { owner, repo, id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(
                    async move { gh.delete_release(&owner, &repo, id).await.map(|_| "Release deleted.".to_string()).map_err(|e| e.user_message()) },
                    |result| Message::Modal(ModalMsg::AdminDone(result)),
                )
            }
            PendingAction::DeleteRemoteBranch { owner, repo, name } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let n = name.clone();
                Task::perform(
                    async move { gh.delete_branch(&owner, &repo, &n).await.map(|_| format!("Deleted remote branch {n}.")).map_err(|e| e.user_message()) },
                    |result| Message::Modal(ModalMsg::AdminDone(result)),
                )
            }
            PendingAction::DeleteRemoteTag { owner, repo, name } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let n = name.clone();
                Task::perform(
                    async move { gh.delete_tag_ref(&owner, &repo, &n).await.map(|_| format!("Deleted remote tag {n}.")).map_err(|e| e.user_message()) },
                    |result| Message::Modal(ModalMsg::AdminDone(result)),
                )
            }
            PendingAction::DeleteLocalBranch { name, force } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.clone();
                crate::update::local::git_task(cur.path, move |g| g.delete_branch(&n, force).map(|_| format!("Deleted branch {n}.")).map_err(|e| e.to_string()), move |r| Message::Local(LocalMsg::OpDone { label: "Delete branch".into(), result: r, reload: true }))
            }
            PendingAction::DeleteLabel { owner, repo, name } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let n = name.clone();
                Task::perform(
                    async move { gh.delete_label(&owner, &repo, &n).await.map(|_| format!("Label \"{n}\" deleted.")).map_err(|e| e.user_message()) },
                    |result| Message::Modal(ModalMsg::AdminDone(result)),
                )
            }
            PendingAction::DeleteMilestone { owner, repo, number } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(
                    async move { gh.delete_milestone(&owner, &repo, number).await.map(|_| "Milestone deleted.".to_string()).map_err(|e| e.user_message()) },
                    |result| Message::Modal(ModalMsg::AdminDone(result)),
                )
            }
            PendingAction::DeleteGist { id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(async move { gh.delete_gist(&id).await.map(|_| "Gist deleted.".to_string()).map_err(|e| e.user_message()) }, |r| Message::Social(SocialMsg::GistDeleted(r)))
            }
            PendingAction::DeleteWebhook { owner, repo, id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(async move { gh.delete_webhook(&owner, &repo, id).await.map(|_| "Webhook deleted.".to_string()).map_err(|e| e.user_message()) }, |result| Message::Modal(ModalMsg::AdminDone(result)))
            }
            PendingAction::DeleteDeployKey { owner, repo, id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(async move { gh.delete_deploy_key(&owner, &repo, id).await.map(|_| "Deploy key deleted.".to_string()).map_err(|e| e.user_message()) }, |result| Message::Modal(ModalMsg::AdminDone(result)))
            }
            PendingAction::DeleteSecret { owner, repo, name } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let n = name.clone();
                Task::perform(async move { gh.delete_actions_secret(&owner, &repo, &n).await.map(|_| format!("Secret {n} deleted.")).map_err(|e| e.user_message()) }, |result| Message::Modal(ModalMsg::AdminDone(result)))
            }
            PendingAction::DeleteVariable { owner, repo, name } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let n = name.clone();
                Task::perform(async move { gh.delete_actions_variable(&owner, &repo, &n).await.map(|_| format!("Variable {n} deleted.")).map_err(|e| e.user_message()) }, |result| Message::Modal(ModalMsg::AdminDone(result)))
            }
            PendingAction::DeletePackageVersion { namespace_kind, namespace, package_type, package_name, version_id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        gh.delete_package_version(&namespace_kind, &namespace, &package_type, &package_name, version_id)
                            .await
                            .map(|_| "Package version deleted.".to_string())
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Modal(ModalMsg::AdminDone(r)),
                )
            }
            PendingAction::DeleteCodespace { name } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(async move { gh.delete_codespace(&name).await.map(|_| format!("Codespace {name} deleted.")).map_err(|e| e.user_message()) }, |r| Message::Modal(ModalMsg::AdminDone(r)))
            }
            PendingAction::RemoveCollaborator { owner, repo, login } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let l = login.clone();
                Task::perform(async move { gh.remove_collaborator(&owner, &repo, &l).await.map(|_| format!("Removed {l} from the repository.")).map_err(|e| e.user_message()) }, |result| Message::Modal(ModalMsg::AdminDone(result)))
            }
            PendingAction::DiscardFiles { paths } => self.discard_files(paths),
            PendingAction::RemoveWorkspace { id } => {
                if let Err(e) = self.db.workspace_delete(id) {
                    self.toast_error(e);
                    return Task::none();
                }
                self.workspace.list = self.db.workspaces();
                if self.workspace.active == Some(id) {
                    let next = self.workspace.list.first().map(|w| w.id);
                    self.workspace.active = next;
                    self.settings.active_workspace = next;
                    self.workspace_load_active(next);
                    self.save_settings();
                }
                self.toast_success("Workspace deleted.");
                self.update_workspace(WorkspaceMsg::RefreshStatuses)
            }
            PendingAction::RemoveWorkspaceRepo { workspace_id, path } => {
                if let Err(e) = self.db.workspace_remove_repo(workspace_id, &path) {
                    self.toast_error(e);
                    return Task::none();
                }
                if self.workspace.active == Some(workspace_id) {
                    self.workspace_load_active(Some(workspace_id));
                }
                self.toast_success("Repository removed from workspace.");
                self.update_workspace(WorkspaceMsg::RefreshStatuses)
            }
            PendingAction::RemoveLocalRepo { path } => {
                if let Err(e) = self.db.local_remove(&path) {
                    self.toast_error(e);
                    return Task::none();
                }
                self.local.repo_list = self.db.local_list();
                if self.local.current.as_ref().map(|r| r.path.to_string_lossy() == path.as_str()).unwrap_or(false) {
                    self.local.current = None;
                    self.local.status = Load::Idle;
                    self.local.diff = None;
                }
                self.recompute_resume_repo();
                self.toast_success("Repository removed from Patchwork.");
                Task::none()
            }
            PendingAction::DeleteStash { index } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                crate::update::local::git_task(cur.path, move |g| g.stash_drop(index).map(|_| "Stash dropped.".to_string()).map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::OpDone { label: "Drop stash".into(), result: r, reload: true }))
            }
            PendingAction::DeleteRemote { name } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.clone();
                crate::update::local::git_task(cur.path, move |g| g.remove_remote(&n).map(|_| format!("Remote {n} removed.")).map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::OpDone { label: "Remove remote".into(), result: r, reload: true }))
            }
            PendingAction::DeleteLocalTag { name } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.clone();
                crate::update::local::git_task(cur.path, move |g| g.delete_tag(&n).map(|_| format!("Tag {n} deleted.")).map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::OpDone { label: "Delete tag".into(), result: r, reload: true }))
            }
            PendingAction::Logout { id, login } => self.sign_out(id, &login),
            PendingAction::DeleteComment { owner, repo, comment_id, thread_key } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let key = thread_key.clone().unwrap_or_default();
                Task::perform(
                    async move { gh.delete_issue_comment(&owner, &repo, comment_id).await.map(|_| "Comment deleted.".to_string()).map_err(|e| e.user_message()) },
                    move |message| match message {
                        m if m.is_ok() => Message::Issue(IssueMsg::ActionDone(m)),
                        m => Message::Pull(PullMsg::ActionDone { key: key.clone(), message: m }),
                    },
                )
            }
            PendingAction::DeleteReviewComment { owner, repo, comment_id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let key = self.pull_view.as_ref().map(|pv| pv.key()).unwrap_or_default();
                Task::perform(
                    async move { gh.delete_review_comment(&owner, &repo, comment_id).await.map(|_| "Review comment deleted.".to_string()).map_err(|e| e.user_message()) },
                    move |message| Message::Pull(PullMsg::ActionDone { key: key.clone(), message }),
                )
            }
            PendingAction::CancelWorkflowRun { owner, repo, run_id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(async move { gh.cancel_workflow_run(&owner, &repo, run_id).await.map(|_| "Cancellation requested.".to_string()).map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::ActionDone(r)))
            }
            PendingAction::ClosePull { owner, repo, number } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let key = self.pull_view.as_ref().map(|pv| pv.key()).unwrap_or_default();
                Task::perform(
                    async move { gh.update_pull(&owner, &repo, number, json!({ "state": "closed" })).await.map(|_| "Pull request closed.".to_string()).map_err(|e| e.user_message()) },
                    move |message| Message::Pull(PullMsg::ActionDone { key: key.clone(), message }),
                )
            }
            PendingAction::DeleteRemoteRepoComment { owner, repo, comment_id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(async move { gh.delete_issue_comment(&owner, &repo, comment_id).await.map(|_| "Comment deleted.".to_string()).map_err(|e| e.user_message()) }, |r| Message::Modal(ModalMsg::AdminDone(r)))
            }
            PendingAction::DeleteRemoteFile { owner, repo, path, sha, branch } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let p = path.clone();
                Task::perform(
                    async move {
                        let branch = if branch.trim().is_empty() { None } else { Some(branch.as_str()) };
                        gh.delete_file(&owner, &repo, &p, &format!("Delete {p}"), &sha, branch).await.map(|_| format!("Deleted {p}.")).map_err(|e| e.user_message())
                    },
                    |r| Message::Remote(RemoteMsg::AdminActionDone(r)),
                )
            }
            PendingAction::DeleteRemoteTrackingBranch { name } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.clone();
                crate::update::local::git_task(
                    cur.path,
                    move |g| g.delete_remote_tracking_branch(&n).map(|_| format!("Deleted remote-tracking branch {n}.")).map_err(|e| e.to_string()),
                    |r| Message::Local(LocalMsg::OpDone { label: "Delete remote-tracking branch".into(), result: r, reload: true }),
                )
            }
            PendingAction::DeleteReleaseAsset { owner, repo, asset_id } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        gh.delete_release_asset(&owner, &repo, asset_id)
                            .await
                            .map(|_| "Release asset deleted.".to_string())
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Remote(RemoteMsg::ReleaseAssetActionDone(r)),
                )
            }
            PendingAction::DeleteLocalTemplate { id } => {
                let result = self.db.local_template_delete(id).map(|_| "Custom template deleted.".to_string());
                Task::done(Message::Templates(TemplatesMsg::CustomDeleted(result)))
            }
            PendingAction::ClearGitHistory => {
                let result = self.db.git_history_clear();
                Task::done(Message::GitHistory(GitHistoryMsg::Cleared(result)))
            }
            PendingAction::DisconnectCloudflare { id, label } => {
                let row = self.db.cloudflare_credentials().into_iter().find(|c| c.id == id);
                let Some(row) = row else {
                    self.toast_error("The selected Cloudflare connection no longer exists.");
                    return Task::none();
                };
                let token_ref = row.token_ref.clone();
                let db = self.db.clone();
                self.cloudflare.busy = true;
                Task::perform(
                    async move {
                        crate::update::run_blocking(move || {
                            crate::cloudflare::delete_token(&token_ref)?;
                            db.cloudflare_credential_remove(id)?;
                            Ok::<(), String>(())
                        })
                        .await??;
                        Ok::<String, String>(format!("Disconnected {label}."))
                    },
                    move |r| {
                        Message::Cloudflare(CloudflareMsg::Disconnected(match r {
                            Ok(msg) => Ok((id, msg)),
                            Err(e) => Err(e),
                        }))
                    },
                )
            }
            PendingAction::DeleteDnsRecord { zone_id, record_id, name } => {
                let Some(client) = self.cloudflare.client.clone() else {
                    self.toast_error("Connect a Cloudflare account first.");
                    return Task::none();
                };
                self.cloudflare.busy = true;
                Task::perform(
                    async move {
                        client
                            .delete_dns_record(&zone_id, &record_id)
                            .await
                            .map(|_| format!("Deleted DNS record {name}."))
                            .map_err(cf_err_msg)
                    },
                    |r| Message::Cloudflare(CloudflareMsg::ActionDone(r)),
                )
            }
            PendingAction::DeleteDnsRecords { zone_id, record_ids } => {
                let Some(client) = self.cloudflare.client.clone() else {
                    self.toast_error("Connect a Cloudflare account first.");
                    return Task::none();
                };
                let count = record_ids.len();
                self.cloudflare.busy = true;
                Task::perform(
                    async move {
                        client
                            .batch_dns_records(&zone_id, &record_ids, &[], &[])
                            .await
                            .map(|_| format!("Deleted {count} DNS record{}.", if count == 1 { "" } else { "s" }))
                            .map_err(cf_err_msg)
                    },
                    |r| Message::Cloudflare(CloudflareMsg::ActionDone(r)),
                )
            }
            PendingAction::RollbackCloudflarePagesDeployment { account_id, project, deployment_id } => {
                let Some(client) = self.cloudflare.client.clone() else {
                    self.toast_error("Connect a Cloudflare account first.");
                    return Task::none();
                };
                let short: String = deployment_id.chars().take(12).collect();
                self.cloudflare.busy = true;
                Task::perform(
                    async move {
                        client
                            .rollback_pages_deployment(&account_id, &project, &deployment_id)
                            .await
                            .map(|_| format!("Rolled back {project} to deployment #{short}."))
                            .map_err(cf_err_msg)
                    },
                    |r| Message::Cloudflare(CloudflareMsg::ActionDone(r)),
                )
            }
            PendingAction::DeleteCloudflareWorker { account_id, name } => {
                let Some(client) = self.cloudflare.client.clone() else {
                    self.toast_error("Connect a Cloudflare account first.");
                    return Task::none();
                };
                self.cloudflare.busy = true;
                Task::perform(
                    async move {
                        client
                            .delete_worker(&account_id, &name)
                            .await
                            .map(|_| format!("Deleted Worker {name}."))
                            .map_err(cf_err_msg)
                    },
                    |r| Message::Cloudflare(CloudflareMsg::ActionDone(r)),
                )
            }
            PendingAction::DeleteCloudflarePagesProject { account_id, name } => {
                let Some(client) = self.cloudflare.client.clone() else {
                    self.toast_error("Connect a Cloudflare account first.");
                    return Task::none();
                };
                self.cloudflare.busy = true;
                Task::perform(
                    async move {
                        client
                            .delete_pages_project(&account_id, &name)
                            .await
                            .map(|_| format!("Deleted Pages project {name}."))
                            .map_err(cf_err_msg)
                    },
                    |r| Message::Cloudflare(CloudflareMsg::ActionDone(r)),
                )
            }
            PendingAction::DeleteCloudflareTunnel { account_id, tunnel_id, name } => {
                let Some(client) = self.cloudflare.client.clone() else {
                    self.toast_error("Connect a Cloudflare account first.");
                    return Task::none();
                };
                self.cloudflare.busy = true;
                Task::perform(
                    async move {
                        client
                            .delete_tunnel(&account_id, &tunnel_id)
                            .await
                            .map(|_| format!("Deleted tunnel {name}."))
                            .map_err(cf_err_msg)
                    },
                    |r| Message::Cloudflare(CloudflareMsg::ActionDone(r)),
                )
            }
            PendingAction::ForcePush => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                crate::update::local::git_task(cur.path, move |g| g.push(true, true, false).map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::SyncDone { label: "Force push".into(), result: r }))
            }
            PendingAction::CloseEditorFile { id } => {
                self.editor.files.retain(|f| f.id != id);
                if self.editor.active == Some(id) {
                    self.editor.active = self.editor.files.last().map(|f| f.id);
                    self.recompute_find();
                }
                Task::none()
            }
        }
    }

    // =====================================================================
    // Settings
    // =====================================================================

    /// Applies a new GitHub folder. The Templates parent folder follows it while it is
    /// empty or still used the old folder, so a custom Templates destination is kept.
    fn apply_github_folder(&mut self, path: String) {
        if self.settings.clone_dir == path {
            return;
        }
        let previous = self.settings.clone_dir.clone();
        if self.templates.local_dest.trim().is_empty() || self.templates.local_dest == previous {
            self.templates.local_dest = path.clone();
        }
        self.settings.clone_dir = path;
        self.save_settings();
    }

    pub(crate) fn update_settings(&mut self, msg: SettingsMsg) -> Task<Message> {
        match msg {
            SettingsMsg::SetSection(s) => {
                self.settings_ui.section = s;
                self.settings_ui.capture_action = None;
                self.settings_ui.capture_error = None;
                if matches!(s, SettingsSection::Git) {
                    self.settings_ui.clone_dir_input = self.settings.clone_dir.clone();
                }
                Task::none()
            }
            SettingsMsg::SetTheme(t) => {
                self.settings.theme = t;
                self.apply_theme();
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetAccent(a) => {
                self.settings.accent = a;
                self.apply_theme();
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetSidebarVisible(b) => {
                self.sidebar_visible = b;
                self.settings.sidebar_visible = b;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetSidebarWidth(w) => {
                self.settings.sidebar_width = w.clamp(180.0, 420.0);
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetEditorFontSize(f) => {
                self.settings.editor_font_size = f.clamp(10.0, 28.0);
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetEditorTabSize(n) => {
                self.settings.editor_tab_size = n.clamp(1, 8);
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetEditorWordWrap(b) => {
                self.settings.editor_word_wrap = b;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetEditorLineNumbers(b) => {
                self.settings.editor_show_line_numbers = b;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetTerminalFontSize(f) => {
                self.settings.terminal_font_size = f.clamp(9.0, 26.0);
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetTerminalShell(shell) => {
                self.settings.terminal_shell = shell.clone();
                self.terminals.preferred_shell = shell;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetGitIdentityName(v) => {
                self.settings.git_identity_name = v;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetGitIdentityEmail(v) => {
                self.settings.git_identity_email = v;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::CloneDirInput(v) => {
                // Keep typing in a draft so the field can be cleared; save every non-empty path.
                self.settings_ui.clone_dir_input = v;
                if let Some(path) = crate::config::normalize_folder_path(&self.settings_ui.clone_dir_input) {
                    self.apply_github_folder(path);
                }
                Task::none()
            }
            SettingsMsg::SetCloneDir(s) => {
                // Enter, Browse and Use default folder commit the value.
                if let Some(path) = crate::config::normalize_folder_path(&s) {
                    self.apply_github_folder(path.clone());
                    self.settings_ui.clone_dir_input = path;
                }
                Task::none()
            }
            SettingsMsg::BrowseCloneDir => {
                let start = self.settings.clone_dir.clone();
                Task::perform(
                    crate::update::run_blocking(move || {
                        let mut d = rfd::FileDialog::new().set_title("GitHub folder");
                        if std::path::Path::new(&start).is_dir() {
                            d = d.set_directory(&start);
                        }
                        d.pick_folder().map(|p| p.to_string_lossy().into_owned())
                    }),
                    |r| match r {
                        Ok(Some(path)) => Message::SettingsUi(SettingsMsg::SetCloneDir(path)),
                        _ => Message::SettingsUi(SettingsMsg::DismissAccountError),
                    },
                )
            }
            SettingsMsg::SetDefaultBranch(s) => {
                if !s.trim().is_empty() {
                    self.settings.default_branch = s.trim().to_string();
                    self.save_settings();
                }
                Task::none()
            }
            SettingsMsg::SetPullStrategy(p) => {
                self.settings.pull_strategy = p;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetMergeMethod(m) => {
                self.settings.merge_method = m;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetConfirmDiscard(b) => {
                self.settings.confirm_discard = b;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetExternalEditor(s) => {
                self.settings.external_editor = s.trim().to_string();
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetNotificationsEnabled(b) => {
                self.settings.notifications_enabled = b;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetNotificationPoll(secs) => {
                self.settings.notification_poll_secs = secs.clamp(30, 3600);
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetAutoFetch(minutes) => {
                self.settings.auto_fetch_minutes = minutes.min(240);
                self.last_auto_fetch = std::time::Instant::now();
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetRestoreWorkspace(b) => {
                self.settings.restore_workspace = b;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetRestoreRoute(b) => {
                self.settings.restore_route = b;
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetOauthClientId(s) => {
                self.settings.oauth_client_id = s.trim().to_string();
                self.login.client_id_input = self.settings.oauth_client_id.clone();
                self.save_settings();
                Task::none()
            }
            SettingsMsg::SetUpdateRepo(s) => {
                self.settings.update_repo = s.trim().to_string();
                self.save_settings();
                Task::none()
            }
            SettingsMsg::StartCapture(action) => {
                self.settings_ui.capture_action = Some(action);
                self.settings_ui.capture_error = None;
                Task::none()
            }
            SettingsMsg::CancelCapture => {
                self.settings_ui.capture_action = None;
                self.settings_ui.capture_error = None;
                Task::none()
            }
            SettingsMsg::ResetShortcut(action) => {
                if let Some((_, def)) = DEFAULT_SHORTCUTS.iter().find(|(a, _)| *a == action) {
                    self.settings.shortcuts.insert(action.clone(), def.to_string());
                    self.save_settings();
                    self.toast_success(format!("{} reset to {def}.", shortcut_description(&action)));
                }
                Task::none()
            }
            SettingsMsg::ClearHttpCache => {
                let db = self.db.clone();
                Task::perform(
                    crate::update::run_blocking(move || {
                        let before = db.cache_len();
                        db.cache_clear()?;
                        Ok::<usize, String>(before)
                    }),
                    |r| Message::SettingsUi(SettingsMsg::CacheCleared(r.and_then(|x| x))),
                )
            }
            SettingsMsg::CacheCleared(result) => {
                self.settings_ui.cache_size = self.db.cache_len();
                match result {
                    Ok(n) => {
                        self.toast_success(format!("Cleared {n} cached API response(s)."));
                    }
                    Err(e) => self.toast_error(e),
                }
                Task::none()
            }
            SettingsMsg::CheckUpdates => self.check_updates_task(),
            SettingsMsg::InstallUpdate => {
                if self.update.installing || self.update.downloading {
                    return Task::none();
                }
                if self.update.downloaded_path.is_some() {
                    return self.install_downloaded_update();
                }
                if let Some(Ok(Some(info))) = &self.update.result {
                    if info.asset_url.is_some() && info.asset_name.is_some() {
                        let version = info.version.clone();
                        self.confirm(
                            &format!("Install Patchwork {version}?"),
                            "Patchwork closes, installs the update in place and starts again in the new version. Save your work before you continue.",
                            "Update and restart",
                            false,
                            PendingAction::InstallUpdate,
                        );
                        return Task::none();
                    }
                }
                self.toast(BadgeKind::Warning, "Check for updates first.");
                Task::none()
            }
            SettingsMsg::OpenReleasePage => {
                if let Some(Ok(Some(info))) = &self.update.result {
                    if let Err(e) = crate::util::open_url(&info.html_url) {
                        self.toast_error(format!("Could not open the browser: {e}"));
                    }
                } else {
                    self.toast(BadgeKind::Info, "Check for updates first.");
                }
                Task::none()
            }
            SettingsMsg::Logout(id) => {
                if let Some(acc) = self.accounts.iter().find(|a| a.id == id) {
                    let login = acc.login.clone();
                    self.confirm(&format!("Sign out of @{login}?"), "The saved token for this account is removed from Windows Credential Manager.", "Sign out", true, PendingAction::Logout { id, login });
                }
                Task::none()
            }
            SettingsMsg::SwitchAccount(id) => self.switch_account(id),
            SettingsMsg::DismissAccountError => {
                self.settings_ui.account_error = None;
                Task::none()
            }
            SettingsMsg::ScopesRefreshed { id, login, name, avatar_url, scopes } => {
                if let Some(acc) = self.accounts.iter_mut().find(|a| a.id == id) {
                    acc.login = login.clone();
                    acc.name = name;
                    acc.avatar_url = avatar_url;
                    acc.scopes = scopes.clone();
                    let acc_clone = acc.clone();
                    if let Err(e) = self.db.upsert_account(&acc_clone) {
                        self.settings_ui.account_error = Some(e);
                    }
                    if self.active_account.as_ref().map(|a| a.id) == Some(id) {
                        self.active_account = Some(acc_clone);
                    }
                    let pretty = if scopes.trim().is_empty() { "no scopes reported (fine-grained tokens do not list scopes)".to_string() } else { scopes.replace(',', ", ") };
                    self.toast_success(format!("Permissions for @{login}: {pretty}"));
                }
                Task::none()
            }
            SettingsMsg::AccountError(e) => {
                self.settings_ui.account_error = Some(e);
                Task::none()
            }
            SettingsMsg::CopyDiagnostics => self.handle_command(CommandId::CopyDiagnostics),
            SettingsMsg::OpenLicense => {
                self.open_virtual_text("LICENSE (AGPL-3.0)", include_str!("../../LICENSE").to_string());
                Task::none()
            }
            SettingsMsg::OpenDocs => {
                for candidate in ["docs/USER_GUIDE.md", "docs/README.md", "README.md"] {
                    let p = std::path::Path::new(candidate);
                    if p.is_file() {
                        return self.update_editor(EditorMsg::OpenLocalPath(p.to_path_buf()));
                    }
                }
                // Try next to the executable.
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(dir) = exe.parent() {
                        let p = dir.join("docs").join("USER_GUIDE.md");
                        if p.is_file() {
                            return self.update_editor(EditorMsg::OpenLocalPath(p));
                        }
                    }
                }
                self.toast(BadgeKind::Info, "Documentation is in the docs folder of the Patchwork repository.");
                Task::none()
            }
        }
    }

    /// Opens in-memory text (for example the bundled license) in the editor without touching disk.
    pub(crate) fn open_virtual_text(&mut self, title: &str, text: String) {
        let id = self.editor.next_id;
        self.editor.next_id += 1;
        let content = iced::widget::text_editor::Content::with_text(&text);
        self.editor.files.push(OpenFile {
            id,
            title: title.to_string(),
            path: None,
            remote: None,
            content,
            saved_text: text.clone(),
            syntax_hint: "LICENSE.txt".into(),
            loading: false,
            error: None,
        });
        self.editor.active = Some(id);
        self.editor.status = Some(("Viewing bundled file".into(), std::time::Instant::now()));
    }
}

fn is_date_like(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10 && b[0..4].iter().all(|c| c.is_ascii_digit()) && b[4] == b'-' && b[5..7].iter().all(|c| c.is_ascii_digit()) && b[7] == b'-' && b[8..10].iter().all(|c| c.is_ascii_digit())
}

/// Accepts a full URL, an SSH URL or the shorthand `owner/name`.
pub(crate) fn normalize_clone_url(input: &str) -> String {
    let s = input.trim();
    if s.contains("://") || (s.contains('@') && s.contains(':')) {
        return s.to_string();
    }
    let s = s.trim_matches('/');
    let mut parts = s.split('/');
    if let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) {
        if !owner.is_empty() && !name.is_empty() {
            return format!("https://github.com/{owner}/{}.git", name.trim_end_matches(".git"));
        }
    }
    s.to_string()
}

// Keep unused import warning away for type-only usage above.
#[allow(dead_code)]
fn _types(_r: Option<Repo>, _p: Option<PullRequest>) {}

//! Update handlers: local Git (changes, branches, stashes, remotes, identity), commit history
//! graph, comparison view and workspaces.

use crate::app::App;
use crate::config::PullStrategy;
use crate::git::{CommitNode, Git, PullStrategyKind, SyncOutcome};
use crate::message::Message;
use crate::state::*;
use iced::Task;
use std::collections::HashMap;
use std::path::PathBuf;

/// Runs a fallible Git operation on the blocking pool.
pub(crate) fn git_task<T, F, C>(path: PathBuf, f: F, c: C) -> Task<Message>
where
    T: Send + 'static,
    F: FnOnce(Git) -> Result<T, String> + Send + 'static,
    C: FnOnce(Result<T, String>) -> Message + Send + 'static,
{
    Task::perform(
        async move {
            let r = crate::update::run_blocking(move || f(Git::new(path))).await.and_then(|x| x);
            c(r)
        },
        |m| m,
    )
}

fn op_done(label: &'static str, result: Result<String, String>, reload: bool) -> Message {
    Message::Local(LocalMsg::OpDone { label: label.to_string(), result, reload })
}

fn outcome_to_result(label: &'static str, outcome: SyncOutcome) -> Message {
    Message::Local(LocalMsg::SyncDone { label: label.to_string(), result: Ok(outcome) })
}

fn sync_ok(label: &'static str, outcome: SyncOutcome) -> Message {
    Message::Local(LocalMsg::SyncDone { label: label.to_string(), result: Ok(outcome) })
}

/// Records a completed/failed local Git operation in the redacted command history.
fn record_history_result(app: &App, command: &str, result: &Result<String, String>) {
    if let Some(cur) = &app.local.current {
        let (success, output) = match result {
            Ok(msg) => (true, msg.as_str()),
            Err(e) => (false, e.as_str()),
        };
        let _ = crate::git_history::record_command(&app.db, &cur.path, command, success, output);
    }
}

/// Records a sync-style Git operation in the command history.
fn record_history_sync(app: &App, command: &str, outcome: &SyncOutcome) {
    if let Some(cur) = &app.local.current {
        let _ = crate::git_history::record_sync(&app.db, &cur.path, command, outcome);
    }
}

fn to_kind(strategy: PullStrategy) -> PullStrategyKind {
    match strategy {
        PullStrategy::Merge => PullStrategyKind::Merge,
        PullStrategy::Rebase => PullStrategyKind::Rebase,
        PullStrategy::FastForwardOnly => PullStrategyKind::FastForwardOnly,
    }
}

/// Computes lane positions and parent edges for the commit graph.
pub(crate) fn layout_graph(commits: &[CommitNode]) -> Vec<GraphRow> {
    let mut rows: Vec<GraphRow> = vec![GraphRow::default(); commits.len()];
    let row_of: HashMap<&str, usize> = commits.iter().enumerate().map(|(i, c)| (c.sha.as_str(), i)).collect();
    // Each lane holds the sha of the commit expected next in that lane.
    let mut lanes: Vec<Option<String>> = Vec::new();
    for (i, c) in commits.iter().enumerate() {
        let lane = match lanes.iter().position(|l| l.as_deref() == Some(c.sha.as_str())) {
            Some(l) => l,
            None => match lanes.iter().position(|l| l.is_none()) {
                Some(l) => l,
                None => {
                    lanes.push(None);
                    lanes.len() - 1
                }
            },
        };
        rows[i].lane = lane;
        lanes[lane] = None;
        for parent in &c.parents {
            if lanes.iter().any(|l| l.as_deref() == Some(parent.as_str())) {
                continue;
            }
            let free = lanes.iter().position(|l| l.is_none());
            match free {
                Some(l) => lanes[l] = Some(parent.clone()),
                None => lanes.push(Some(parent.clone())),
            }
        }
    }
    for (i, c) in commits.iter().enumerate() {
        for parent in &c.parents {
            if let Some(&j) = row_of.get(parent.as_str()) {
                let to_lane = rows[j].lane;
                let color_lane = rows[i].lane;
                rows[i].edges.push(GraphEdge { to_row: j, to_lane, color_lane });
            }
        }
    }
    rows
}

/// Registers every Git repository directly inside the GitHub folder (`clone_dir`) without
/// changing the last-opened order of repositories already in the database.
pub(crate) fn register_clone_folder(db: &crate::db::Db, clone_dir: &str) {
    for path in crate::git::repos_in_folder(&PathBuf::from(clone_dir)) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repository".to_string());
        let _ = db.local_register(&path.to_string_lossy(), &name);
    }
}

impl App {
    pub(crate) fn update_local(&mut self, msg: LocalMsg) -> Task<Message> {
        match msg {
            LocalMsg::RefreshList => {
                self.sync_detected_repos();
                Task::none()
            }
            LocalMsg::ShowHome => {
                self.sync_detected_repos();
                self.local.current = None;
                self.local.staged_limit = CHANGES_PAGE_SIZE;
                self.local.unstaged_limit = CHANGES_PAGE_SIZE;
                self.local.conflict_limit = CHANGES_PAGE_SIZE;
                self.local.status = Load::Idle;
                self.local.diff = None;
                self.local.branches = Load::Idle;
                self.local.stashes = Load::Idle;
                self.local.remotes = Load::Idle;
                self.local.tags = Load::Idle;
                self.local.op_result = None;
                self.local.fetch_summary = None;
                self.local.busy = false;
                self.local.last_loaded = None;
                let _ = self.db.set_setting("last_local_repo", "");
                self.recompute_resume_repo();
                Task::none()
            }
            LocalMsg::RepoListLoaded(list) => {
                self.local.repo_list = list;
                self.recompute_resume_repo();
                Task::none()
            }
            LocalMsg::OpenRepo(path) => {
                let p = PathBuf::from(path);
                if !p.is_dir() {
                    self.toast_error(format!("Repository folder not found: {}. Use Locate to reconnect it or remove the entry.", p.display()));
                    self.local.repo_list = self.db.local_list();
                    return Task::none();
                }
                if self.local.current.as_ref().map(|r| &r.path) == Some(&p) {
                    return self.update_local(LocalMsg::Refresh);
                }
                self.open_local_repo(p, true)
            }
            LocalMsg::OpenRepoPath(p) => {
                if !p.is_dir() {
                    self.toast_error(format!("Repository folder not found: {}. Use Locate to reconnect it or remove the entry.", p.display()));
                    self.local.repo_list = self.db.local_list();
                    return Task::none();
                }
                if self.local.current.as_ref().map(|r| &r.path) == Some(&p) {
                    return self.update_local(LocalMsg::Refresh);
                }
                self.open_local_repo(p, true)
            }
            LocalMsg::AddExisting => Task::perform(
                crate::update::run_blocking(move || {
                    let dir = rfd::FileDialog::new().set_title("Add existing Git repository").pick_folder().ok_or_else(|| "No folder selected.".to_string())?;
                    match crate::git::discover(&dir) {
                        Some(root) => Ok(root.to_string_lossy().into_owned()),
                        None => Err(format!("No Git repository found in {} or its parent folders.", dir.display())),
                    }
                }),
                |r| Message::Local(LocalMsg::AddExistingPicked(r.and_then(|x| x))),
            ),
            LocalMsg::AddExistingPicked(result) => match result {
                Ok(path) => self.open_local_repo(PathBuf::from(path), true),
                Err(e) => {
                    self.toast_error(e);
                    Task::none()
                }
            },
            LocalMsg::InitRepo { path, name, branch } => {
                let path_buf = PathBuf::from(path.trim());
                if path.trim().is_empty() {
                    self.toast_error("Enter a folder path.");
                    return Task::none();
                }
                let branch = if branch.trim().is_empty() { self.settings.default_branch.clone() } else { branch.trim().to_string() };
                let _ = name;
                let pb = path_buf.clone();
                Task::perform(
                    crate::update::run_blocking(move || {
                        std::fs::create_dir_all(&pb).map_err(|e| format!("Could not create {}: {e}", pb.display()))?;
                        crate::git::init(&pb, &branch).map(|_| format!("Initialized repository in {}.", pb.display())).map_err(|e| e.to_string())
                    }),
                    move |r| Message::Local(LocalMsg::InitDone { path: path_buf.clone(), result: r.and_then(|x| x) }),
                )
            }
            LocalMsg::InitDone { path, result } => {
                match &result {
                    Ok(msg) => {
                        let _ = crate::git_history::record_command(&self.db, &path, "Init repository", true, msg);
                    }
                    Err(e) => {
                        let _ = crate::git_history::record_command(&self.db, &path, "Init repository", false, e);
                    }
                }
                match result {
                    Ok(msg) => {
                        self.toast_success(msg);
                        self.open_local_repo(path, true)
                    }
                    Err(e) => {
                        self.toast_error(e);
                        Task::none()
                    }
                }
            },
            LocalMsg::CloneDialog { url, name } => {
                self.open_modal(Modal::Clone(CloneForm { url, dest_dir: self.settings.clone_dir.clone(), folder_name: name, ..Default::default() }));
                Task::none()
            }
            LocalMsg::ShowCloneDialog => {
                self.open_modal(Modal::Clone(CloneForm { url: String::new(), dest_dir: self.settings.clone_dir.clone(), ..Default::default() }));
                Task::none()
            }
            LocalMsg::InitDialog => {
                let suggestion = self.settings.clone_dir.clone();
                self.open_modal(Modal::Prompt(PromptForm {
                    title: "Initialize repository".into(),
                    label: format!(
                        "Enter the folder path for the new repository. It is created if missing, and the default branch is {} (change it in Settings).",
                        self.settings.default_branch
                    ),
                    value: suggestion,
                    confirm_label: "Initialize".into(),
                    busy: false,
                    error: None,
                    action: PromptAction::InitRepo,
                }));
                Task::none()
            }
            LocalMsg::NewRemoteDialog => {
                if self.local.current.is_none() {
                    self.toast(BadgeKind::Warning, "Open a local repository first.");
                    return Task::none();
                }
                self.open_modal(Modal::Prompt(PromptForm {
                    title: "Add remote".into(),
                    label: "Enter the remote name and URL, separated by a space (for example: upstream https://github.com/owner/repo.git).".into(),
                    value: String::new(),
                    confirm_label: "Add remote".into(),
                    busy: false,
                    error: None,
                    action: PromptAction::NewRemote,
                }));
                Task::none()
            }
            LocalMsg::EditRemoteDialog { name, url } => {
                if self.local.current.is_none() {
                    self.toast(BadgeKind::Warning, "Open a local repository first.");
                    return Task::none();
                }
                self.open_modal(Modal::Prompt(PromptForm {
                    title: format!("Edit remote {name}"),
                    label: "Enter the new fetch URL for this remote.".into(),
                    value: url,
                    confirm_label: "Save URL".into(),
                    busy: false,
                    error: None,
                    action: PromptAction::EditRemote { name },
                }));
                Task::none()
            }
            LocalMsg::NewTagDialog => {
                if self.local.current.is_none() {
                    self.toast(BadgeKind::Warning, "Open a local repository first.");
                    return Task::none();
                }
                self.open_modal(Modal::Prompt(PromptForm {
                    title: "New tag".into(),
                    label: "Enter a name for the new lightweight tag on the current HEAD commit.".into(),
                    value: String::new(),
                    confirm_label: "Create tag".into(),
                    busy: false,
                    error: None,
                    action: PromptAction::NewTag,
                }));
                Task::none()
            }
            LocalMsg::RemoveRepo(path) => {
                self.confirm("Remove from Patchwork?", "The repository is removed from Patchwork's recent list. Files on disk are not touched.", "Remove", false, PendingAction::RemoveLocalRepo { path });
                Task::none()
            }
            LocalMsg::TogglePin(path) => {
                if let Err(e) = self.db.local_toggle_pin(&path) {
                    self.toast_error(e);
                }
                self.local.repo_list = self.db.local_list();
                Task::none()
            }
            LocalMsg::SetTab(tab) => {
                self.local.tab = tab;
                self.local_load_tab()
            }
            LocalMsg::LoadMoreStaged => {
                self.local.staged_limit = self.local.staged_limit.saturating_add(CHANGES_PAGE_SIZE);
                Task::none()
            }
            LocalMsg::LoadMoreUnstaged => {
                self.local.unstaged_limit = self.local.unstaged_limit.saturating_add(CHANGES_PAGE_SIZE);
                Task::none()
            }
            LocalMsg::LoadMoreConflicts => {
                self.local.conflict_limit = self.local.conflict_limit.saturating_add(CHANGES_PAGE_SIZE);
                Task::none()
            }
            LocalMsg::Refresh => self.local_refresh(),
            LocalMsg::StatusLoaded(result) => {
                self.local.busy = false;
                if result.is_ok() {
                    // Diffs are recomputed on demand; drop stale ones.
                    if self.local.diff.is_some() {
                        self.local.diff = None;
                    }
                }
                self.local.status = Load::from_result(result);
                Task::none()
            }
            LocalMsg::BranchesLoaded(r) => {
                self.local.branches = Load::from_result(r);
                Task::none()
            }
            LocalMsg::StashesLoaded(r) => {
                self.local.stashes = Load::from_result(r);
                Task::none()
            }
            LocalMsg::RemotesLoaded(r) => {
                self.local.remotes = Load::from_result(r);
                Task::none()
            }
            LocalMsg::TagsLoaded(r) => {
                self.local.tags = Load::from_result(r);
                Task::none()
            }
            LocalMsg::IdentityLoaded { local_name, local_email, global_name, global_email } => {
                self.local.identity_local_name = local_name.unwrap_or_default();
                self.local.identity_local_email = local_email.unwrap_or_default();
                self.local.identity_global_name = global_name.unwrap_or_default();
                self.local.identity_global_email = global_email.unwrap_or_default();
                Task::none()
            }
            LocalMsg::SelectFile { path, staged } => {
                let source = if staged { LocalDiffSource::Staged } else { LocalDiffSource::Unstaged };
                self.local.diff = Some(LocalDiffView { source, path: Some(path.clone()), files: Load::Loading, selected: 0 });
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let p = path.clone();
                git_task(cur.path, move |g| if staged { g.diff_staged(Some(&p)) } else { g.diff_unstaged(Some(&p)) }.map_err(|e| e.to_string()), move |r| Message::Local(LocalMsg::DiffLoaded { source, path: Some(path), result: r }))
            }
            LocalMsg::SelectAllDiff { staged } => {
                let source = if staged { LocalDiffSource::Staged } else { LocalDiffSource::Unstaged };
                self.local.diff = Some(LocalDiffView { source, path: None, files: Load::Loading, selected: 0 });
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| if staged { g.diff_staged(None) } else { g.diff_unstaged(None) }.map_err(|e| e.to_string()), move |r| Message::Local(LocalMsg::DiffLoaded { source, path: None, result: r }))
            }
            LocalMsg::DiffLoaded { source, path, result } => {
                if let Some(d) = self.local.diff.as_mut() {
                    if d.source == source && d.path == path {
                        d.files = Load::from_result(result);
                        d.selected = 0;
                    }
                }
                Task::none()
            }
            LocalMsg::SelectDiffFile(i) => {
                if let Some(d) = self.local.diff.as_mut() {
                    d.selected = i;
                }
                Task::none()
            }
            LocalMsg::CloseDiff => {
                self.local.diff = None;
                Task::none()
            }
            LocalMsg::StageFile(path) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| g.stage(&[path]).map(|_| "File staged.".to_string()).map_err(|e| e.to_string()), |r| op_done("Stage file", r, true))
            }
            LocalMsg::UnstageFile(path) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| g.unstage(&[path]).map(|_| "File unstaged.".to_string()).map_err(|e| e.to_string()), |r| op_done("Unstage file", r, true))
            }
            LocalMsg::StageAll => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                if self.local.busy || self.local.committing || self.local.publish_busy {
                    return Task::none();
                }
                let has_conflicts = self.local.status.ready().map(|s| !s.conflicted().is_empty()).unwrap_or(false);
                if has_conflicts {
                    self.toast(BadgeKind::Warning, "Resolve the conflicted files before staging all changes.");
                    return Task::none();
                }
                git_task(cur.path, move |g| g.stage_all().map(|_| "All changes staged.".to_string()).map_err(|e| e.to_string()), |r| op_done("Stage all", r, true))
            }
            LocalMsg::UnstageAll => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| g.unstage_all().map(|_| "All changes unstaged.".to_string()).map_err(|e| e.to_string()), |r| op_done("Unstage all", r, true))
            }
            LocalMsg::DiscardFile(path) => {
                if self.settings.confirm_discard {
                    self.confirm("Discard changes?", &format!("Unstaged changes in {path} are permanently lost. Staged changes are kept. This cannot be undone."), "Discard changes", true, PendingAction::DiscardFiles { paths: vec![path] });
                    Task::none()
                } else {
                    self.discard_files(vec![path])
                }
            }
            LocalMsg::DiscardAll => {
                let Some(status) = self.local.status.ready() else {
                    return Task::none();
                };
                let paths: Vec<String> = status.unstaged().into_iter().map(|f| f.path.clone()).collect();
                if paths.is_empty() {
                    return Task::none();
                }
                if self.settings.confirm_discard {
                    self.confirm("Discard all changes?", &format!("Unstaged changes in {} file(s) are permanently lost. Staged changes are kept. This cannot be undone.", paths.len()), "Discard all changes", true, PendingAction::DiscardFiles { paths });
                    Task::none()
                } else {
                    self.discard_files(paths)
                }
            }
            LocalMsg::CommitSummary(v) => {
                self.local.commit_summary = v;
                Task::none()
            }
            LocalMsg::CommitDescription(v) => {
                self.local.commit_description = v;
                Task::none()
            }
            LocalMsg::AmendToggle(b) => {
                self.local.amend = b;
                Task::none()
            }
            LocalMsg::Commit => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                if self.local.committing {
                    return Task::none();
                }
                let summary = self.local.commit_summary.trim().to_string();
                if summary.is_empty() {
                    self.toast(BadgeKind::Warning, "Write a commit summary first.");
                    return Task::none();
                }
                let staged = self.local.status.ready().map(|s| s.staged().len()).unwrap_or(0);
                if staged == 0 && !self.local.amend {
                    self.toast(BadgeKind::Warning, "Stage at least one change before committing.");
                    return Task::none();
                }
                if staged == 0 && self.local.amend && !self.local.status.ready().map(|s| !s.initial).unwrap_or(false) {
                    self.toast(BadgeKind::Warning, "There is no commit to amend yet.");
                    return Task::none();
                }
                let desc = self.local.commit_description.clone();
                let amend = self.local.amend;
                let id_name = self.settings.git_identity_name.trim().to_string();
                let id_email = self.settings.git_identity_email.trim().to_string();
                let identity = if !id_name.is_empty() && !id_email.is_empty() { Some((id_name, id_email)) } else { None };
                self.local.committing = true;
                git_task(
                    cur.path,
                    move |g| {
                        g.commit_with_identity(&summary, &desc, amend, identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str())))
                            .map_err(|e| e.to_string())
                    },
                    |r| Message::Local(LocalMsg::CommitDone(r)),
                )
            }
            LocalMsg::CommitDone(result) => {
                self.local.committing = false;
                let command = if self.local.amend { "Amend commit" } else { "Commit" };
                let history_result = match &result {
                    Ok(sha) => Ok(format!("Committed {}", short_sha(sha))),
                    Err(e) => Err(e.clone()),
                };
                record_history_result(self, command, &history_result);
                match result {
                    Ok(sha) => {
                        self.local.commit_summary.clear();
                        self.local.commit_description.clear();
                        self.local.amend = false;
                        self.local.op_result = Some(Ok(format!("Committed {}", short_sha(&sha))));
                        self.toast_success(format!("Committed {}.", short_sha(&sha)));
                        self.local_refresh()
                    }
                    Err(e) => {
                        self.local.op_result = Some(Err(e.clone()));
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            LocalMsg::CreateBranch { name, checkout, start_point } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                let label: &'static str = "Create branch";
                git_task(cur.path, move |g| g.create_branch(&name, start_point.as_deref(), checkout).map(|_| if checkout { format!("Created and switched to {name}.") } else { format!("Created branch {name}.") }).map_err(|e| e.to_string()), move |r| op_done(label, r, true))
            }
            LocalMsg::SwitchBranch(name) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.clone();
                git_task(cur.path, move |g| g.switch_branch(&n).map(|_| format!("Switched to {n}.")).map_err(|e| e.to_string()), |r| op_done("Switch branch", r, true))
            }
            LocalMsg::NewBranchDialog => {
                if self.local.current.is_none() {
                    return Task::none();
                }
                self.open_modal(Modal::Branch(BranchForm { mode: BranchFormMode::Create, name: String::new(), checkout: true, busy: false, error: None }));
                Task::none()
            }
            LocalMsg::RenameBranchDialog(old) => {
                if self.local.current.is_none() {
                    return Task::none();
                }
                self.open_modal(Modal::Branch(BranchForm { mode: BranchFormMode::Rename(old.clone()), name: old, checkout: false, busy: false, error: None }));
                Task::none()
            }
            LocalMsg::DeleteBranch { name, force } => {
                self.confirm(
                    &format!("Delete branch {name}?"),
                    if force { "The branch is deleted even if it is not merged. Unmerged commits can be lost." } else { "Git refuses to delete a branch that is not fully merged; use Force delete in that case." },
                    if force { "Force delete" } else { "Delete branch" },
                    true,
                    PendingAction::DeleteLocalBranch { name, force },
                );
                Task::none()
            }
            LocalMsg::MergeBranch(branch) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                if branch.trim().is_empty() {
                    return Task::none();
                }
                let b = branch.trim().to_string();
                let identity = self.saved_git_identity();
                git_task(cur.path, move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    Ok::<SyncOutcome, String>(g.merge_with_identity(&b, id))
                }, move |r| match r {
                    Ok(outcome) => outcome_to_result("Merge branch", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Merge branch".into(), result: Err(e) }),
                })
            }
            LocalMsg::RebaseBranch(branch) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let b = branch.trim().trim_start_matches("refs/heads/").to_string();
                if b.is_empty() || b.starts_with('-') {
                    self.toast(BadgeKind::Warning, "Enter a branch or ref to rebase onto.");
                    return Task::none();
                }
                let identity = self.saved_git_identity();
                git_task(cur.path, move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    Ok::<SyncOutcome, String>(g.rebase_onto_with_identity(&b, id))
                }, move |r| match r {
                    Ok(outcome) => outcome_to_result("Rebase", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Rebase".into(), result: Err(e) }),
                })
            }
            LocalMsg::CherryPickCommit { path, sha } => {
                let sha = sha.trim().to_string();
                if path.trim().is_empty() || sha.is_empty() || sha.starts_with('-') {
                    return Task::none();
                }
                let identity = self.saved_git_identity();
                git_task(PathBuf::from(path), move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    Ok::<SyncOutcome, String>(g.cherry_pick_with_identity(&sha, id))
                }, move |r| match r {
                    Ok(outcome) => outcome_to_result("Cherry-pick", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Cherry-pick".into(), result: Err(e) }),
                })
            }
            LocalMsg::RevertCommit { path, sha } => {
                let sha = sha.trim().to_string();
                if path.trim().is_empty() || sha.is_empty() || sha.starts_with('-') {
                    return Task::none();
                }
                let identity = self.saved_git_identity();
                git_task(PathBuf::from(path), move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    Ok::<SyncOutcome, String>(g.revert_with_identity(&sha, id))
                }, move |r| match r {
                    Ok(outcome) => outcome_to_result("Revert", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Revert".into(), result: Err(e) }),
                })
            }
            LocalMsg::MergeSource(v) => {
                self.local.merge_source = v;
                Task::none()
            }
            LocalMsg::PublishBranch => {
                if self.local.busy || self.local.publish_busy || self.local.committing {
                    return Task::none();
                }
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let Some(status) = self.local.status.ready() else {
                    return Task::none();
                };
                if status.detached || status.branch.is_empty() || status.branch == "HEAD" {
                    self.toast(BadgeKind::Warning, "Cannot publish a detached HEAD. Switch to a branch first.");
                    return Task::none();
                }
                let branch = status.branch.clone();
                self.local.publish_busy = true;
                let push_id = self.begin_chain_push();
                let listener = crate::git::chain_push_broadcast_listener(push_id);
                git_task(cur.path, move |g| g.publish_branch_with_progress(&branch, Some(&listener)).map_err(|e| e.to_string()), |r| op_done("Publish branch", r, true))
            }
            LocalMsg::AbortOperation => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let op = self.local.status.ready().and_then(|s| s.operation);
                git_task(
                    cur.path,
                    move |g| match op {
                        Some(crate::git::InProgress::Rebase) => g.abort_rebase().map(|_| "Rebase aborted.".to_string()),
                        Some(crate::git::InProgress::Merge) => g.abort_merge().map(|_| "Merge aborted.".to_string()),
                        Some(crate::git::InProgress::CherryPick) => g.abort_cherry_pick().map(|_| "Cherry-pick aborted.".to_string()),
                        Some(crate::git::InProgress::Revert) => g.abort_revert().map(|_| "Revert aborted.".to_string()),
                        None => Ok("No Git operation is in progress.".to_string()),
                    }
                    .map_err(|e| e.to_string()),
                    |r| op_done("Abort operation", r, true),
                )
            }
            LocalMsg::ContinueRebase => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let identity = self.saved_git_identity();
                git_task(cur.path, move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    Ok::<SyncOutcome, String>(g.continue_rebase_with_identity(id))
                }, |r| match r {
                    Ok(outcome) => outcome_to_result("Continue rebase", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Continue rebase".into(), result: Err(e) }),
                })
            }
            LocalMsg::ContinueCherryPick => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let identity = self.saved_git_identity();
                git_task(cur.path, move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    Ok::<SyncOutcome, String>(g.continue_cherry_pick_with_identity(id))
                }, |r| match r {
                    Ok(outcome) => outcome_to_result("Continue cherry-pick", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Continue cherry-pick".into(), result: Err(e) }),
                })
            }
            LocalMsg::ContinueRevert => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let identity = self.saved_git_identity();
                git_task(cur.path, move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    Ok::<SyncOutcome, String>(g.continue_revert_with_identity(id))
                }, |r| match r {
                    Ok(outcome) => outcome_to_result("Continue revert", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Continue revert".into(), result: Err(e) }),
                })
            }
            LocalMsg::UndoLastCommit => {
                let Some(cur) = self.local.current.clone() else {
                    self.toast(BadgeKind::Warning, "Open a local repository first.");
                    return Task::none();
                };
                if self.local.busy || self.local.committing || self.local.publish_busy {
                    return Task::none();
                }
                let initial = self.local.status.ready().map(|s| s.initial).unwrap_or(false);
                if initial {
                    self.toast(BadgeKind::Warning, "There is no commit to undo yet.");
                    return Task::none();
                }
                self.confirm(
                    "Undo last commit?",
                    "The last commit is removed from the current branch, but all of its changes stay in your working tree and remain staged. This can be undone with Git until you commit again.",
                    "Undo commit",
                    false,
                    PendingAction::UndoLastCommit,
                );
                let _ = cur;
                Task::none()
            }
            LocalMsg::ContinueMerge => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let identity = self.saved_git_identity();
                git_task(cur.path, move |g| {
                    let id = identity.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
                    g.continue_merge_with_identity(None, id).map(|_| "Merge completed.".to_string()).map_err(|e| e.to_string())
                }, |r| op_done("Continue merge", r, true))
            }
            LocalMsg::ResolveConflict { path, use_theirs } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let msg = if use_theirs { format!("Took the incoming version of {path}. Review and stage it, then continue.") } else { format!("Took your version of {path}. Stage it, then continue.") };
                git_task(cur.path, move |g| g.resolve_conflict(&path, use_theirs).map(|_| msg.clone()).map_err(|e| e.to_string()), |r| op_done("Resolve conflict", r, true))
            }
            LocalMsg::MarkResolved(path) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let p = path.clone();
                git_task(cur.path, move |g| g.mark_resolved(&p).map(|_| format!("Marked {p} as resolved and staged.")).map_err(|e| e.to_string()), |r| op_done("Mark resolved", r, true))
            }
            LocalMsg::Fetch => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| g.fetch(None, true).map_err(|e| e.to_string()), |r| op_done("Fetch", r, true))
            }
            LocalMsg::Pull => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let strategy = to_kind(self.settings.pull_strategy);
                git_task(cur.path, move |g| g.pull(strategy).map_err(|e| e.to_string()), |r| match r {
                    Ok(outcome) => outcome_to_result("Pull", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Pull".into(), result: Err(e) }),
                })
            }
            LocalMsg::Push => {
                if self.local.busy || self.local.publish_busy || self.local.committing {
                    return Task::none();
                }
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let has_upstream = self.local.status.ready().map(|s| s.upstream.is_some()).unwrap_or(true);
                self.local.busy = true;
                let push_id = self.begin_chain_push();
                let listener = crate::git::chain_push_broadcast_listener(push_id);
                git_task(cur.path, move |g| g.push_with_progress(!has_upstream, false, false, Some(&listener)).map_err(|e| e.to_string()), |r| match r {
                    Ok(outcome) => outcome_to_result("Push", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Push".into(), result: Err(e) }),
                })
            }
            LocalMsg::PushForce => {
                if self.local.current.is_none() {
                    return Task::none();
                }
                self.confirm("Force push with lease?", "The remote branch is overwritten only if it still points where your last fetch saw it. Commits pushed by others since then are not overwritten.", "Force push", true, PendingAction::ForcePush);
                Task::none()
            }
            LocalMsg::PushTags => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| g.push(false, false, true).map_err(|e| e.to_string()), |r| match r {
                    Ok(outcome) => outcome_to_result("Push tags", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Push tags".into(), result: Err(e) }),
                })
            }
            LocalMsg::StashPush => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let custom = self.local.stash_message.trim().to_string();
                let include_untracked = self.local.stash_include_untracked;
                let msg = if !custom.is_empty() {
                    custom
                } else {
                    match self.local.status.ready() {
                        Some(s) if s.operation != Some(crate::git::InProgress::Merge) && s.operation != Some(crate::git::InProgress::Rebase) => format!("WIP on {}", s.branch),
                        _ => "WIP".to_string(),
                    }
                };
                self.local.stash_message.clear();
                git_task(
                    cur.path,
                    move |g| {
                        g.stash_push(&msg, include_untracked)
                            .map(|pushed| if pushed { "Changes stashed.".to_string() } else { "Nothing to stash.".to_string() })
                            .map_err(|e| e.to_string())
                    },
                    |r| op_done("Stash changes", r, true),
                )
            }
            LocalMsg::StashPop(i) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| Ok::<SyncOutcome, String>(g.stash_pop_sync(i)), |r| match r {
                    Ok(outcome) => outcome_to_result("Pop stash", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Pop stash".into(), result: Err(e) }),
                })
            }
            LocalMsg::StashApply(i) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                git_task(cur.path, move |g| Ok::<SyncOutcome, String>(g.stash_apply(i)), |r| match r {
                    Ok(outcome) => outcome_to_result("Apply stash", outcome),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Apply stash".into(), result: Err(e) }),
                })
            }
            LocalMsg::StashDrop(i) => {
                self.confirm("Drop stash?", "The stash entry is permanently removed. Any changes in it that are not applied are lost.", "Drop stash", true, PendingAction::DeleteStash { index: i });
                Task::none()
            }
            LocalMsg::StashShow(i) => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                self.local.diff = Some(LocalDiffView { source: LocalDiffSource::Stash(i), path: None, files: Load::Loading, selected: 0 });
                git_task(cur.path, move |g| g.stash_diff(i).map_err(|e| e.to_string()), move |r| Message::Local(LocalMsg::DiffLoaded { source: LocalDiffSource::Stash(i), path: None, result: r }))
            }
            LocalMsg::NewRemote { name, url } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.trim().to_string();
                let u = url.trim().to_string();
                if n.is_empty() || u.is_empty() {
                    self.toast(BadgeKind::Warning, "Remote name and URL are both required.");
                    return Task::none();
                }
                git_task(cur.path, move |g| g.add_remote(&n, &u).map(|_| format!("Remote {n} added.")).map_err(|e| e.to_string()), |r| op_done("Add remote", r, true))
            }
            LocalMsg::RemoveRemote(name) => {
                self.confirm("Remove remote?", &format!("The remote \"{name}\" is removed from this repository's configuration. The server is not affected."), "Remove remote", true, PendingAction::DeleteRemote { name });
                Task::none()
            }
            LocalMsg::SetRemoteUrl { name, url } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.clone();
                let u = url.trim().to_string();
                if u.is_empty() {
                    return Task::none();
                }
                git_task(cur.path, move |g| g.set_remote_url(&n, &u).map(|_| format!("Remote {n} URL updated.")).map_err(|e| e.to_string()), |r| op_done("Set remote URL", r, true))
            }
            LocalMsg::NewTag { name, message } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let n = name.trim().to_string();
                if n.is_empty() {
                    self.toast(BadgeKind::Warning, "Enter a tag name.");
                    return Task::none();
                }
                let msg = if message.trim().is_empty() { None } else { Some(message.trim().to_string()) };
                git_task(cur.path, move |g| g.create_tag(&n, None, msg.as_deref()).map(|_| format!("Tag {n} created.")).map_err(|e| e.to_string()), |r| op_done("Create tag", r, true))
            }
            LocalMsg::DeleteTag(name) => {
                self.confirm("Delete tag?", &format!("The tag \"{name}\" is deleted from this local repository."), "Delete tag", true, PendingAction::DeleteLocalTag { name });
                Task::none()
            }
            LocalMsg::IdentityName(v) => {
                self.local.identity_local_name = v;
                Task::none()
            }
            LocalMsg::IdentityEmail(v) => {
                self.local.identity_local_email = v;
                Task::none()
            }
            LocalMsg::SaveIdentity { global, name, email } => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let (n, e) = (name.trim().to_string(), email.trim().to_string());
                if global {
                    self.settings.git_identity_name = n.clone();
                    self.settings.git_identity_email = e.clone();
                    self.save_settings();
                }
                git_task(
                    cur.path,
                    move |g| {
                        if global {
                            Git::config_set_global("user.name", &n).map_err(|e| e.to_string())?;
                            Git::config_set_global("user.email", &e).map_err(|e| e.to_string())?;
                        } else {
                            g.config_set("user.name", &n, false).map_err(|e| e.to_string())?;
                            g.config_set("user.email", &e, false).map_err(|e| e.to_string())?;
                        }
                        Ok(if global { "Global Git identity saved.".to_string() } else { "Repository Git identity saved.".to_string() })
                    },
                    |r| op_done("Save identity", r, true),
                )
            }
            LocalMsg::OpDone { label, result, reload } => {
                self.end_chain_push();
                self.local.busy = false;
                self.local.committing = false;
                self.local.publish_busy = false;
                record_history_result(self, &label, &result);
                match &result {
                    Ok(msg) => {
                        self.local.op_result = Some(Ok(format!("{label}: {msg}")));
                        self.toast_success(format!("{label}: {msg}"));
                    }
                    Err(e) => {
                        self.local.op_result = Some(Err(format!("{label}: {e}")));
                        self.toast_error(format!("{label} failed: {e}"));
                    }
                }
                if reload {
                    self.local_refresh()
                } else {
                    Task::none()
                }
            }
            LocalMsg::SyncDone { label, result } => {
                self.end_chain_push();
                self.local.busy = false;
                self.local.publish_busy = false;
                match &result {
                    Ok(outcome) => record_history_sync(self, &label, outcome),
                    Err(e) => record_history_result(self, &label, &Err(e.clone())),
                }
                match result {
                    Ok(outcome) => {
                        let msg = outcome.describe();
                        match &outcome {
                            SyncOutcome::Success { .. } => {
                                self.local.op_result = Some(Ok(format!("{label}: {msg}")));
                                self.toast_success(format!("{label}: {}", first_line_short(&msg)));
                            }
                            SyncOutcome::Conflicts { files, .. } => {
                                self.local.op_result = Some(Err(format!("{label}: conflicts in {} file(s): {}", files.len(), files.join(", "))));
                                let stay = matches!(self.route, Route::Stashes | Route::Branches);
                                if !stay {
                                    self.local.tab = LocalTab::Changes;
                                }
                                let where_to = if stay { "Review the conflict, resolve it in Local changes, then continue." } else { "Resolve them in Changes, then continue." };
                                self.toast(BadgeKind::Warning, format!("{label}: conflicts in {}. {where_to}", files.join(", ")));
                            }
                            SyncOutcome::Failed { .. } => {
                                self.local.op_result = Some(Err(format!("{label}: {msg}")));
                                self.toast_error(format!("{label} failed: {}", first_line_short(&msg)));
                            }
                        }
                    }
                    Err(e) => {
                        self.local.op_result = Some(Err(format!("{label}: {e}")));
                        self.toast_error(format!("{label} failed: {e}"));
                    }
                }
                let refresh = self.local_refresh();
                if matches!(self.route, Route::History) {
                    refresh.chain(self.update_history(HistoryMsg::Load))
                } else {
                    refresh
                }
            }
            LocalMsg::BranchFilter(v) => {
                self.local.branch_filter = v;
                Task::none()
            }
            LocalMsg::SwitchRemoteBranch(name) => {
                let Some(cur) = self.local.current.clone() else {
                    self.toast(BadgeKind::Warning, "Open a local repository first.");
                    return Task::none();
                };
                let n = name.trim().to_string();
                if n.is_empty() {
                    return Task::none();
                }
                let label = format!("Switched to {n}.");
                git_task(cur.path, move |g| g.switch_remote_branch(&n).map(|_| label).map_err(|e| e.to_string()), |r| op_done("Switch remote branch", r, true))
            }
            LocalMsg::TrackDialog(branch) => {
                let suggested = self
                    .local
                    .branches
                    .ready()
                    .and_then(|branches| {
                        branches
                            .iter()
                            .find(|b| b.is_remote && b.name == branch)
                            .or_else(|| branches.iter().find(|b| b.is_remote && (b.name == format!("origin/{branch}") || b.name.ends_with(&format!("/{branch}")))))
                            .map(|b| b.name.clone())
                    })
                    .unwrap_or_default();
                self.local.branch_track_for = Some(branch);
                self.local.branch_track_value = suggested;
                Task::none()
            }
            LocalMsg::TrackValue(v) => {
                self.local.branch_track_value = v;
                Task::none()
            }
            LocalMsg::CancelTrack => {
                self.local.branch_track_for = None;
                self.local.branch_track_value.clear();
                Task::none()
            }
            LocalMsg::SaveUpstream => {
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let Some(branch) = self.local.branch_track_for.clone() else {
                    return Task::none();
                };
                let upstream = self.local.branch_track_value.trim().to_string();
                if upstream.is_empty() {
                    self.toast(BadgeKind::Warning, "Choose a remote branch to track.");
                    return Task::none();
                }
                self.local.branch_track_for = None;
                self.local.branch_track_value.clear();
                let msg = format!("Branch {branch} now tracks {upstream}.");
                git_task(cur.path, move |g| g.set_upstream(&branch, &upstream).map(|_| msg).map_err(|e| e.to_string()), |r| op_done("Set upstream", r, true))
            }
            LocalMsg::DeleteRemoteTracking(name) => {
                self.confirm(
                    &format!("Delete remote-tracking branch {name}?"),
                    "This removes the local remote-tracking reference only. The branch on the remote server is not deleted; use Fetch to restore the reference.",
                    "Delete reference",
                    true,
                    PendingAction::DeleteRemoteTrackingBranch { name },
                );
                Task::none()
            }
            LocalMsg::PushBranch(name) => {
                if self.local.busy || self.local.publish_busy || self.local.committing {
                    return Task::none();
                }
                let Some(cur) = self.local.current.clone() else {
                    return Task::none();
                };
                let b = name.trim().to_string();
                if b.is_empty() {
                    return Task::none();
                }
                let has_upstream = self
                    .local
                    .branches
                    .ready()
                    .and_then(|list| list.iter().find(|info| !info.is_remote && info.name == b))
                    .map(|info| info.upstream.is_some())
                    .unwrap_or(false);
                self.local.busy = true;
                let push_id = self.begin_chain_push();
                let listener = crate::git::chain_push_broadcast_listener(push_id);
                git_task(cur.path, move |g| Ok::<SyncOutcome, String>(g.push_branch_with_progress(&b, !has_upstream, false, Some(&listener))), |r| match r {
                    Ok(outcome) => Message::Local(LocalMsg::SyncDone { label: "Push branch".into(), result: Ok(outcome) }),
                    Err(e) => Message::Local(LocalMsg::SyncDone { label: "Push branch".into(), result: Err(e) }),
                })
            }
            LocalMsg::CompareBranch { base, head } => {
                let Some(cur) = self.local.current.clone() else {
                    self.toast(BadgeKind::Warning, "Open a local repository first.");
                    return Task::none();
                };
                self.compare.repo_path = Some(cur.path);
                self.compare.base = base;
                self.compare.head = head;
                self.compare.loading = false;
                self.navigate(Route::Compare)
            }
            LocalMsg::StashMessage(v) => {
                self.local.stash_message = v;
                Task::none()
            }
            LocalMsg::StashIncludeUntracked(b) => {
                self.local.stash_include_untracked = b;
                Task::none()
            }
            LocalMsg::RelocateRepo(old_path) => {
                let old_for_dialog = old_path.clone();
                let old_for_result = old_path.clone();
                Task::perform(
                    crate::update::run_blocking(move || {
                        let mut dialog = rfd::FileDialog::new().set_title("Locate Git repository");
                        if let Some(parent) = PathBuf::from(&old_for_dialog).parent() {
                            if parent.is_dir() {
                                dialog = dialog.set_directory(parent);
                            }
                        }
                        let dir = dialog.pick_folder().ok_or_else(|| "No folder selected.".to_string())?;
                        let root = crate::git::discover(&dir)
                            .ok_or_else(|| format!("No Git repository found in {} or its parent folders.", dir.display()))?;
                        Ok::<String, String>(root.to_string_lossy().into_owned())
                    }),
                    move |result| Message::Local(LocalMsg::RelocatePicked { old_path: old_for_result.clone(), result: result.and_then(|x| x) }),
                )
            }
            LocalMsg::RelocatePicked { old_path, result } => match result {
                Ok(new_path) => {
                    let old_buf = PathBuf::from(&old_path);
                    let new_buf = PathBuf::from(&new_path);
                    if old_buf == new_buf {
                        self.toast(BadgeKind::Info, "The repository is already at that location.");
                        return Task::none();
                    }
                    let name = new_buf
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "repository".into());
                    let _ = self.db.local_remove(&old_path);
                    if let Err(e) = self.db.local_touch(&new_path, &name) {
                        self.toast_error(e);
                        return Task::none();
                    }
                    let was_current = self.local.current.as_ref().map(|r| r.path == old_buf).unwrap_or(false);
                    if was_current {
                        self.local.current = Some(LocalRepo { path: new_buf.clone(), name: name.clone() });
                        self.terminal_ui.cwd = new_buf.clone();
                        let _ = self.db.set_setting("last_local_repo", &new_path);
                        self.history.loaded_for = None;
                        self.compare.repo_path = None;
                    }
                    self.local.repo_list = self.db.local_list();
                    self.toast_success(format!("Repository relocated to {new_path}."));
                    if was_current {
                        self.local_refresh()
                    } else {
                        Task::none()
                    }
                }
                Err(e) => {
                    self.toast_error(e);
                    Task::none()
                }
            },
            LocalMsg::OpenInExplorer => {
                if let Some(cur) = &self.local.current {
                    if let Err(e) = crate::util::open_path(&cur.path) {
                        self.toast_error(format!("Could not open File Explorer: {e}"));
                    }
                }
                Task::none()
            }
            LocalMsg::OpenInEditor => {
                if let Some(cur) = &self.local.current {
                    let editor = if self.workspace.editor_override.trim().is_empty() {
                        self.settings.external_editor.clone()
                    } else {
                        self.workspace.editor_override.clone()
                    };
                    if let Err(e) = crate::windows::open_in_editor(&cur.path, &editor) {
                        self.toast_error(format!("Could not open the editor: {e}"));
                    }
                }
                Task::none()
            }
            LocalMsg::OpenInVscode(path) => {
                if !std::path::Path::new(&path).is_dir() {
                    self.toast_error(format!("Repository folder not found: {path}"));
                } else if let Err(e) = crate::windows::open_in_vscode(std::path::Path::new(&path)) {
                    self.toast_error(e);
                }
                Task::none()
            }
            LocalMsg::OpenInTerminal => {
                if let Some(cur) = &self.local.current {
                    self.terminal_ui.cwd = cur.path.clone();
                }
                let nav = self.navigate(Route::Terminal);
                let new = self.update_terminal_ui(TerminalMsg::New);
                Task::batch(vec![nav, new])
            }
            LocalMsg::OpenHistory => self.navigate(Route::History),
            LocalMsg::OpenCompare => self.navigate(Route::Compare),
            LocalMsg::OpenInBrowser => {
                if let Some(url) = self.local.current.as_ref().and_then(|r| Git::new(&r.path).origin_url()) {
                    let target = match crate::git::parse_github_remote(&url) {
                        Some((o, n)) => format!("https://github.com/{o}/{n}"),
                        None => url,
                    };
                    if let Err(e) = crate::util::open_url(&target) {
                        self.toast_error(format!("Could not open the browser: {e}"));
                    }
                } else {
                    self.toast(BadgeKind::Warning, "This repository has no remote URL.");
                }
                Task::none()
            }
            LocalMsg::OpenGitHubRepo => {
                let Some(cur) = &self.local.current else {
                    return Task::none();
                };
                let g = Git::new(&cur.path);
                let pair = g.remotes().ok().and_then(|rs| rs.iter().find(|r| r.name == "origin").or_else(|| rs.first()).and_then(|r| crate::git::parse_github_remote(&r.fetch_url)));
                match pair {
                    Some((owner, repo)) => self.open_remote_repo(&owner, &repo),
                    None => {
                        self.toast(BadgeKind::Warning, "The origin remote does not point to GitHub.");
                        Task::none()
                    }
                }
            }
        }
    }

    /// Adds Git repositories found in the GitHub folder to the Local list.
    pub(crate) fn sync_detected_repos(&mut self) {
        register_clone_folder(&self.db, &self.settings.clone_dir);
        self.local.repo_list = self.db.local_list();
    }

    /// Refreshes the active repository: status, branch list and stash list.
    pub(crate) fn local_refresh(&mut self) -> Task<Message> {
        let Some(cur) = self.local.current.clone() else {
            self.local.status = Load::Idle;
            return Task::none();
        };
        if self.local.busy && self.local.status.is_loading() {
            return Task::none();
        }
        if self.local.status.ready().is_none() {
            self.local.status = Load::Loading;
        }
        if self.local.tab == LocalTab::Stashes && self.local.stashes.ready().is_none() {
            self.local.stashes = Load::Loading;
        }
        self.local.last_loaded = Some(cur.path.clone());
        let p1 = cur.path.clone();
        let p2 = cur.path.clone();
        let p3 = cur.path.clone();
        Task::batch(vec![
            git_task(p1, |g| g.status().map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::StatusLoaded(r))),
            git_task(p2, |g| g.branches().map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::BranchesLoaded(r))),
            git_task(p3, |g| g.stash_list().map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::StashesLoaded(r))),
        ])
    }

    fn local_load_tab(&mut self) -> Task<Message> {
        let Some(cur) = self.local.current.clone() else {
            return Task::none();
        };
        let p = cur.path.clone();
        let tab = self.local.tab;
        match tab {
            LocalTab::Changes => Task::none(),
            LocalTab::Branches => {
                self.local.branches = Load::Loading;
                git_task(p, |g| g.branches().map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::BranchesLoaded(r)))
            }
            LocalTab::Stashes => {
                self.local.stashes = Load::Loading;
                git_task(p, |g| g.stash_list().map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::StashesLoaded(r)))
            }
            LocalTab::Remotes => {
                self.local.remotes = Load::Loading;
                self.local.tags = Load::Loading;
                let p2 = p.clone();
                Task::batch(vec![
                    git_task(p, |g| g.remotes().map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::RemotesLoaded(r))),
                    git_task(p2, |g| g.tags().map_err(|e| e.to_string()), |r| Message::Local(LocalMsg::TagsLoaded(r))),
                ])
            }
            LocalTab::Identity => {
                let local_name = Git::new(&p).config_get("user.name");
                let local_email = Git::new(&p).config_get("user.email");
                let global_name = Git::config_get_global("user.name");
                let global_email = Git::config_get_global("user.email");
                Task::done(Message::Local(LocalMsg::IdentityLoaded { local_name, local_email, global_name, global_email }))
            }
        }
    }

    /// Discards worktree changes for the given paths (tracked: checkout, untracked: delete).
    pub(crate) fn discard_files(&mut self, paths: Vec<String>) -> Task<Message> {
        let Some(cur) = self.local.current.clone() else {
            return Task::none();
        };
        let status = self.local.status.ready().cloned();
        let untracked: Vec<String> = status
            .as_ref()
            .map(|s| s.files.iter().filter(|f| f.untracked() && paths.contains(&f.path)).map(|f| f.path.clone()).collect())
            .unwrap_or_default();
        let tracked: Vec<String> = paths.iter().filter(|p| !untracked.contains(p)).cloned().collect();
        git_task(
            cur.path,
            move |g| {
                if !tracked.is_empty() {
                    g.discard_unstaged(&tracked).map_err(|e| e.to_string())?;
                }
                if !untracked.is_empty() {
                    g.delete_untracked(&untracked).map_err(|e| e.to_string())?;
                }
                Ok(format!("Discarded changes in {} file(s).", tracked.len() + untracked.len()))
            },
            |r| op_done("Discard changes", r, true),
        )
    }

    // =====================================================================
    // Git command history
    // =====================================================================

    pub(crate) fn update_git_history(&mut self, msg: GitHistoryMsg) -> Task<Message> {
        match msg {
            GitHistoryMsg::Refresh => {
                let entries = self.db.git_history_list(500, &self.git_history.query, self.git_history.filter.key());
                if let Some(selected) = self.git_history.selected {
                    if !entries.iter().any(|e| e.id == selected) {
                        self.git_history.selected = None;
                    }
                }
                self.git_history.entries = Load::Ready(entries);
                self.git_history.loaded = true;
                Task::none()
            }
            GitHistoryMsg::Query(v) => {
                self.git_history.query = v;
                Task::none()
            }
            GitHistoryMsg::Search => self.update_git_history(GitHistoryMsg::Refresh),
            GitHistoryMsg::SetFilter(f) => {
                self.git_history.filter = f;
                self.update_git_history(GitHistoryMsg::Refresh)
            }
            GitHistoryMsg::Select(id) => {
                self.git_history.selected = Some(id);
                Task::none()
            }
            GitHistoryMsg::Clear => {
                self.confirm(
                    "Clear Git command history?",
                    "All recorded Patchwork Git operations are removed from the local history. Repository files and Git data are not affected.",
                    "Clear history",
                    true,
                    PendingAction::ClearGitHistory,
                );
                Task::none()
            }
            GitHistoryMsg::Cleared(result) => {
                match result {
                    Ok(()) => {
                        self.toast_success("Git command history cleared.");
                        self.update_git_history(GitHistoryMsg::Refresh)
                    }
                    Err(e) => {
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
        }
    }

    // =====================================================================
    // History (commit graph)
    // =====================================================================

    pub(crate) fn update_history(&mut self, msg: HistoryMsg) -> Task<Message> {
        match msg {
            HistoryMsg::Load => {
                let Some(path) = self.history_repo() else {
                    self.history.repo_path = None;
                    self.history.commits = Load::Failed("Open a local repository to see its history.".into());
                    return Task::none();
                };
                self.history.repo_path = Some(path.clone());
                let text = self.history.filter.trim().to_string();
                let author = self.history.author_filter.trim().to_string();
                let since = self.history.date_from.trim().to_string();
                let until = self.history.date_to.trim().to_string();
                let all_refs = self.history.all_refs;
                let has_search = !text.is_empty() || !author.is_empty() || !since.is_empty() || !until.is_empty();
                self.history.search_active = has_search;
                if has_search {
                    self.history.commits = Load::Loading;
                    self.history.graph.clear();
                    self.history.selected = None;
                    self.history.detail = None;
                } else if self.history.commits.ready().is_none() {
                    self.history.commits = Load::Loading;
                }
                let limit = self.history.limit.max(50);
                let p2 = path.clone();
                git_task(
                    path,
                    move |g| {
                        if has_search {
                            let author = if author.is_empty() { None } else { Some(author.as_str()) };
                            let since = if since.is_empty() { None } else { Some(since.as_str()) };
                            let until = if until.is_empty() { None } else { Some(until.as_str()) };
                            let text = if text.is_empty() { None } else { Some(text.as_str()) };
                            g.log_search(limit, author, since, until, text, all_refs).map_err(|e| e.to_string())
                        } else {
                            g.log(limit, all_refs).map_err(|e| e.to_string())
                        }
                    },
                    move |r| Message::History(HistoryMsg::Loaded { path: p2, result: r }),
                )
            }
            HistoryMsg::Loaded { path, result } => {
                let current = self.history_repo();
                if current.as_ref() == Some(&path) || self.history.repo_path.as_ref() == Some(&path) {
                    self.history.repo_path = Some(path.clone());
                    self.history.loaded_for = Some(path);
                    match &result {
                        Ok(commits) => {
                            self.history.graph = layout_graph(commits);
                            self.history.commits = Load::Ready(commits.clone());
                            // Restore or clear the selection.
                            if let Some(sha) = self.history.selected.clone() {
                                if let Some(idx) = commits.iter().position(|c| c.sha == sha) {
                                    return self.update_history(HistoryMsg::Select(idx));
                                }
                            }
                        }
                        Err(e) => {
                            self.history.commits = Load::Failed(e.clone());
                            self.history.graph.clear();
                        }
                    }
                }
                Task::none()
            }
            HistoryMsg::Select(idx) => {
                let Some(commits) = self.history.commits.ready() else {
                    return Task::none();
                };
                let Some(c) = commits.get(idx) else {
                    return Task::none();
                };
                let sha = c.sha.clone();
                if self.history.selected.as_deref() == Some(sha.as_str()) && self.history.detail.as_ref().map(|d| d.ready().is_some()).unwrap_or(false) {
                    return Task::none();
                }
                self.history.selected = Some(sha.clone());
                self.history.detail = Some(Load::Loading);
                self.update_history(HistoryMsg::LoadDetail(sha))
            }
            HistoryMsg::LoadDetail(sha) => {
                let Some(path) = self.history_repo() else {
                    return Task::none();
                };
                let s2 = sha.clone();
                git_task(
                    path,
                    move |g| {
                        let meta = g.commit_meta(&s2).map_err(|e| e.to_string())?;
                        let diffs = g.diff_commit(&s2).map_err(|e| e.to_string())?;
                        Ok(CommitDetailData { meta, diffs, selected_file: 0, history_of_file: None, blame_lines: None })
                    },
                    move |r| Message::History(HistoryMsg::DetailLoaded { sha, result: r }),
                )
            }
            HistoryMsg::DetailLoaded { sha, result } => {
                if self.history.selected.as_deref() == Some(sha.as_str()) {
                    let prev_history = self.history.detail.take().and_then(|d| d.ready().and_then(|d| d.history_of_file.clone()));
                    let mut detail = Load::from_result(result);
                    if let (Some(h), Load::Ready(d)) = (prev_history, &mut detail) {
                        d.history_of_file = Some(h);
                    }
                    self.history.detail = Some(detail);
                }
                Task::none()
            }
            HistoryMsg::CloseDetail => {
                self.history.detail = None;
                self.history.selected = None;
                Task::none()
            }
            HistoryMsg::Filter(v) => {
                self.history.filter = v;
                Task::none()
            }
            HistoryMsg::AuthorFilter(v) => {
                self.history.author_filter = v;
                Task::none()
            }
            HistoryMsg::DateFrom(v) => {
                self.history.date_from = v;
                Task::none()
            }
            HistoryMsg::DateTo(v) => {
                self.history.date_to = v;
                Task::none()
            }
            HistoryMsg::AllRefs(b) => {
                self.history.all_refs = b;
                Task::none()
            }
            HistoryMsg::Search => {
                self.history.commits = Load::Loading;
                self.history.graph.clear();
                self.history.selected = None;
                self.history.detail = None;
                self.update_history(HistoryMsg::Load)
            }
            HistoryMsg::ClearSearch => {
                self.history.filter.clear();
                self.history.author_filter.clear();
                self.history.date_from.clear();
                self.history.date_to.clear();
                self.history.all_refs = true;
                self.update_history(HistoryMsg::Search)
            }
            HistoryMsg::SelectFile(i) => {
                if let Some(Load::Ready(d)) = self.history.detail.as_mut() {
                    d.selected_file = i;
                }
                Task::none()
            }
            HistoryMsg::LoadMore => {
                self.history.limit = (self.history.limit + 200).min(2000);
                self.update_history(HistoryMsg::Load)
            }
            HistoryMsg::BlameFile(path) => {
                let Some(git_path) = self.history_repo() else {
                    return Task::none();
                };
                if let Some(Load::Ready(d)) = self.history.detail.as_mut() {
                    d.blame_lines = Some(Load::Loading);
                }
                let p2 = path.clone();
                git_task(git_path, move |g| g.blame(&p2).map_err(|e| e.to_string()), move |r| Message::History(HistoryMsg::BlameLoaded { path, result: r }))
            }
            HistoryMsg::BlameLoaded { path, result } => {
                if let Some(Load::Ready(d)) = self.history.detail.as_mut() {
                    d.blame_lines = Some(Load::from_result(result.map(|lines| (path, lines))));
                }
                Task::none()
            }
            HistoryMsg::FileHistory { path, commits } => {
                if let Some(Load::Ready(d)) = self.history.detail.as_mut() {
                    d.history_of_file = Some((path, commits));
                }
                Task::none()
            }
            HistoryMsg::OpenInBrowser => {
                let Some(sha) = self.history.selected.clone() else {
                    return Task::none();
                };
                let Some(path) = self.history_repo() else {
                    return Task::none();
                };
                let g = Git::new(&path);
                let pair = g.remotes().ok().and_then(|rs| rs.iter().find(|r| r.name == "origin").or_else(|| rs.first()).and_then(|r| crate::git::parse_github_remote(&r.fetch_url)));
                match pair {
                    Some((owner, repo)) => {
                        let url = format!("https://github.com/{owner}/{repo}/commit/{sha}");
                        if let Err(e) = crate::util::open_url(&url) {
                            self.toast_error(format!("Could not open the browser: {e}"));
                        }
                    }
                    None => self.toast(BadgeKind::Warning, "No GitHub remote is configured for this repository."),
                }
                Task::none()
            }
        }
    }

    // =====================================================================
    // Compare
    // =====================================================================

    pub(crate) fn update_compare(&mut self, msg: CompareMsg) -> Task<Message> {
        match msg {
            CompareMsg::Load => {
                let Some(path) = self.compare_repo() else {
                    self.compare.repo_path = None;
                    self.compare.branches = Load::Failed("Open a local repository to compare branches.".into());
                    return Task::none();
                };
                self.compare.repo_path = Some(path.clone());
                self.compare.branches = Load::Loading;
                self.compare.result = Load::Idle;
                git_task(path, |g| g.branches().map_err(|e| e.to_string()), |r| Message::Compare(CompareMsg::BranchesLoaded(r)))
            }
            CompareMsg::BranchesLoaded(result) => {
                let branches = result.clone();
                self.compare.branches = Load::from_result(result);
                if let Ok(branches) = branches {
                    let names: Vec<String> = branches.iter().filter(|b| !b.is_remote).map(|b| b.name.clone()).collect();
                    let current = branches.iter().find(|b| b.is_current).map(|b| b.name.clone());
                    if self.compare.base.is_empty() || !names.contains(&self.compare.base) {
                        self.compare.base = names.iter().find(|n| *n == "main" || *n == "master").cloned().or_else(|| current.clone()).or_else(|| names.first().cloned()).unwrap_or_default();
                    }
                    if self.compare.head.is_empty() || !names.contains(&self.compare.head) {
                        let base = self.compare.base.clone();
                        self.compare.head = current.clone().filter(|c| *c != base).or_else(|| names.iter().find(|n| **n != base).cloned()).unwrap_or_default();
                    }
                    if !self.compare.base.is_empty() && !self.compare.head.is_empty() {
                        return self.update_compare(CompareMsg::Run);
                    }
                }
                Task::none()
            }
            CompareMsg::Base(v) => {
                self.compare.base = v;
                self.update_compare(CompareMsg::Run)
            }
            CompareMsg::Head(v) => {
                self.compare.head = v;
                self.update_compare(CompareMsg::Run)
            }
            CompareMsg::Swap => {
                std::mem::swap(&mut self.compare.base, &mut self.compare.head);
                self.update_compare(CompareMsg::Run)
            }
            CompareMsg::Run => {
                let Some(path) = self.compare_repo() else {
                    return Task::none();
                };
                let base = self.compare.base.clone();
                let head = self.compare.head.clone();
                if base.is_empty() || head.is_empty() {
                    return Task::none();
                }
                if base == head {
                    self.compare.result = Load::Failed("Choose two different branches or refs.".into());
                    return Task::none();
                }
                self.compare.loading = true;
                self.compare.result = Load::Loading;
                git_task(
                    path,
                    move |g| {
                        let diffs = g.diff_range(&base, &head).map_err(|e| e.to_string())?;
                        let commits = g.log_range(&base, &head, 150).map_err(|e| e.to_string())?;
                        let (ahead, behind) = g.ahead_behind(&base, &head).unwrap_or((0, 0));
                        Ok(CompareData { commits, diffs, ahead, behind })
                    },
                    |r| Message::Compare(CompareMsg::Loaded(r)),
                )
            }
            CompareMsg::Loaded(r) => {
                self.compare.loading = false;
                if r.is_ok() {
                    self.compare.selected_file = 0;
                }
                self.compare.result = Load::from_result(r);
                Task::none()
            }
            CompareMsg::ToggleMode => {
                self.compare.side_by_side = !self.compare.side_by_side;
                Task::none()
            }
            CompareMsg::SelectFile(i) => {
                self.compare.selected_file = i;
                Task::none()
            }
            CompareMsg::OpenCommit(sha) => {
                let path = self.compare_repo();
                self.history = HistoryState { repo_path: path, selected: Some(sha), ..Default::default() };
                self.navigate(Route::History)
            }
        }
    }

    // =====================================================================
    // Workspaces
    // =====================================================================

    pub(crate) fn workspace_load_active(&mut self, id: Option<i64>) {
        self.workspace.repos = match id {
            Some(id) => self.db.workspace_repos(id),
            None => Vec::new(),
        };
        self.workspace.shell_override = id.and_then(|i| self.db.workspace_setting_get(i, "shell")).unwrap_or_default();
        self.workspace.editor_override = id.and_then(|i| self.db.workspace_setting_get(i, "editor")).unwrap_or_default();
        self.workspace.command = id.and_then(|i| self.db.workspace_setting_get(i, "command")).unwrap_or_default();
        self.workspace.batch_results.clear();
        self.workspace.batch_busy = false;
        self.workspace.settings_loaded_for = id;
        self.terminals.workspace_shell = if self.workspace.shell_override.trim().is_empty() { None } else { Some(self.workspace.shell_override.clone()) };
    }

    fn workspace_active_repos(&self) -> Vec<(String, String)> {
        let Some(id) = self.workspace.active else {
            return Vec::new();
        };
        self.workspace
            .repos
            .iter()
            .filter(|r| r.workspace_id == id)
            .map(|r| (r.name.clone(), r.path.clone()))
            .collect()
    }

    fn workspace_batch_sync(&mut self, action: &'static str, pull: bool) -> Task<Message> {
        let repos = self.workspace_active_repos();
        if repos.is_empty() {
            self.toast(BadgeKind::Warning, "Add a repository to the workspace first.");
            return Task::none();
        }
        if self.workspace.batch_busy {
            return Task::none();
        }
        self.workspace.batch_busy = true;
        self.workspace.batch_results.clear();
        let strategy = to_kind(self.settings.pull_strategy);
        let action_msg = action.to_string();
        Task::perform(
            crate::update::run_blocking(move || {
                let mut results = Vec::new();
                for (name, path) in repos {
                    let git = Git::new(PathBuf::from(&path));
                    let result = if pull {
                        match git.pull(strategy) {
                            Ok(outcome) => {
                                if outcome.is_success() {
                                    Ok(outcome.describe())
                                } else {
                                    Err(outcome.describe())
                                }
                            }
                            Err(e) => Err(e.to_string()),
                        }
                    } else {
                        git.fetch(None, true).map_err(|e| e.to_string())
                    };
                    results.push(WorkspaceBatchResult { repo: name, result });
                }
                results
            }),
            move |result| {
                let results = match result {
                    Ok(results) => results,
                    Err(e) => vec![WorkspaceBatchResult { repo: "Workspace".into(), result: Err(e) }],
                };
                Message::Workspace(WorkspaceMsg::BatchDone { action: action_msg.clone(), results })
            },
        )
    }

    fn workspace_run_command_all(&mut self) -> Task<Message> {
        let command = self.workspace.command.trim().to_string();
        if command.is_empty() {
            self.toast(BadgeKind::Warning, "Enter a workspace command first, then save it.");
            return Task::none();
        }
        let repos = self.workspace_active_repos();
        if repos.is_empty() {
            self.toast(BadgeKind::Warning, "Add a repository to the workspace first.");
            return Task::none();
        }
        if self.workspace.batch_busy {
            return Task::none();
        }
        if let Some(id) = self.workspace.active {
            let _ = self.db.workspace_setting_set(id, "command", &command);
        }
        self.workspace.batch_busy = true;
        self.workspace.batch_results.clear();
        let shell = self.workspace.shell_override.clone();
        Task::perform(
            crate::update::run_blocking(move || {
                repos
                    .into_iter()
                    .map(|(name, path)| {
                        let result = workspace_run_command(&command, std::path::Path::new(&path), &shell);
                        WorkspaceBatchResult { repo: name, result }
                    })
                    .collect::<Vec<_>>()
            }),
            move |result| {
                let results = match result {
                    Ok(results) => results,
                    Err(e) => vec![WorkspaceBatchResult { repo: "Workspace".into(), result: Err(e) }],
                };
                Message::Workspace(WorkspaceMsg::BatchDone { action: "Run command".into(), results })
            },
        )
    }

    /// Saved Patchwork Git identity, when both the name and email are set.
    fn saved_git_identity(&self) -> Option<(String, String)> {
        let name = self.settings.git_identity_name.trim().to_string();
        let email = self.settings.git_identity_email.trim().to_string();
        if !name.is_empty() && !email.is_empty() {
            Some((name, email))
        } else {
            None
        }
    }

    pub(crate) fn update_workspace(&mut self, msg: WorkspaceMsg) -> Task<Message> {
        match msg {
            WorkspaceMsg::Load => {
                self.workspace.list = self.db.workspaces();
                let active = self.settings.active_workspace.filter(|id| self.workspace.list.iter().any(|w| w.id == *id)).or_else(|| self.workspace.list.first().map(|w| w.id));
                self.workspace.active = active;
                self.workspace_load_active(active);
                self.workspace.loaded_once = true;
                self.update_workspace(WorkspaceMsg::RefreshStatuses)
            }
            WorkspaceMsg::WorkspacesLoaded { workspaces, workspaces_repos } => {
                self.workspace.list = workspaces;
                self.workspace.repos = workspaces_repos;
                Task::none()
            }
            WorkspaceMsg::Select(id) => {
                if !self.workspace.list.iter().any(|w| w.id == id) {
                    return Task::none();
                }
                self.workspace.active = Some(id);
                self.settings.active_workspace = Some(id);
                let _ = self.db.workspace_touch(id);
                self.workspace_load_active(Some(id));
                self.save_settings();
                let name = self.workspace.list.iter().find(|w| w.id == id).map(|w| w.name.clone()).unwrap_or_default();
                self.toast_success(format!("Switched to workspace {name}."));
                if self.workspace.repos.is_empty() {
                    return self.update_activity(ActivityMsg::Refresh);
                }
                self.update_workspace(WorkspaceMsg::RefreshStatuses)
            }
            WorkspaceMsg::New => {
                self.open_modal(Modal::Workspace(WorkspaceForm { id: None, name: String::new(), error: None }));
                Task::none()
            }
            WorkspaceMsg::Rename(id) => {
                if let Some(w) = self.workspace.list.iter().find(|w| w.id == id) {
                    self.open_modal(Modal::Workspace(WorkspaceForm { id: Some(id), name: w.name.clone(), error: None }));
                }
                Task::none()
            }
            WorkspaceMsg::Delete(id) => {
                let name = self.workspace.list.iter().find(|w| w.id == id).map(|w| w.name.clone()).unwrap_or_default();
                self.confirm("Delete workspace?", &format!("The workspace \"{name}\" is removed. Repositories on disk are not touched."), "Delete workspace", true, PendingAction::RemoveWorkspace { id });
                Task::none()
            }
            WorkspaceMsg::AddRepo => {
                let Some(id) = self.workspace.active else {
                    self.toast(BadgeKind::Warning, "Create or select a workspace first.");
                    return Task::none();
                };
                Task::perform(
                    crate::update::run_blocking(move || {
                        let dir = rfd::FileDialog::new().set_title("Add repository to workspace").pick_folder().ok_or_else(|| "No folder selected.".to_string())?;
                        crate::git::discover(&dir).ok_or_else(|| format!("No Git repository found in {}.", dir.display()))
                    }),
                    move |r| match r {
                        Ok(Ok(path)) => Message::Workspace(WorkspaceMsg::AddRepoPath { workspace_id: id, path: path.to_string_lossy().into_owned() }),
                        Ok(Err(e)) => Message::Workspace(WorkspaceMsg::RepoStatusLoaded { path: String::new(), result: Err(e) }),
                        Err(e) => Message::Workspace(WorkspaceMsg::RepoStatusLoaded { path: String::new(), result: Err(e) }),
                    },
                )
            }
            WorkspaceMsg::AddRepoPath { workspace_id, path } => {
                let pb = PathBuf::from(&path);
                let root = crate::git::discover(&pb).unwrap_or(pb);
                let path_str = root.to_string_lossy().into_owned();
                let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "repository".into());
                if workspace_id == 0 || self.workspace.active.is_none() {
                    self.toast(BadgeKind::Warning, "Create or select a workspace first.");
                    return Task::none();
                }
                match self.db.workspace_add_repo(workspace_id, &path_str, &name) {
                    Ok(()) => {
                        self.workspace_load_active(Some(workspace_id));
                        self.toast_success(format!("Added {name} to the workspace."));
                        self.update_workspace(WorkspaceMsg::RefreshStatuses)
                    }
                    Err(e) => {
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            WorkspaceMsg::RemoveRepo { workspace_id, path } => {
                self.confirm("Remove repository from workspace?", "The repository stays on disk and stays in your local repository list.", "Remove", false, PendingAction::RemoveWorkspaceRepo { workspace_id, path });
                Task::none()
            }
            WorkspaceMsg::RepoStatusLoaded { path, result } => {
                if path.is_empty() {
                    if let Err(e) = result {
                        self.toast_error(e);
                    }
                } else {
                    self.workspace.statuses.insert(path, Load::from_result(result));
                }
                Task::none()
            }
            WorkspaceMsg::RefreshStatuses => {
                let repos = self.workspace.repos.clone();
                let mut tasks = Vec::new();
                for r in repos {
                    let path = r.path.clone();
                    self.workspace.statuses.insert(path.clone(), Load::Loading);
                    let p = PathBuf::from(&path);
                    tasks.push(git_task(p, |g| g.status().map_err(|e| e.to_string()), move |result| Message::Workspace(WorkspaceMsg::RepoStatusLoaded { path: path.clone(), result })));
                }
                Task::batch(tasks)
            }
            WorkspaceMsg::OpenRepo(path) => self.open_local_repo(PathBuf::from(path), true),
            WorkspaceMsg::ShellOverride(v) => {
                self.workspace.shell_override = v;
                self.terminals.workspace_shell = if self.workspace.shell_override.trim().is_empty() { None } else { Some(self.workspace.shell_override.clone()) };
                self.update_workspace(WorkspaceMsg::SaveSettings)
            }
            WorkspaceMsg::EditorOverride(v) => {
                self.workspace.editor_override = v;
                self.update_workspace(WorkspaceMsg::SaveSettings)
            }
            WorkspaceMsg::SaveSettings => {
                if let Some(id) = self.workspace.active {
                    let _ = self.db.workspace_setting_set(id, "shell", &self.workspace.shell_override);
                    let _ = self.db.workspace_setting_set(id, "editor", &self.workspace.editor_override);
                    let _ = self.db.workspace_setting_set(id, "command", self.workspace.command.trim());
                    self.toast_success("Workspace settings saved.");
                }
                Task::none()
            }
            WorkspaceMsg::CommandChanged(v) => {
                self.workspace.command = v;
                Task::none()
            }
            WorkspaceMsg::BatchFetchAll => self.workspace_batch_sync("Fetch all", false),
            WorkspaceMsg::BatchPullAll => self.workspace_batch_sync("Pull all", true),
            WorkspaceMsg::BatchRunCommand => self.workspace_run_command_all(),
            WorkspaceMsg::BatchOpenEditor => {
                let repos = self.workspace_active_repos();
                if repos.is_empty() {
                    self.toast(BadgeKind::Warning, "Add a repository to the workspace first.");
                    return Task::none();
                }
                let editor = if self.workspace.editor_override.trim().is_empty() {
                    self.settings.external_editor.clone()
                } else {
                    self.workspace.editor_override.clone()
                };
                let results = repos
                    .into_iter()
                    .map(|(name, path)| {
                        let result = crate::windows::open_in_editor(std::path::Path::new(&path), &editor).map(|_| format!("Opened {name} in the editor."));
                        WorkspaceBatchResult { repo: name, result }
                    })
                    .collect();
                self.update_workspace(WorkspaceMsg::BatchDone { action: "Open all in editor".into(), results })
            }
            WorkspaceMsg::BatchOpenTerminal => {
                let repos = self.workspace_active_repos();
                if repos.is_empty() {
                    self.toast(BadgeKind::Warning, "Add a repository to the workspace first.");
                    return Task::none();
                }
                let (rows, cols) = {
                    let (r, c) = self.terminal_ui.last_size;
                    (r.max(5), c.max(20))
                };
                let mut results = Vec::new();
                let mut last_opened = None;
                for (name, path) in repos {
                    match self.terminals.open(std::path::Path::new(&path), Some(name.clone()), rows, cols) {
                        Ok(id) => {
                            last_opened = Some(id);
                            results.push(WorkspaceBatchResult { repo: name, result: Ok("Terminal session started.".into()) });
                        }
                        Err(e) => results.push(WorkspaceBatchResult { repo: name, result: Err(e) }),
                    }
                }
                if let Some(id) = last_opened {
                    let done = self.update_workspace(WorkspaceMsg::BatchDone { action: "Open all in terminal".into(), results });
                    // Switch to the Terminal route without running its usual "open a fresh
                    // session" load, because the workspace sessions were just created.
                    if self.route != Route::Terminal {
                        self.route_history.push(self.route.clone());
                        self.anim.begin_route();
                        self.route = Route::Terminal;
                        self.settings.last_route = Route::Terminal.to_key();
                        self.save_settings();
                    }
                    self.terminal_ui.active = Some(id);
                    self.terminal_ui.focused = true;
                    self.terminal_ui.show_shells = false;
                    done
                } else {
                    self.update_workspace(WorkspaceMsg::BatchDone { action: "Open all in terminal".into(), results })
                }
            }
            WorkspaceMsg::BatchDone { action, results } => {
                self.workspace.batch_busy = false;
                let ok = results.iter().filter(|r| r.result.is_ok()).count();
                let fail = results.len().saturating_sub(ok);
                let reload = action == "Fetch all" || action == "Pull all";
                self.workspace.batch_results = results;
                if fail == 0 {
                    self.toast_success(format!("{action}: {ok} succeeded."));
                } else {
                    self.toast(BadgeKind::Warning, format!("{action}: {ok} succeeded, {fail} failed. See the results below."));
                }
                if reload {
                    self.update_workspace(WorkspaceMsg::RefreshStatuses)
                } else {
                    Task::none()
                }
            }
            WorkspaceMsg::NewTerminal(path) => {
                self.terminal_ui.cwd = PathBuf::from(path);
                let nav = self.navigate(Route::Terminal);
                let new = self.update_terminal_ui(TerminalMsg::New);
                Task::batch(vec![nav, new])
            }
            WorkspaceMsg::OpenHistory(path) => {
                let p = PathBuf::from(&path);
                let open = self.open_local_repo(p.clone(), false);
                self.history = HistoryState { repo_path: Some(p), ..Default::default() };
                let nav = self.navigate(Route::History);
                Task::batch(vec![open, nav])
            }
            WorkspaceMsg::OpenCompare(path) => {
                let p = PathBuf::from(&path);
                let open = self.open_local_repo(p.clone(), false);
                self.compare = CompareState { repo_path: Some(p), ..Default::default() };
                let nav = self.navigate(Route::Compare);
                Task::batch(vec![open, nav])
            }
        }
    }
}

/// Runs one workspace batch command in a repository folder. Uses PowerShell for powershell/pwsh
/// overrides, otherwise cmd.exe on Windows and sh elsewhere. Output is trimmed and truncated.
fn workspace_run_command(command: &str, cwd: &std::path::Path, shell_override: &str) -> Result<String, String> {
    #[cfg(windows)]
    let output = {
        let lower = shell_override.trim().to_ascii_lowercase();
        let mut cmd = if lower.contains("powershell") || lower.starts_with("pwsh") {
            let program = shell_override.split_whitespace().next().filter(|p| !p.is_empty()).unwrap_or("powershell");
            let mut c = std::process::Command::new(program);
            c.args(["-NoProfile", "-Command", command]);
            c
        } else if lower.starts_with("bash") || lower.starts_with("sh ") || lower == "sh" {
            let program = shell_override.split_whitespace().next().filter(|p| !p.is_empty()).unwrap_or("bash");
            let mut c = std::process::Command::new(program);
            c.args(["-lc", command]);
            c
        } else {
            let mut c = std::process::Command::new("cmd.exe");
            c.args(["/D", "/S", "/C", command]);
            c
        };
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
        cmd.current_dir(cwd).output()
    };
    #[cfg(not(windows))]
    let output = std::process::Command::new("sh").args(["-c", command]).current_dir(cwd).output();
    let output = output.map_err(|e| format!("Could not start command: {e}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !err.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&err);
    }
    if text.is_empty() {
        text = if output.status.success() { "Done.".into() } else { format!("Exited with {}", output.status) };
    }
    let text = crate::util::truncate(&text, 600);
    if output.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

pub(crate) fn short_sha(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn first_line_short(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    crate::util::truncate(line, 140)
}

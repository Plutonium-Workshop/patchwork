//! Update handlers: repository list, remote repository browser, issue detail overlay
//! and pull request detail overlay.

use crate::app::App;
use crate::github::types::*;
use crate::git::{parse_unified_diff, FileDiff};
use crate::message::Message;
use crate::state::*;
use iced::Task;
use serde_json::json;

// ---------- Shared helpers ----------

fn image_mime(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}

/// Release assets are buffered in memory for upload/download; keep a conservative cap.
const MAX_RELEASE_ASSET_BYTES: u64 = 500 * 1024 * 1024;

fn asset_content_type(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "exe" | "msi" => "application/octet-stream",
        "txt" | "md" => "text/plain",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn looks_binary(data: &[u8]) -> bool {
    data.iter().take(8000).any(|b| *b == 0)
}

pub(crate) fn commit_files_to_diffs(files: &[CommitFile]) -> Vec<FileDiff> {
    files
        .iter()
        .map(|f| {
            let old = f.previous_filename.clone().unwrap_or_else(|| f.filename.clone());
            let patch = f.patch.clone().unwrap_or_default();
            let text = format!("diff --git a/{old} b/{}\n--- a/{old}\n+++ b/{}\n{patch}\n", f.filename, f.filename);
            let mut parsed = parse_unified_diff(&text);
            if let Some(mut d) = parsed.pop() {
                d.additions = f.additions as u32;
                d.deletions = f.deletions as u32;
                return d;
            }
            FileDiff {
                old_path: Some(old),
                new_path: Some(f.filename.clone()),
                binary: f.patch.is_none(),
                additions: f.additions as u32,
                deletions: f.deletions as u32,
                hunks: Vec::new(),
            }
        })
        .collect()
}

/// Fetches a file body into a `RemoteFileContent`; text is syntax-highlighted.
async fn fetch_remote_file(gh: crate::github::GitHub, owner: String, repo: String, path: String, r#ref: Option<String>, dark: bool) -> Result<RemoteFileContent, String> {
    let bytes = gh.raw_content(&owner, &repo, &path, r#ref.as_deref()).await.map_err(|e| e.user_message())?;
    if let Some(mime) = image_mime(&path) {
        // SVG is text; everything else in the image list is decoded by the image widget.
        return Ok(RemoteFileContent::Image { data: bytes, mime: mime.to_string() });
    }
    if looks_binary(&bytes) {
        return Ok(RemoteFileContent::Binary { size: bytes.len() as u64 });
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let lines = crate::syntax::highlight_document(&text, &path, dark);
    Ok(RemoteFileContent::Text { lines, raw: text })
}

impl App {
    // =====================================================================
    // Repository list & explore
    // =====================================================================

    pub(crate) fn update_repos(&mut self, msg: ReposMsg) -> Task<Message> {
        match msg {
            ReposMsg::SetTab(tab) => {
                self.repos.tab = tab;
                match tab {
                    RepoTab::Mine if !self.repos.loaded_mine => self.update_repos(ReposMsg::Refresh),
                    RepoTab::Starred if !self.repos.loaded_starred => self.update_repos(ReposMsg::Refresh),
                    RepoTab::Explore if self.repos.explore.ready().is_none() => self.update_repos(ReposMsg::ExploreSearch),
                    _ => Task::none(),
                }
            }
            ReposMsg::Refresh => {
                if !self.signed_in() {
                    return Task::none();
                }
                let gh = self.github.clone();
                let gh2 = gh.clone();
                if self.repos.mine.ready().is_none() {
                    self.repos.mine = Load::Loading;
                }
                if self.repos.starred.ready().is_none() {
                    self.repos.starred = Load::Loading;
                }
                let mut tasks = vec![
                    Task::perform(
                        async move { gh.my_repos().await.map_err(|e| e.user_message()) },
                        |r| Message::Repos(ReposMsg::MineLoaded(r)),
                    ),
                    Task::perform(
                        async move { gh2.starred_repos().await.map_err(|e| e.user_message()) },
                        |r| Message::Repos(ReposMsg::StarredLoaded(r)),
                    ),
                ];
                if self.repos.explore.ready().is_none() {
                    self.repos.explore = Load::Loading;
                    tasks.push(self.repos_explore_task());
                }
                Task::batch(tasks)
            }
            ReposMsg::Filter(q) => {
                self.repos.filter = q;
                Task::none()
            }
            ReposMsg::SetOrgFilter(org) => {
                // An empty string (or the "All organizations" label) clears the filter.
                self.repos.org_filter = if org == "All organizations" { String::new() } else { org };
                Task::none()
            }
            ReposMsg::SetSort(sort) => {
                self.repos.sort = sort;
                Task::none()
            }
            ReposMsg::ExploreQuery(q) => {
                self.repos.explore_query = q;
                Task::none()
            }
            ReposMsg::ExploreSearch => {
                self.repos.explore = Load::Loading;
                self.repos_explore_task()
            }
            ReposMsg::MineLoaded(r) => {
                let avatars = match &r {
                    Ok(repos) => self.ensure_repo_avatars(repos),
                    Err(_) => Task::none(),
                };
                self.repos.loaded_mine = r.is_ok();
                self.repos.mine = Load::from_result(r);
                avatars
            }
            ReposMsg::StarredLoaded(r) => {
                let avatars = match &r {
                    Ok(repos) => self.ensure_repo_avatars(repos),
                    Err(_) => Task::none(),
                };
                self.repos.loaded_starred = r.is_ok();
                self.repos.starred = Load::from_result(r);
                avatars
            }
            ReposMsg::ExploreLoaded(r) => {
                let avatars = match &r {
                    Ok(repos) => self.ensure_repo_avatars(repos),
                    Err(_) => Task::none(),
                };
                self.repos.explore = Load::from_result(r);
                avatars
            }
            ReposMsg::OpenCreateRepo => {
                self.open_modal(Modal::CreateRepo(CreateRepoForm {
                    name: String::new(),
                    description: String::new(),
                    private: false,
                    auto_init: true,
                    gitignore: String::new(),
                    license: String::new(),
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            ReposMsg::OpenRepo { owner, name } => self.open_remote_repo(&owner, &name),
            ReposMsg::OpenRepoUrl(url) => {
                if let Some((owner, name)) = url_to_repo(&url) {
                    self.open_remote_repo(&owner, &name)
                } else if let Err(e) = crate::util::open_url(&url) {
                    self.toast_error(format!("Could not open the browser: {e}"));
                    Task::none()
                } else {
                    Task::none()
                }
            }
            ReposMsg::CloneRepo { url, name } => {
                self.open_modal(Modal::Clone(CloneForm {
                    url,
                    dest_dir: self.settings.clone_dir.clone(),
                    folder_name: name,
                    ..Default::default()
                }));
                Task::none()
            }
            ReposMsg::RecentRemove(full_name) => {
                let _ = self.db.recent_remove(&full_name);
                self.recent_repos = self.db.recent_list(12);
                Task::none()
            }
        }
    }

    fn repos_explore_task(&self) -> Task<Message> {
        let gh = self.github.clone();
        let q = self.repos.explore_query.trim().to_string();
        Task::perform(
            async move {
                let query = if q.is_empty() { "stars:>500 pushed:>2026-01-01".to_string() } else { q };
                gh.search_repos(&query, Some("stars"), 1).await.map(|(_, items)| items).map_err(|e| e.user_message())
            },
            |r| Message::Repos(ReposMsg::ExploreLoaded(r)),
        )
    }

    // =====================================================================
    // Remote repository
    // =====================================================================

    pub(crate) fn update_remote(&mut self, msg: RemoteMsg) -> Task<Message> {
        match msg {
            RemoteMsg::Open { owner, name } => {
                let tab = if self.remote.owner == owner && self.remote.name == name { self.remote.tab } else { RemoteTab::Code };
                self.remote = RemoteRepoState { owner: owner.clone(), name: name.clone(), tab, repo: Load::Loading, ..Default::default() };
                let gh = self.github.clone();
                let (o, n) = (owner.clone(), name.clone());
                Task::batch(vec![
                    Task::perform(
                        async move { gh.repo(&o, &n).await.map_err(|e| e.user_message()) },
                        |r| Message::Remote(RemoteMsg::RepoLoaded(r)),
                    ),
                    self.remote_meta_task(),
                ])
            }
            RemoteMsg::BadgeRefresh => self.remote_meta_task(),
            RemoteMsg::MetaLoaded { starred, watch } => {
                self.remote.starred = starred;
                self.remote.watching = watch;
                Task::none()
            }
            RemoteMsg::OpenTab(tab) => {
                self.remote.tab = tab;
                self.remote_load_tab()
            }
            RemoteMsg::Refresh => {
                let (owner, name) = (self.remote.owner.clone(), self.remote.name.clone());
                let tab = self.remote.tab;
                let task = self.update_remote(RemoteMsg::Open { owner, name });
                let tab_task = if tab == RemoteTab::Code {
                    let path = self.remote.path.clone();
                    self.remote_load_dir(path, true)
                } else {
                    Task::none()
                };
                Task::batch(vec![task, tab_task])
            }
            RemoteMsg::RepoLoaded(result) => {
                match result {
                    Ok(repo) => {
                        self.remote.edit = RepoEditForm {
                            description: repo.description_text().to_string(),
                            homepage: repo.homepage.clone().unwrap_or_default(),
                            topics: repo.topics.join(", "),
                            default_branch: repo.default_branch.clone(),
                            has_issues: repo.has_issues,
                            has_wiki: repo.has_wiki,
                            has_projects: repo.has_projects,
                            has_discussions: repo.has_discussions,
                            allow_squash_merge: repo.allow_squash_merge,
                            allow_merge_commit: repo.allow_merge_commit,
                            allow_rebase_merge: repo.allow_rebase_merge,
                            delete_branch_on_merge: repo.delete_branch_on_merge,
                            initialized: true,
                        };
                        self.remote.repo_loaded_for = format!("{}/{}", self.remote.owner, self.remote.name);
                        if self.remote.current_ref.is_none() {
                            let branch = if repo.default_branch.is_empty() { "HEAD".to_string() } else { repo.default_branch.clone() };
                            self.remote.current_ref = Some(branch);
                        }
                        let _ = self.db.recent_touch(&crate::db::RecentRepo {
                            full_name: repo.full_name.clone(),
                            owner: repo.owner_login().to_string(),
                            name: repo.repo_name().to_string(),
                            description: repo.description_text().to_string(),
                            is_private: repo.private,
                            language: repo.language.clone().unwrap_or_default(),
                            stars: repo.stargazers_count,
                            visited_at: chrono::Utc::now().timestamp(),
                        });
                        self.recent_repos = self.db.recent_list(12);
                        self.remote.repo = Load::Ready(repo);
                        let tab = self.remote.tab;
                        let mut tasks = vec![];
                        if tab == RemoteTab::Code {
                            tasks.push(self.remote_load_dir(String::new(), true));
                            tasks.push(self.remote_load_readme());
                        } else {
                            tasks.push(self.remote_load_tab());
                        }
                        Task::batch(tasks)
                    }
                    Err(e) => {
                        self.remote.repo = Load::Failed(e);
                        Task::none()
                    }
                }
            }
            RemoteMsg::ContentsLoaded(result) => {
                self.remote.loading_contents = false;
                self.remote.contents = Load::from_result(result);
                Task::none()
            }
            RemoteMsg::ReadmeLoaded(result) => {
                self.remote.readme = Load::from_result(result);
                Task::none()
            }
            RemoteMsg::OpenDir(path) => self.remote_load_dir(path, false),
            RemoteMsg::UpDir => {
                let parent = match self.remote.path.rfind('/') {
                    Some(i) => self.remote.path[..i].to_string(),
                    None => String::new(),
                };
                self.remote_load_dir(parent, false)
            }
            RemoteMsg::OpenFile { path, sha, size, from_commit } => {
                let Some(gh) = self.api_client() else {
                    self.toast_error("Sign in to view repository files.");
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                let r#ref = from_commit.clone().or_else(|| self.remote.current_ref.clone());
                let language = crate::syntax::language_name(&path).to_string();
                self.remote.file_view = Some(RemoteFileView {
                    path: path.clone(),
                    language,
                    size,
                    sha,
                    content: RemoteFileContent::Loading,
                    from_commit: from_commit.clone(),
                    history: Load::Idle,
                    show_history: false,
                    editing: false,
                    edit_buffer: String::new(),
                    commit_message: String::new(),
                    saving: false,
                    error: None,
                });
                let dark = self.colors.is_dark;
                let p = path.clone();
                Task::perform(
                    async move {
                        let content = fetch_remote_file(gh, owner, repo, p.clone(), r#ref, dark).await?;
                        Ok::<(RemoteFileContent, String), String>((content, String::new()))
                    },
                    move |result| Message::Remote(RemoteMsg::FileContentLoaded { path: path.clone(), result }),
                )
            }
            RemoteMsg::FileContentLoaded { path, result } => {
                if let Some(fv) = self.remote.file_view.as_mut() {
                    if fv.path == path {
                        fv.content = match result {
                            Ok((content, _)) => content,
                            Err(e) => RemoteFileContent::Failed(e),
                        };
                    }
                }
                Task::none()
            }
            RemoteMsg::CloseFile => {
                self.remote.file_view = None;
                Task::none()
            }
            RemoteMsg::ToggleHistory => {
                let Some(fv) = self.remote.file_view.as_mut() else {
                    return Task::none();
                };
                fv.show_history = !fv.show_history;
                let show = fv.show_history;
                let path = fv.path.clone();
                let r#ref = fv.from_commit.clone().or_else(|| self.remote.current_ref.clone());
                let history_idle = fv.history.ready().is_none();
                if !show || !history_idle {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                if let Some(fv) = self.remote.file_view.as_mut() {
                    fv.history = Load::Loading;
                }
                Task::perform(
                    async move {
                        gh.commits(&owner, &repo, r#ref.as_deref(), Some(&path), 30).await.map(|p| p.items).map_err(|e| e.user_message())
                    },
                    |r| Message::Remote(RemoteMsg::HistoryLoaded(r)),
                )
            }
            RemoteMsg::HistoryLoaded(result) => {
                if let Some(fv) = self.remote.file_view.as_mut() {
                    fv.history = Load::from_result(result);
                }
                Task::none()
            }
            RemoteMsg::StartEditFile | RemoteMsg::UpdateFile => {
                let Some(fv) = self.remote.file_view.as_mut() else {
                    return Task::none();
                };
                match &fv.content {
                    RemoteFileContent::Text { raw, .. } => {
                        fv.edit_buffer = raw.clone();
                        fv.editing = true;
                        fv.error = None;
                    }
                    RemoteFileContent::Binary { .. } | RemoteFileContent::Image { .. } => {
                        self.toast(BadgeKind::Warning, "Only text files can be edited here.");
                    }
                    _ => {}
                }
                Task::none()
            }
            RemoteMsg::CancelEditFile => {
                if let Some(fv) = self.remote.file_view.as_mut() {
                    fv.editing = false;
                    fv.error = None;
                }
                Task::none()
            }
            RemoteMsg::EditBuffer(v) => {
                if let Some(fv) = self.remote.file_view.as_mut() {
                    fv.edit_buffer = v;
                }
                Task::none()
            }
            RemoteMsg::EditCommitMessage(v) => {
                if let Some(fv) = self.remote.file_view.as_mut() {
                    fv.commit_message = v;
                }
                Task::none()
            }
            RemoteMsg::SaveRemoteFile => {
                let Some((saving, message, content, path, sha)) = self.remote.file_view.as_ref().map(|fv| {
                    let message = if fv.commit_message.trim().is_empty() { format!("Update {}", fv.path) } else { fv.commit_message.trim().to_string() };
                    (fv.saving, message, fv.edit_buffer.clone().into_bytes(), fv.path.clone(), fv.sha.clone())
                }) else {
                    return Task::none();
                };
                if saving {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    self.toast_error("Sign in to edit files.");
                    return Task::none();
                };
                let branch = self.remote.current_ref.clone();
                if let Some(fv) = self.remote.file_view.as_mut() {
                    fv.saving = true;
                    fv.error = None;
                }
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                let p2 = path.clone();
                Task::perform(
                    async move {
                        gh.put_file(&owner, &repo, &p2, &message, &content, Some(&sha), branch.as_deref())
                            .await
                            .map(|v| v.get("content").and_then(|c| c.get("sha")).and_then(|s| s.as_str()).unwrap_or("").to_string())
                            .map_err(|e| e.user_message())
                    },
                    move |r| Message::Remote(RemoteMsg::SaveRemoteFileDone(r)),
                )
            }
            RemoteMsg::SaveRemoteFileDone(result) => {
                self.remote.saving = false;
                match result {
                    Ok(new_sha) => {
                        self.toast_success("File committed to GitHub.");
                        let file = self.remote.file_view.take();
                        let file = file.map(|mut f| {
                            f.editing = false;
                            f.commit_message.clear();
                            if !new_sha.is_empty() {
                                f.sha = new_sha.clone();
                            }
                            f
                        });
                        self.remote.file_view = file;
                        // Reload the file content from GitHub so the view shows what was actually stored.
                        if let Some(fv) = &self.remote.file_view {
                            let (path, sha, size, from_commit) = (fv.path.clone(), fv.sha.clone(), fv.size, fv.from_commit.clone());
                            let task = self.update_remote(RemoteMsg::OpenFile { path, sha, size, from_commit });
                            return task;
                        }
                        Task::none()
                    }
                    Err(e) => {
                        if let Some(fv) = self.remote.file_view.as_mut() {
                            fv.error = Some(e.clone());
                        }
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            RemoteMsg::BranchesLoaded(r) => {
                self.remote.branches = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::SelectRef(name) => {
                self.remote.current_ref = Some(name.clone());
                self.remote.file_view = None;
                self.remote.commit_detail = None;
                let tab = self.remote.tab;
                let mut tasks = vec![];
                if tab == RemoteTab::Code || tab == RemoteTab::Commits || tab == RemoteTab::Branches || tab == RemoteTab::Tags {
                    tasks.push(self.remote_load_dir(String::new(), true));
                    tasks.push(self.remote_load_readme());
                }
                if tab == RemoteTab::Commits {
                    tasks.push(self.remote_load_commits(30));
                }
                Task::batch(tasks)
            }
            RemoteMsg::CommitsLoaded(r) => {
                self.remote.commits = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::LoadMoreCommits => {
                let current = self.remote.commits.ready().map(|c| c.len()).unwrap_or(0);
                self.remote_load_commits((current + 30).min(100) as u32)
            }
            RemoteMsg::MoreCommitsLoaded(r) => {
                self.remote.commits = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::OpenCommit(sha) => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.remote.commit_detail = Some(RemoteCommitDetail { sha: sha.clone(), commit: None, diffs: Vec::new(), error: None, loading: true });
                let sha2 = sha.clone();
                Task::perform(
                    async move {
                        let commit = gh.commit(&owner, &repo, &sha).await.map_err(|e| e.user_message())?;
                        let files = commit.files.clone().unwrap_or_default();
                        let diffs = commit_files_to_diffs(&files);
                        Ok((commit, diffs))
                    },
                    move |result| Message::Remote(RemoteMsg::CommitLoaded { sha: sha2.clone(), result }),
                )
            }
            RemoteMsg::CommitLoaded { sha, result } => {
                if let Some(cd) = self.remote.commit_detail.as_mut() {
                    if cd.sha == sha {
                        match result {
                            Ok((commit, diffs)) => {
                                cd.commit = Some(commit);
                                cd.diffs = diffs;
                                cd.loading = false;
                            }
                            Err(e) => {
                                cd.error = Some(e);
                                cd.loading = false;
                            }
                        }
                    }
                }
                Task::none()
            }
            RemoteMsg::CloseCommit => {
                self.remote.commit_detail = None;
                Task::none()
            }
            RemoteMsg::TagsLoaded(r) => {
                self.remote.tags = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::IssuesLoaded(r) => {
                self.remote.issues = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::SetIssuesState(state) => {
                self.remote.issues_state = state.clone();
                self.remote.issues = Load::Loading;
                self.remote_load_issues()
            }
            RemoteMsg::PullsLoaded(r) => {
                self.remote.pulls = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::SetPullsState(state) => {
                self.remote.pulls_state = state.clone();
                self.remote.pulls = Load::Loading;
                self.remote_load_pulls()
            }
            RemoteMsg::ReleasesLoaded(r) => {
                self.remote.releases = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::ProjectsLoaded(r) => {
                self.remote.projects = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::ProjectAddStart(project_id) => {
                if !self.signed_in() {
                    self.toast(BadgeKind::Warning, "Sign in to edit Projects v2 boards.");
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.remote.project_edit = None;
                self.remote.project_error = None;
                self.remote.project_add = Some(ProjectAddState {
                    project_id: project_id.clone(),
                    candidates: Load::Loading,
                    selected: None,
                    busy: false,
                    error: None,
                });
                let project_id_msg = project_id.clone();
                Task::perform(
                    async move { gh.project_candidates(&owner, &repo).await.map_err(|e| e.user_message()) },
                    move |result| Message::Remote(RemoteMsg::ProjectCandidatesLoaded { project_id: project_id_msg.clone(), result }),
                )
            }
            RemoteMsg::ProjectAddCancel => {
                self.remote.project_add = None;
                Task::none()
            }
            RemoteMsg::ProjectAddSelect(node_id) => {
                if let Some(add) = self.remote.project_add.as_mut() {
                    add.selected = Some(node_id);
                    add.error = None;
                }
                Task::none()
            }
            RemoteMsg::ProjectAddSubmit => {
                let Some(add) = self.remote.project_add.as_ref() else {
                    return Task::none();
                };
                if add.busy {
                    return Task::none();
                }
                let Some(content_id) = add.selected.clone() else {
                    if let Some(add) = self.remote.project_add.as_mut() {
                        add.error = Some("Choose an issue or pull request to add.".into());
                    }
                    return Task::none();
                };
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to edit Projects v2 boards.");
                    return Task::none();
                };
                let project_id = add.project_id.clone();
                if let Some(add) = self.remote.project_add.as_mut() {
                    add.busy = true;
                    add.error = None;
                }
                Task::perform(
                    async move {
                        gh.project_add_item(&project_id, &content_id)
                            .await
                            .map(|_| "Added the item to the project.".to_string())
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Remote(RemoteMsg::ProjectAddDone(r)),
                )
            }
            RemoteMsg::ProjectCandidatesLoaded { project_id, result } => {
                if let Some(add) = self.remote.project_add.as_mut().filter(|a| a.project_id == project_id) {
                    match result {
                        Ok(list) => {
                            if let Some(selected) = &add.selected {
                                if !list.iter().any(|c| &c.node_id == selected) {
                                    add.selected = None;
                                }
                            }
                            add.candidates = Load::Ready(list);
                        }
                        Err(e) => add.candidates = Load::Failed(e),
                    }
                }
                Task::none()
            }
            RemoteMsg::ProjectEditField(edit) => {
                if !self.signed_in() {
                    self.toast(BadgeKind::Warning, "Sign in to edit Projects v2 fields.");
                    return Task::none();
                }
                self.remote.project_add = None;
                self.remote.project_error = None;
                self.remote.project_edit = Some(edit);
                Task::none()
            }
            RemoteMsg::ProjectEditValue(value) => {
                if let Some(edit) = self.remote.project_edit.as_mut() {
                    edit.value = value;
                    edit.error = None;
                }
                Task::none()
            }
            RemoteMsg::ProjectEditCancel => {
                self.remote.project_edit = None;
                Task::none()
            }
            RemoteMsg::ProjectEditSubmit => {
                let Some(edit) = self.remote.project_edit.clone() else {
                    return Task::none();
                };
                if edit.busy {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to edit Projects v2 fields.");
                    return Task::none();
                };
                let value = match crate::github::GitHub::project_field_value_input(&edit.data_type, &edit.value, &edit.options) {
                    Ok(v) => v,
                    Err(e) => {
                        if let Some(form) = self.remote.project_edit.as_mut() {
                            form.error = Some(e);
                        }
                        return Task::none();
                    }
                };
                if let Some(form) = self.remote.project_edit.as_mut() {
                    form.busy = true;
                    form.error = None;
                }
                let (project_id, item_id, field_id) = (edit.project_id.clone(), edit.item_id.clone(), edit.field_id.clone());
                Task::perform(
                    async move {
                        gh.project_update_item_field(&project_id, &item_id, &field_id, value)
                            .await
                            .map(|_| "Project field updated.".to_string())
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Remote(RemoteMsg::ProjectEditDone(r)),
                )
            }
            RemoteMsg::ProjectMoveStatus { project_id, item_id, option_id } => {
                if self.remote.project_busy {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to move Projects v2 items.");
                    return Task::none();
                };
                // Find the single-select Status field for this project.
                let Some(field) = self
                    .remote
                    .projects
                    .ready()
                    .and_then(|projects| projects.iter().find(|p| p.id == project_id))
                    .and_then(|project| {
                        project
                            .fields
                            .iter()
                            .find(|f| f.data_type == "SINGLE_SELECT" && f.name.eq_ignore_ascii_case("Status"))
                            .or_else(|| project.fields.iter().find(|f| f.data_type == "SINGLE_SELECT"))
                    })
                    .map(|f| f.id.clone()) else {
                        self.remote.project_error = Some("This project has no single-select Status field to move items in.".into());
                        return Task::none();
                    };
                self.remote.project_busy = true;
                self.remote.project_error = None;
                Task::perform(
                    async move {
                        gh.project_update_item_field(&project_id, &item_id, &field, json!({ "singleSelectOptionId": option_id }))
                            .await
                            .map(|_| "Moved the item to the new column.".to_string())
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Remote(RemoteMsg::ProjectMoveDone(r)),
                )
            }
            RemoteMsg::ProjectAddDone(result) => {
                if let Some(add) = self.remote.project_add.as_mut() {
                    add.busy = false;
                }
                match result {
                    Ok(msg) => {
                        self.remote.project_add = None;
                        self.toast_success(msg);
                        self.remote_reload_projects()
                    }
                    Err(e) => {
                        if let Some(add) = self.remote.project_add.as_mut() {
                            add.error = Some(e);
                        }
                        Task::none()
                    }
                }
            }
            RemoteMsg::ProjectEditDone(result) => {
                if let Some(edit) = self.remote.project_edit.as_mut() {
                    edit.busy = false;
                }
                match result {
                    Ok(msg) => {
                        self.remote.project_edit = None;
                        self.toast_success(msg);
                        self.remote_reload_projects()
                    }
                    Err(e) => {
                        if let Some(edit) = self.remote.project_edit.as_mut() {
                            edit.error = Some(e);
                        }
                        Task::none()
                    }
                }
            }
            RemoteMsg::ProjectMoveDone(result) => {
                self.remote.project_busy = false;
                match result {
                    Ok(msg) => {
                        self.toast_success(msg);
                        self.remote_reload_projects()
                    }
                    Err(e) => {
                        self.remote.project_error = Some(e);
                        Task::none()
                    }
                }
            }
            RemoteMsg::CollaboratorsLoaded(r) => {
                self.remote.collaborators = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::WebhooksLoaded(r) => {
                self.remote.webhooks = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::KeysLoaded(r) => {
                self.remote.deploy_keys = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::SecretsLoaded(r) => {
                self.remote.secrets = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::VariablesLoaded(r) => {
                self.remote.variables = Load::from_result(r);
                Task::none()
            }
            RemoteMsg::ToggleStar => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                let now = self.remote.starred.unwrap_or(false);
                Task::perform(
                    async move {
                        if now {
                            gh.unstar_repo(&owner, &repo).await.map_err(|e| e.user_message())?;
                            Ok(false)
                        } else {
                            gh.star_repo(&owner, &repo).await.map_err(|e| e.user_message())?;
                            Ok(true)
                        }
                    },
                    |r| Message::Remote(RemoteMsg::StarDone(r)),
                )
            }
            RemoteMsg::StarDone(result) => {
                match result {
                    Ok(starred) => {
                        self.remote.starred = Some(starred);
                        if let Load::Ready(r) = &mut self.remote.repo {
                            r.stargazers_count = if starred { r.stargazers_count + 1 } else { r.stargazers_count.saturating_sub(1) };
                        }
                        self.toast_success(if starred { "Starred repository." } else { "Removed star." });
                    }
                    Err(e) => self.toast_error(e),
                }
                Task::none()
            }
            RemoteMsg::SetWatch { subscribed, ignored } => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.remote.watching = Some((subscribed, ignored));
                Task::perform(
                    async move { gh.set_subscription(&owner, &repo, subscribed, ignored).await.map_err(|e| e.user_message()) },
                    |r| Message::Remote(RemoteMsg::WatchDone(r)),
                )
            }
            RemoteMsg::WatchDone(result) => match result {
                Ok(()) => {
                    self.toast_success("Watch settings updated.");
                    Task::none()
                }
                Err(e) => {
                    self.remote.watching = None;
                    self.toast_error(e);
                    Task::none()
                }
            },
            RemoteMsg::Fork => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.remote.error = None;
                Task::perform(async move { gh.fork_repo(&owner, &repo).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::ForkDone(r)))
            }
            RemoteMsg::ForkDone(result) => match result {
                Ok(fork) => {
                    self.toast_success(format!("Fork created: {}", fork.full_name));
                    let (owner, name) = (fork.owner_login().to_string(), fork.repo_name().to_string());
                    self.open_remote_repo(&owner, &name)
                }
                Err(e) => {
                    self.toast_error(e);
                    Task::none()
                }
            },
            RemoteMsg::Clone => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                if self.remote.clone_busy {
                    return Task::none();
                }
                let url = self
                    .remote
                    .repo
                    .ready()
                    .map(|r| format!("{}.git", r.html_url.trim_end_matches('/')))
                    .unwrap_or_default();
                if url.is_empty() {
                    return Task::none();
                }
                let (owner, name) = (self.remote.owner.clone(), self.remote.name.clone());
                // Prefer the authenticated clone URL (works for private repos over HTTPS with Git Credential Manager).
                let dest = std::path::PathBuf::from(&self.settings.clone_dir).join(&name);
                if dest.exists() {
                    self.toast_error(format!("Destination already exists: {}", dest.display()));
                    return Task::none();
                }
                let _ = gh;
                self.remote.clone_busy = true;
                let dest2 = dest.clone();
                Task::perform(
                    async move {
                        crate::update::run_blocking(move || {
                            if let Some(parent) = dest2.parent() {
                                std::fs::create_dir_all(parent).map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
                            }
                            let git = crate::git::clone(&url, &dest2).map_err(|e| e.to_string())?;
                            Ok::<(String, crate::git::Git), String>((dest2.to_string_lossy().into_owned(), git))
                        })
                        .await
                        .and_then(|r| r)
                    },
                    move |r| Message::Remote(RemoteMsg::CloneDone(r)),
                )
            }
            RemoteMsg::CloneDone(result) => {
                self.remote.clone_busy = false;
                match result {
                    Ok((path, _git)) => {
                        self.toast_success(format!("Cloned into {path}"));
                        self.open_local_repo(std::path::PathBuf::from(path), true)
                    }
                    Err(e) => {
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            RemoteMsg::EditField(v) => {
                self.remote.edit.description = v;
                Task::none()
            }
            RemoteMsg::EditHomepage(v) => {
                self.remote.edit.homepage = v;
                Task::none()
            }
            RemoteMsg::EditTopics(v) => {
                self.remote.edit.topics = v;
                Task::none()
            }
            RemoteMsg::EditDefaultBranch(v) => {
                self.remote.edit.default_branch = v;
                Task::none()
            }
            RemoteMsg::EditHasIssues(b) => {
                self.remote.edit.has_issues = b;
                Task::none()
            }
            RemoteMsg::EditHasWiki(b) => {
                self.remote.edit.has_wiki = b;
                Task::none()
            }
            RemoteMsg::EditHasProjects(b) => {
                self.remote.edit.has_projects = b;
                Task::none()
            }
            RemoteMsg::EditHasDiscussions(b) => {
                self.remote.edit.has_discussions = b;
                Task::none()
            }
            RemoteMsg::EditAllowSquash(b) => {
                self.remote.edit.allow_squash_merge = b;
                Task::none()
            }
            RemoteMsg::EditAllowMerge(b) => {
                self.remote.edit.allow_merge_commit = b;
                Task::none()
            }
            RemoteMsg::EditAllowRebase(b) => {
                self.remote.edit.allow_rebase_merge = b;
                Task::none()
            }
            RemoteMsg::EditDeleteBranchOnMerge(b) => {
                self.remote.edit.delete_branch_on_merge = b;
                Task::none()
            }
            RemoteMsg::SaveRepo => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                if self.remote.saving {
                    return Task::none();
                }
                let e = &self.remote.edit;
                let topics: Vec<String> = e
                    .topics
                    .split(|c| c == ',' || c == ' ' || c == '\n')
                    .map(|s| s.trim().trim_start_matches('#').to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                let homepage = e.homepage.trim();
                let patch = json!({
                    "description": e.description,
                    "homepage": if homepage.is_empty() { serde_json::Value::Null } else { json!(homepage) },
                    "topics": topics,
                    "default_branch": e.default_branch.trim(),
                    "has_issues": e.has_issues,
                    "has_wiki": e.has_wiki,
                    "has_projects": e.has_projects,
                    "has_discussions": e.has_discussions,
                    "allow_squash_merge": e.allow_squash_merge,
                    "allow_merge_commit": e.allow_merge_commit,
                    "allow_rebase_merge": e.allow_rebase_merge,
                    "delete_branch_on_merge": e.delete_branch_on_merge,
                });
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.remote.saving = true;
                Task::perform(
                    async move { gh.update_repo(&owner, &repo, patch).await.map_err(|e| e.user_message()) },
                    |r| Message::Remote(RemoteMsg::SaveRepoDone(r)),
                )
            }
            RemoteMsg::SaveRepoDone(result) => {
                self.remote.saving = false;
                match result {
                    Ok(repo) => {
                        self.remote.repo = Load::Ready(repo);
                        self.toast_success("Repository settings saved.");
                    }
                    Err(e) => self.toast_error(e),
                }
                Task::none()
            }
            RemoteMsg::ArchiveToggle => {
                let Some(repo) = self.remote.repo.ready() else {
                    return Task::none();
                };
                let archived = repo.archived;
                let (owner, name) = (self.remote.owner.clone(), self.remote.name.clone());
                let title = if archived { "Unarchive this repository?" } else { "Archive this repository?" };
                let body = if archived {
                    "The repository becomes read-only by default. You can unarchive it at any time."
                } else {
                    "The repository becomes read-only: no new issues, pull requests, or pushes until it is unarchived."
                };
                self.confirm(title, body, if archived { "Unarchive" } else { "Archive" }, false, PendingAction::ArchiveRepo { owner, repo: name, archived: !archived });
                Task::none()
            }
            RemoteMsg::DeleteRepo => {
                let (owner, name) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm(
                    &format!("Delete {owner}/{name}?"),
                    "This permanently deletes the repository on GitHub, including all branches, issues and releases. This cannot be undone.",
                    "Delete repository",
                    true,
                    PendingAction::DeleteRepo { owner, repo: name },
                );
                Task::none()
            }
            RemoteMsg::TransferRepo => {
                self.open_modal(Modal::Prompt(PromptForm {
                    title: format!("Transfer {}/{}", self.remote.owner, self.remote.name),
                    label: "New owner (user or organization, optionally owner/newname)".into(),
                    value: String::new(),
                    confirm_label: "Transfer".into(),
                    busy: false,
                    error: None,
                    action: PromptAction::TransferRepo { owner: self.remote.owner.clone(), repo: self.remote.name.clone() },
                }));
                Task::none()
            }
            RemoteMsg::NewRelease => {
                let tag = self.remote.tags.ready().and_then(|t| t.first()).map(|t| t.name.clone()).unwrap_or_default();
                self.open_modal(Modal::Release(ReleaseForm {
                    owner: self.remote.owner.clone(),
                    repo: self.remote.name.clone(),
                    id: None,
                    tag,
                    target: self.remote.current_ref.clone().unwrap_or_else(|| "main".into()),
                    previous_tag: String::new(),
                    name: String::new(),
                    body: String::new(),
                    draft: false,
                    prerelease: false,
                    generating_notes: false,
                    busy: false,
                    error: None,
                }));
                self.ensure_release_choices()
            }
            RemoteMsg::EditRelease(id) => {
                if let Some(rel) = self.remote.releases.ready().and_then(|r| r.iter().find(|r| r.id == id)).cloned() {
                    self.open_modal(Modal::Release(ReleaseForm {
                        owner: self.remote.owner.clone(),
                        repo: self.remote.name.clone(),
                        id: Some(rel.id),
                        tag: rel.tag_name.clone(),
                        target: rel.target_commitish.clone(),
                        previous_tag: String::new(),
                        name: rel.name.clone().unwrap_or_default(),
                        body: rel.body.clone().unwrap_or_default(),
                        draft: rel.draft,
                        prerelease: rel.prerelease,
                        generating_notes: false,
                        busy: false,
                        error: None,
                    }));
                    self.ensure_release_choices()
                } else {
                    Task::none()
                }
            }
            RemoteMsg::DeleteRelease(id) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete this release?", "The release and its attached assets are removed. The git tag is kept.", "Delete release", true, PendingAction::DeleteRelease { owner, repo, id });
                Task::none()
            }
            RemoteMsg::UploadReleaseAsset(release_id) => {
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to upload release assets.");
                    return Task::none();
                };
                if self.remote.release_action_busy {
                    return Task::none();
                }
                self.remote.release_action_busy = true;
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                Task::perform(
                    async move {
                        let (name, mime, data) = crate::update::run_blocking(move || {
                            let path = rfd::FileDialog::new()
                                .set_title("Choose a file to upload as a release asset")
                                .pick_file()
                                .ok_or_else(|| "No file selected.".to_string())?;
                            let meta = std::fs::metadata(&path).map_err(|e| format!("Could not read file: {e}"))?;
                            if meta.len() > MAX_RELEASE_ASSET_BYTES {
                                return Err("File is larger than 500 MiB. Upload larger assets on GitHub.".to_string());
                            }
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .ok_or_else(|| "The selected file has no name.".to_string())?;
                            let mime = asset_content_type(&name);
                            let data = std::fs::read(&path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
                            Ok::<(String, String, Vec<u8>), String>((name, mime.to_string(), data))
                        })
                        .await??;
                        gh.upload_release_asset(&owner, &repo, release_id, &name, &mime, data)
                            .await
                            .map(|asset| format!("Uploaded asset {}.", asset.name))
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Remote(RemoteMsg::ReleaseAssetActionDone(r)),
                )
            }
            RemoteMsg::DeleteReleaseAsset { asset_id, .. } => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm(
                    "Delete release asset?",
                    "The attached asset is permanently removed from this release. This cannot be undone.",
                    "Delete asset",
                    true,
                    PendingAction::DeleteReleaseAsset { owner, repo, asset_id },
                );
                Task::none()
            }
            RemoteMsg::DownloadReleaseAsset { url, name } => {
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to download release assets.");
                    return Task::none();
                };
                if self.remote.release_action_busy {
                    return Task::none();
                }
                let asset_size = self
                    .remote
                    .releases
                    .ready()
                    .and_then(|releases| {
                        releases
                            .iter()
                            .flat_map(|r| r.assets.iter())
                            .find(|a| a.url == url || a.browser_download_url == url)
                            .map(|a| a.size)
                    });
                if let Some(size) = asset_size {
                    if size > MAX_RELEASE_ASSET_BYTES {
                        self.toast_error(format!(
                            "{name} is {} and is larger than the 500 MiB in-app download limit. Download it from GitHub instead.",
                            crate::util::format_bytes(size)
                        ));
                        return Task::none();
                    }
                }
                self.remote.release_action_busy = true;
                Task::perform(
                    async move {
                        let dialog_name = name.clone();
                        let target = crate::update::run_blocking(move || {
                            let mut dialog = rfd::FileDialog::new().set_title(format!("Save {dialog_name}")).set_file_name(&dialog_name);
                            if let Ok(profile) = std::env::var("USERPROFILE") {
                                let downloads = std::path::PathBuf::from(profile).join("Downloads");
                                if downloads.is_dir() {
                                    dialog = dialog.set_directory(downloads);
                                }
                            }
                            dialog.save_file().ok_or_else(|| "Download cancelled.".to_string())
                        })
                        .await??;
                        let bytes = gh.download_release_asset(&url).await.map_err(|e| e.user_message())?;
                        let target_display = target.display().to_string();
                        crate::update::run_blocking(move || {
                            std::fs::write(&target, &bytes).map_err(|e| format!("Could not save the asset: {e}"))
                        })
                        .await??;
                        Ok::<String, String>(format!("Downloaded {name} to {target_display}."))
                    },
                    |r| Message::Remote(RemoteMsg::ReleaseAssetActionDone(r)),
                )
            }
            RemoteMsg::ReleaseAssetActionDone(result) => {
                self.remote.release_action_busy = false;
                match result {
                    Ok(msg) => self.toast_success(msg),
                    Err(e) if e == "Download cancelled." => self.toast(BadgeKind::Info, e),
                    Err(e) => self.toast_error(e),
                }
                if matches!(self.route, Route::RemoteRepo { .. }) && self.remote.tab == RemoteTab::Releases {
                    self.remote.releases = Load::Loading;
                    self.remote_load_tab()
                } else {
                    Task::none()
                }
            }
            RemoteMsg::NewLabel => {
                self.open_modal(Modal::Label(LabelForm {
                    owner: self.remote.owner.clone(),
                    repo: self.remote.name.clone(),
                    name: String::new(),
                    color: "9CD3C0".into(),
                    description: String::new(),
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            RemoteMsg::DeleteLabel(name) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete label?", &format!("The label \"{name}\" is removed from this repository and from all issues and pull requests."), "Delete label", true, PendingAction::DeleteLabel { owner, repo, name });
                Task::none()
            }
            RemoteMsg::NewMilestone => {
                self.open_modal(Modal::Milestone(MilestoneForm {
                    owner: self.remote.owner.clone(),
                    repo: self.remote.name.clone(),
                    title: String::new(),
                    description: String::new(),
                    due_on: String::new(),
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            RemoteMsg::DeleteMilestone(number) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete milestone?", "Issues and pull requests assigned to it keep their state but lose the milestone.", "Delete milestone", true, PendingAction::DeleteMilestone { owner, repo, number });
                Task::none()
            }
            RemoteMsg::NewWebhook => {
                self.open_modal(Modal::Webhook(WebhookForm {
                    owner: self.remote.owner.clone(),
                    repo: self.remote.name.clone(),
                    url: String::new(),
                    content_type: "json".into(),
                    secret: String::new(),
                    events: "push, pull_request".into(),
                    active: true,
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            RemoteMsg::DeleteWebhook(id) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete webhook?", "Delivery of this webhook stops immediately.", "Delete webhook", true, PendingAction::DeleteWebhook { owner, repo, id });
                Task::none()
            }
            RemoteMsg::PingWebhook(id) => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                Task::perform(
                    async move { gh.ping_webhook(&owner, &repo, id).await.map(|_| "Webhook test delivery sent.".to_string()).map_err(|e| e.user_message()) },
                    |r| Message::Remote(RemoteMsg::AdminActionDone(r)),
                )
            }
            RemoteMsg::NewDeployKey => {
                self.open_modal(Modal::DeployKey(DeployKeyForm {
                    owner: self.remote.owner.clone(),
                    repo: self.remote.name.clone(),
                    title: String::new(),
                    key: String::new(),
                    read_only: false,
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            RemoteMsg::DeleteDeployKey(id) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete deploy key?", "Systems using this key lose access to the repository.", "Delete key", true, PendingAction::DeleteDeployKey { owner, repo, id });
                Task::none()
            }
            RemoteMsg::NewSecret => {
                self.open_modal(Modal::Secret(SecretForm {
                    owner: self.remote.owner.clone(),
                    repo: self.remote.name.clone(),
                    name: String::new(),
                    value: String::new(),
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            RemoteMsg::DeleteSecret(name) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete secret?", &format!("Actions workflows can no longer read the secret \"{name}\"."), "Delete secret", true, PendingAction::DeleteSecret { owner, repo, name });
                Task::none()
            }
            RemoteMsg::NewVariable => {
                self.open_modal(Modal::Variable(VariableForm { owner: self.remote.owner.clone(), repo: self.remote.name.clone(), name: String::new(), value: String::new(), editing: false, busy: false, error: None }));
                Task::none()
            }
            RemoteMsg::EditVariable(name, value) => {
                self.open_modal(Modal::Variable(VariableForm { owner: self.remote.owner.clone(), repo: self.remote.name.clone(), name, value, editing: true, busy: false, error: None }));
                Task::none()
            }
            RemoteMsg::DeleteVariable(name) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete variable?", &format!("Actions workflows can no longer read the variable \"{name}\"."), "Delete variable", true, PendingAction::DeleteVariable { owner, repo, name });
                Task::none()
            }
            RemoteMsg::NewBranch => {
                let sha = self
                    .remote
                    .branches
                    .ready()
                    .and_then(|b| b.iter().find(|b| Some(b.name.as_str()) == self.remote.current_ref.as_deref() || Some(b.name.as_str()) == self.remote.repo.ready().map(|r| r.default_branch.as_str())).or_else(|| b.first()))
                    .map(|b| b.commit.sha.clone());
                let Some(sha) = sha else {
                    self.toast(BadgeKind::Warning, "Branch list is not loaded yet.");
                    return Task::none();
                };
                let start = self.remote.current_ref.clone().unwrap_or_else(|| "main".into());
                self.open_modal(Modal::Branch(BranchForm {
                    mode: BranchFormMode::CreateRemote { owner: self.remote.owner.clone(), repo: self.remote.name.clone(), start_sha: sha, start_point: start },
                    name: String::new(),
                    checkout: false,
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            RemoteMsg::DeleteBranch(name) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete remote branch?", &format!("The branch \"{name}\" is deleted on GitHub. Open pull requests using it may be closed."), "Delete branch", true, PendingAction::DeleteRemoteBranch { owner, repo, name });
                Task::none()
            }
            RemoteMsg::RenameBranch(old) => {
                self.open_modal(Modal::Branch(BranchForm { mode: BranchFormMode::Rename(format!("remote:{old}")), name: old, checkout: false, busy: false, error: None }));
                Task::none()
            }
            RemoteMsg::NewTag => {
                let sha = self.remote.branches.ready().and_then(|b| b.iter().find(|b| Some(b.name.as_str()) == self.remote.current_ref.as_deref()).or_else(|| b.first())).map(|b| b.commit.sha.clone());
                let Some(sha) = sha else {
                    self.toast(BadgeKind::Warning, "Load branches first, then create a tag.");
                    return Task::none();
                };
                self.open_modal(Modal::Branch(BranchForm {
                    mode: BranchFormMode::CreateTag { owner: self.remote.owner.clone(), repo: self.remote.name.clone(), start_sha: sha },
                    name: String::new(),
                    checkout: false,
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            RemoteMsg::DeleteTag(name) => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                self.confirm("Delete tag?", &format!("The tag \"{name}\" is deleted on GitHub. Existing releases that use it are kept."), "Delete tag", true, PendingAction::DeleteRemoteTag { owner, repo, name });
                Task::none()
            }
            RemoteMsg::DeleteFile => {
                let Some(fv) = self.remote.file_view.clone() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                let branch = self.remote.current_ref.clone().unwrap_or_default();
                self.confirm("Delete file?", &format!("Deletes {} from {} and creates a commit.", fv.path, if branch.is_empty() { "the default branch" } else { &branch }), "Delete file", true, PendingAction::DeleteRemoteFile {
                    owner,
                    repo,
                    path: fv.path.clone(),
                    sha: fv.sha.clone(),
                    branch,
                });
                Task::none()
            }
            RemoteMsg::NewFile => {
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                let branch = self.remote.current_ref.clone().unwrap_or_default();
                self.open_modal(Modal::Prompt(PromptForm {
                    title: "Create a new file".into(),
                    label: format!("File path in {}/{} ({})", owner, repo, if branch.is_empty() { "default branch" } else { &branch }),
                    value: if self.remote.path.is_empty() { String::new() } else { format!("{}/", self.remote.path) },
                    confirm_label: "Create file".into(),
                    busy: false,
                    error: None,
                    action: PromptAction::NewRemoteFile { owner, repo, branch },
                }));
                Task::none()
            }
            RemoteMsg::UploadFile => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
                let branch = self.remote.current_ref.clone();
                let dir = self.remote.path.clone();
                Task::perform(
                    async move {
                        let picked = crate::update::run_blocking(move || {
                            rfd::FileDialog::new().set_title("Select a file to upload").pick_file()
                        })
                        .await?;
                        let Some(path) = picked else {
                            return Ok(String::new());
                        };
                        let data = tokio::fs::read(&path).await.map_err(|e| format!("Could not read {}: {e}", path.display()))?;
                        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
                        let target = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
                        gh.put_file(&owner, &repo, &target, &format!("Add {target}"), &data, None, branch.as_deref())
                            .await
                            .map_err(|e| e.user_message())?;
                        Ok(format!("Uploaded {target}."))
                    },
                    |r| Message::Remote(RemoteMsg::AdminActionDone(r)),
                )
            }
            RemoteMsg::AdminActionDone(result) => {
                match result {
                    Ok(msg) if msg.is_empty() => Task::none(),
                    Ok(msg) => {
                        self.toast_success(msg);
                        self.update_remote(RemoteMsg::Refresh)
                    }
                    Err(e) => {
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            RemoteMsg::OpenInBrowser => {
                if let Some(repo) = self.remote.repo.ready() {
                    if let Err(e) = crate::util::open_url(&repo.html_url) {
                        self.toast_error(format!("Could not open the browser: {e}"));
                    }
                }
                Task::none()
            }
        }
    }

    /// Returns a GitHub client if the user is signed in (used for account-scoped API calls).
    pub(crate) fn api_client(&self) -> Option<crate::github::GitHub> {
        if self.signed_in() {
            Some(self.github.clone())
        } else {
            None
        }
    }

    fn remote_meta_task(&self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        Task::perform(
            async move {
                let starred = gh.is_starred(&owner, &repo).await.ok();
                let watch = gh.subscription(&owner, &repo).await.ok();
                (starred, watch)
            },
            |(starred, watch)| Message::Remote(RemoteMsg::MetaLoaded { starred, watch }),
        )
    }

    fn remote_load_dir(&mut self, path: String, reload_readme: bool) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        let r#ref = self.remote.current_ref.clone();
        let is_root = path.is_empty();
        let p2 = path.clone();
        self.remote.path = path;
        self.remote.contents = Load::Loading;
        self.remote.loading_contents = true;
        let mut tasks = vec![Task::perform(
            async move {
                gh.contents(&owner, &repo, &p2, r#ref.as_deref()).await.map_err(|e| e.user_message())
            },
            |r| Message::Remote(RemoteMsg::ContentsLoaded(r)),
        )];
        if reload_readme && is_root {
            tasks.push(self.remote_load_readme());
        }
        Task::batch(tasks)
    }

    fn remote_load_readme(&mut self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        let r#ref = self.remote.current_ref.clone();
        self.remote.readme = Load::Loading;
        Task::perform(
            async move {
                let item = gh.readme(&owner, &repo, r#ref.as_deref()).await.map_err(|e| e.user_message())?;
                let Some(item) = item else {
                    return Ok(None);
                };
                let bytes = match item.decoded_content() {
                    Some(b) => b,
                    None => gh.raw_content(&owner, &repo, &item.path, r#ref.as_deref()).await.map_err(|e| e.user_message())?,
                };
                Ok(Some((item.name.clone(), String::from_utf8_lossy(&bytes).into_owned())))
            },
            |r| Message::Remote(RemoteMsg::ReadmeLoaded(r)),
        )
    }

    fn remote_load_commits(&mut self, per_page: u32) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        let r#ref = self.remote.current_ref.clone();
        if self.remote.commits.ready().is_none() {
            self.remote.commits = Load::Loading;
        }
        let append = per_page > 30;
        Task::perform(
            async move { gh.commits(&owner, &repo, r#ref.as_deref(), None, per_page).await.map(|p| p.items).map_err(|e| e.user_message()) },
            move |r| Message::Remote(if append { RemoteMsg::MoreCommitsLoaded(r) } else { RemoteMsg::CommitsLoaded(r) }),
        )
    }

    fn remote_load_issues(&mut self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        let state = self.remote.issues_state.clone();
        let state = if state.is_empty() { "open".to_string() } else { state };
        Task::perform(
            async move { gh.issues(&owner, &repo, &state, None, None, None, "updated", 1).await.map(|p| p.items).map_err(|e| e.user_message()) },
            |r| Message::Remote(RemoteMsg::IssuesLoaded(r)),
        )
    }

    fn remote_load_pulls(&mut self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        let state = self.remote.pulls_state.clone();
        let state = if state.is_empty() { "open".to_string() } else { state };
        Task::perform(
            async move { gh.pulls(&owner, &repo, &state, None, None, 1).await.map(|p| p.items).map_err(|e| e.user_message()) },
            |r| Message::Remote(RemoteMsg::PullsLoaded(r)),
        )
    }

    fn remote_reload_projects(&mut self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        self.remote.projects = Load::Loading;
        Task::perform(
            async move { gh.repo_projects(&owner, &repo).await.map_err(|e| e.user_message()) },
            |r| Message::Remote(RemoteMsg::ProjectsLoaded(r)),
        )
    }

    /// Loads the data for whichever remote tab is currently selected.
    fn ensure_release_choices(&mut self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        let mut tasks = Vec::new();
        if self.remote.tags.ready().is_none() && !self.remote.tags.is_loading() {
            self.remote.tags = Load::Loading;
            let gh2 = gh.clone();
            let (o, r) = (owner.clone(), repo.clone());
            tasks.push(Task::perform(async move { gh2.tags(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::TagsLoaded(r))));
        }
        if self.remote.branches.ready().is_none() && !self.remote.branches.is_loading() {
            self.remote.branches = Load::Loading;
            let gh2 = gh.clone();
            let (o, r) = (owner.clone(), repo.clone());
            tasks.push(Task::perform(async move { gh2.branches(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::BranchesLoaded(r))));
        }
        if self.remote.releases.ready().is_none() && !self.remote.releases.is_loading() {
            self.remote.releases = Load::Loading;
            let (o, r) = (owner, repo);
            tasks.push(Task::perform(async move { gh.releases(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::ReleasesLoaded(r))));
        }
        Task::batch(tasks)
    }

    pub(crate) fn remote_load_tab(&mut self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo) = (self.remote.owner.clone(), self.remote.name.clone());
        match self.remote.tab {
            RemoteTab::Code => self.remote_load_dir(self.remote.path.clone(), true),
            RemoteTab::Commits => {
                let mut tasks = vec![self.remote_load_commits(30)];
                if self.remote.branches.ready().is_none() {
                    self.remote.branches = Load::Loading;
                    let gh2 = gh.clone();
                    let (o, r) = (owner.clone(), repo.clone());
                    tasks.push(Task::perform(async move { gh2.branches(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::BranchesLoaded(r))));
                }
                Task::batch(tasks)
            }
            RemoteTab::Branches => {
                if self.remote.branches.ready().is_none() {
                    self.remote.branches = Load::Loading;
                }
                Task::perform(async move { gh.branches(&owner, &repo).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::BranchesLoaded(r)))
            }
            RemoteTab::Tags => {
                if self.remote.tags.ready().is_none() {
                    self.remote.tags = Load::Loading;
                }
                Task::perform(async move { gh.tags(&owner, &repo).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::TagsLoaded(r)))
            }
            RemoteTab::Issues => {
                if self.remote.issues_state.is_empty() {
                    self.remote.issues_state = "open".into();
                }
                self.remote.issues = Load::Loading;
                self.remote_load_issues()
            }
            RemoteTab::Pulls => {
                if self.remote.pulls_state.is_empty() {
                    self.remote.pulls_state = "open".into();
                }
                self.remote.pulls = Load::Loading;
                self.remote_load_pulls()
            }
            RemoteTab::Actions => {
                let nav = self.navigate_actions_for(&owner, &repo);
                nav
            }
            RemoteTab::Releases => {
                if self.remote.releases.ready().is_none() {
                    self.remote.releases = Load::Loading;
                }
                Task::perform(async move { gh.releases(&owner, &repo).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::ReleasesLoaded(r)))
            }
            RemoteTab::Projects => {
                if self.remote.projects.ready().is_none() {
                    self.remote.projects = Load::Loading;
                }
                Task::perform(async move { gh.repo_projects(&owner, &repo).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::ProjectsLoaded(r)))
            }
            RemoteTab::Settings => {
                let mut tasks = Vec::new();
                self.remote.collaborators = Load::Loading;
                self.remote.webhooks = Load::Loading;
                self.remote.deploy_keys = Load::Loading;
                self.remote.secrets = Load::Loading;
                self.remote.variables = Load::Loading;
                {
                    let gh = gh.clone();
                    let (o, r) = (owner.clone(), repo.clone());
                    tasks.push(Task::perform(async move { gh.collaborators(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::CollaboratorsLoaded(r))));
                }
                {
                    let gh = gh.clone();
                    let (o, r) = (owner.clone(), repo.clone());
                    tasks.push(Task::perform(async move { gh.webhooks(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::WebhooksLoaded(r))));
                }
                {
                    let gh = gh.clone();
                    let (o, r) = (owner.clone(), repo.clone());
                    tasks.push(Task::perform(async move { gh.deploy_keys(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::KeysLoaded(r))));
                }
                {
                    let gh = gh.clone();
                    let (o, r) = (owner.clone(), repo.clone());
                    tasks.push(Task::perform(async move { gh.actions_secrets(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::SecretsLoaded(r))));
                }
                {
                    let (o, r) = (owner.clone(), repo.clone());
                    tasks.push(Task::perform(async move { gh.actions_variables(&o, &r).await.map_err(|e| e.user_message()) }, |r| Message::Remote(RemoteMsg::VariablesLoaded(r))));
                }
                Task::batch(tasks)
            }
        }
    }

    pub(crate) fn navigate_actions_for(&mut self, owner: &str, repo: &str) -> Task<Message> {
        self.actions = ActionsState::for_repo(owner, repo);
        self.actions.workflows = Load::Loading;
        self.actions.runs = Load::Loading;
        let nav = self.navigate(Route::Actions);
        let load = self.update_actions(ActionsMsg::Refresh);
        Task::batch(vec![nav, load])
    }

    // =====================================================================
    // Issue detail overlay
    // =====================================================================

    pub(crate) fn update_issue(&mut self, msg: IssueMsg) -> Task<Message> {
        match msg {
            IssueMsg::Open { owner, repo, number } => {
                let key = format!("{owner}/{repo}#{number}");
                self.issue_view = Some(IssueViewState::new(&owner, &repo, number));
                let gh = self.github.clone();
                Task::perform(async move { load_issue_detail(gh, owner, repo, number).await }, move |r| Message::Issue(IssueMsg::Loaded { key: key.clone(), result: r }))
            }
            IssueMsg::Close => {
                self.issue_view = None;
                Task::none()
            }
            IssueMsg::Refresh => {
                let Some(iv) = &self.issue_view else {
                    return Task::none();
                };
                let (owner, repo, number, key) = (iv.owner.clone(), iv.repo.clone(), iv.number, iv.key());
                let gh = self.github.clone();
                Task::perform(async move { load_issue_detail(gh, owner, repo, number).await }, move |r| Message::Issue(IssueMsg::Loaded { key: key.clone(), result: r }))
            }
            IssueMsg::Loaded { key, result } => {
                if let Some(iv) = self.issue_view.as_mut() {
                    if iv.key() == key {
                        if let Ok(data) = &result {
                            if !iv.editing_title {
                                iv.title_input = data.issue.title.clone();
                            }
                            if !iv.editing_body {
                                iv.body_input = data.issue.body_text().to_string();
                            }
                        }
                        iv.detail = Load::from_result(result);
                    }
                }
                Task::none()
            }
            IssueMsg::CommentText(v) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.comment_text = v;
                }
                Task::none()
            }
            IssueMsg::SubmitComment => {
                let Some((owner, repo, number, body, busy)) = self.issue_view.as_ref().map(|iv| (iv.owner.clone(), iv.repo.clone(), iv.number, iv.comment_text.trim().to_string(), iv.busy)) else {
                    return Task::none();
                };
                if busy || body.is_empty() {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.busy = true;
                }
                Task::perform(
                    async move {
                        gh.create_issue_comment(&owner, &repo, number, &body).await.map(|_| "Comment posted.".to_string()).map_err(|e| e.user_message())
                    },
                    |r| Message::Issue(IssueMsg::ActionDone(r)),
                )
            }
            IssueMsg::ToggleCommentEdit(id, body) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.editing_comment = Some((id, body));
                }
                Task::none()
            }
            IssueMsg::EditingCommentText(v) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    if let Some((_, b)) = iv.editing_comment.as_mut() {
                        *b = v;
                    }
                }
                Task::none()
            }
            IssueMsg::SaveCommentEdit => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let Some((id, body)) = iv.editing_comment.clone() else {
                    return Task::none();
                };
                if body.trim().is_empty() {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo) = (iv.owner.clone(), iv.repo.clone());
                Task::perform(
                    async move { gh.update_issue_comment(&owner, &repo, id, body.trim()).await.map(|_| "Comment updated.".to_string()).map_err(|e| e.user_message()) },
                    |r| Message::Issue(IssueMsg::ActionDone(r)),
                )
            }
            IssueMsg::CancelCommentEdit => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.editing_comment = None;
                }
                Task::none()
            }
            IssueMsg::DeleteComment(id) => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let (owner, repo) = (iv.owner.clone(), iv.repo.clone());
                self.confirm("Delete comment?", "The comment is permanently removed from the issue.", "Delete comment", true, PendingAction::DeleteComment { owner, repo, comment_id: id, thread_key: None });
                Task::none()
            }
            IssueMsg::StartEditTitle => {
                if let Some(iv) = self.issue_view.as_mut() {
                    if let Some(d) = iv.detail.ready() {
                        iv.title_input = d.issue.title.clone();
                        iv.editing_title = true;
                    }
                }
                Task::none()
            }
            IssueMsg::TitleInput(v) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.title_input = v;
                }
                Task::none()
            }
            IssueMsg::SaveTitle => self.issue_patch(json!({ "title": self.issue_view.as_ref().map(|iv| iv.title_input.trim().to_string()).unwrap_or_default() }), Some("Title updated.")),
            IssueMsg::CancelTitle => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.editing_title = false;
                }
                Task::none()
            }
            IssueMsg::StartEditBody => {
                if let Some(iv) = self.issue_view.as_mut() {
                    if let Some(d) = iv.detail.ready() {
                        iv.body_input = d.issue.body_text().to_string();
                        iv.editing_body = true;
                    }
                }
                Task::none()
            }
            IssueMsg::BodyInput(v) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.body_input = v;
                }
                Task::none()
            }
            IssueMsg::SaveBody => {
                let body = self.issue_view.as_ref().map(|iv| iv.body_input.clone()).unwrap_or_default();
                self.issue_patch(json!({ "body": body }), Some("Description updated."))
            }
            IssueMsg::CancelBody => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.editing_body = false;
                }
                Task::none()
            }
            IssueMsg::ToggleState => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let Some(d) = iv.detail.ready() else {
                    return Task::none();
                };
                let open = d.issue.state == "open";
                let patch = if open {
                    json!({ "state": "closed", "state_reason": "completed" })
                } else {
                    json!({ "state": "open" })
                };
                self.issue_patch(patch, Some(if open { "Issue closed." } else { "Issue reopened." }))
            }
            IssueMsg::ToggleLabelPicker => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.label_picker = !iv.label_picker;
                }
                Task::none()
            }
            IssueMsg::ToggleLabel(name) => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let Some(d) = iv.detail.ready() else {
                    return Task::none();
                };
                let mut names: Vec<String> = d.issue.labels.iter().map(|l| l.name.clone()).collect();
                if let Some(pos) = names.iter().position(|n| n == &name) {
                    names.remove(pos);
                } else {
                    names.push(name);
                }
                self.issue_patch(json!({ "labels": names }), Some("Labels updated."))
            }
            IssueMsg::NewLabelName(v) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.new_label_name = v;
                }
                Task::none()
            }
            IssueMsg::NewLabelColor(v) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.new_label_color = v;
                }
                Task::none()
            }
            IssueMsg::CreateLabel => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let name = iv.new_label_name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                let (owner, repo) = (iv.owner.clone(), iv.repo.clone());
                let color = iv.new_label_color.clone();
                Task::perform(
                    async move { gh.create_label(&owner, &repo, &name, &color, "").await.map(|_| format!("Label \"{name}\" created.")).map_err(|e| e.user_message()) },
                    |r| Message::Issue(IssueMsg::ActionDone(r)),
                )
            }
            IssueMsg::AssigneeInput(v) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.assignee_input = v;
                }
                Task::none()
            }
            IssueMsg::AssignSelf => {
                let login = self.login_name();
                self.issue_add_assignees(vec![login])
            }
            IssueMsg::AssignUser => {
                let input = self.issue_view.as_ref().map(|iv| iv.assignee_input.clone()).unwrap_or_default();
                let users: Vec<String> = input.split(|c| c == ',' || c == ' ').map(|s| s.trim().trim_start_matches('@').to_string()).filter(|s| !s.is_empty()).collect();
                if users.is_empty() {
                    return Task::none();
                }
                self.issue_add_assignees(users)
            }
            IssueMsg::RemoveAssignee(login) => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let Some(d) = iv.detail.ready() else {
                    return Task::none();
                };
                let names: Vec<String> = d
                    .issue
                    .assignees
                    .iter()
                    .map(|u| u.login.clone())
                    .filter(|n| !n.eq_ignore_ascii_case(&login))
                    .collect();
                self.issue_patch(json!({ "assignees": names }), Some("Assignee removed."))
            }
            IssueMsg::ClearAssignees => self.issue_patch(json!({ "assignees": [] }), Some("Assignees cleared.")),
            IssueMsg::SetMilestone(number) => {
                let patch = match number {
                    Some(n) => json!({ "milestone": n }),
                    None => json!({ "milestone": serde_json::Value::Null }),
                };
                self.issue_patch(patch, Some("Milestone updated."))
            }
            IssueMsg::AddReaction(content) => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo, number) = (iv.owner.clone(), iv.repo.clone(), iv.number);
                Task::perform(
                    async move { gh.add_issue_reaction(&owner, &repo, number, &content).await.map(|_| "Reaction added.".to_string()).map_err(|e| e.user_message()) },
                    |r| Message::Issue(IssueMsg::ActionDone(r)),
                )
            }
            IssueMsg::RemoveReaction(id) => {
                let Some(iv) = self.issue_view.as_ref() else {
                    return Task::none();
                };
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo, number) = (iv.owner.clone(), iv.repo.clone(), iv.number);
                Task::perform(
                    async move { gh.delete_issue_reaction(&owner, &repo, number, id).await.map(|_| "Reaction removed.".to_string()).map_err(|e| e.user_message()) },
                    |r| Message::Issue(IssueMsg::ActionDone(r)),
                )
            }
            IssueMsg::ActionDone(result) => {
                if let Some(iv) = self.issue_view.as_mut() {
                    iv.busy = false;
                    match &result {
                        Ok(_) => {
                            iv.editing_title = false;
                            iv.editing_body = false;
                            iv.editing_comment = None;
                            iv.new_label_name.clear();
                        }
                        Err(e) => iv.error = Some(e.clone()),
                    }
                }
                match result {
                    Ok(msg) => self.toast_success(msg),
                    Err(e) => self.toast_error(e),
                }
                if self.issue_view.is_some() {
                    self.update_issue(IssueMsg::Refresh)
                } else {
                    Task::none()
                }
            }
            IssueMsg::OpenLinked(repo_full, number) => {
                if let Some((owner, repo)) = repo_full.split_once('/') {
                    self.open_issue(owner, repo, number)
                } else if let Some(iv) = &self.issue_view {
                    let (owner, repo) = (iv.owner.clone(), iv.repo.clone());
                    self.open_issue(&owner, &repo, number)
                } else {
                    Task::none()
                }
            }
            IssueMsg::OpenInBrowser => {
                if let Some(url) = self.issue_view.as_ref().and_then(|iv| iv.detail.ready()).map(|d| d.issue.html_url.clone()) {
                    if let Err(e) = crate::util::open_url(&url) {
                        self.toast_error(format!("Could not open the browser: {e}"));
                    }
                }
                Task::none()
            }
            IssueMsg::UseRepo(owner, repo) => self.open_remote_repo(&owner, &repo),
        }
    }

    fn issue_patch(&mut self, patch: serde_json::Value, ok_message: Option<&'static str>) -> Task<Message> {
        let Some((owner, repo, number, busy)) = self.issue_view.as_ref().map(|iv| (iv.owner.clone(), iv.repo.clone(), iv.number, iv.busy)) else {
            return Task::none();
        };
        if busy {
            return Task::none();
        }
        let Some(gh) = self.api_client() else {
            self.toast_error("Sign in to change issues.");
            return Task::none();
        };
        if let Some(iv) = self.issue_view.as_mut() {
            iv.busy = true;
            iv.error = None;
        }
        Task::perform(
            async move {
                gh.update_issue(&owner, &repo, number, patch).await.map(|_| ok_message.unwrap_or("Issue updated.").to_string()).map_err(|e| e.user_message())
            },
            |r| Message::Issue(IssueMsg::ActionDone(r)),
        )
    }

    fn issue_add_assignees(&mut self, add: Vec<String>) -> Task<Message> {
        let Some(iv) = self.issue_view.as_ref() else {
            return Task::none();
        };
        let Some(d) = iv.detail.ready() else {
            return Task::none();
        };
        let mut names: Vec<String> = d.issue.assignees.iter().map(|u| u.login.clone()).collect();
        for a in add {
            if !names.iter().any(|n| n.eq_ignore_ascii_case(&a)) {
                names.push(a);
            }
        }
        self.issue_patch(json!({ "assignees": names }), Some("Assignees updated."))
    }

    // =====================================================================
    // Pull request detail overlay
    // =====================================================================

    pub(crate) fn update_pull(&mut self, msg: PullMsg) -> Task<Message> {
        match msg {
            PullMsg::Open { owner, repo, number } => {
                let key = format!("{owner}/{repo}#{number}");
                let merge_method = self.settings.merge_method;
                self.pull_view = Some(PullViewState::new(&owner, &repo, number, merge_method));
                let gh = self.github.clone();
                Task::batch(vec![
                    Task::perform(async move { load_pull_detail(gh, owner, repo, number).await }, move |r| Message::Pull(PullMsg::Loaded { key: key.clone(), result: r })),
                    self.pull_threads_task(),
                ])
            }
            PullMsg::Close => {
                self.pull_view = None;
                Task::none()
            }
            PullMsg::Refresh => {
                let Some(pv) = &self.pull_view else {
                    return Task::none();
                };
                let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
                let gh = self.github.clone();
                Task::batch(vec![
                    Task::perform(async move { load_pull_detail(gh, owner, repo, number).await }, move |r| Message::Pull(PullMsg::Loaded { key: key.clone(), result: r })),
                    self.pull_threads_task(),
                ])
            }
            PullMsg::Loaded { key, result } => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if pv.key() == key {
                        if let Ok(d) = &result {
                            if !pv.editing_title {
                                pv.title_input = d.pr.title.clone();
                            }
                            if !pv.editing_body {
                                pv.body_input = d.pr.body_text().to_string();
                            }
                            if pv.selected_file >= d.files.len() {
                                pv.selected_file = 0;
                            }
                        }
                        pv.detail = Load::from_result(result);
                    }
                }
                Task::none()
            }
            PullMsg::ThreadsLoaded { key, result } => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if pv.key() == key {
                        pv.threads = Load::from_result(result);
                    }
                }
                Task::none()
            }
            PullMsg::SetTab(tab) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.tab = tab;
                }
                Task::none()
            }
            PullMsg::CommentText(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.comment_text = v;
                }
                Task::none()
            }
            PullMsg::SubmitComment => {
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let body = pv.comment_text.trim().to_string();
                if body.is_empty() || pv.busy {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
                if let Some(p) = self.pull_view.as_mut() {
                    p.busy = true;
                }
                Task::perform(
                    async move { gh.create_issue_comment(&owner, &repo, number, &body).await.map(|_| "Comment posted.".to_string()).map_err(|e| e.user_message()) },
                    move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                )
            }
            PullMsg::ReviewBody(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.review_body = v;
                }
                Task::none()
            }
            PullMsg::ReviewAction(action) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.review_content.perform(action);
                    pv.review_body = pv.review_content.text();
                }
                Task::none()
            }
            PullMsg::SetReviewEvent(ev) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.review_event = ev;
                }
                Task::none()
            }
            PullMsg::SubmitReview => {
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                if pv.busy {
                    return Task::none();
                }
                let event = pv.review_event.clone();
                let body = pv.review_body.trim().to_string();
                let mut comments: Vec<serde_json::Value> = Vec::new();
                for pending in &pv.pending_review {
                    if !pending.body.trim().is_empty() {
                        comments.push(pending.to_json());
                    }
                }
                if let Some(inline) = &pv.inline {
                    if !inline.body.trim().is_empty() {
                        let pending = crate::review::PendingReviewComment {
                            path: inline.path.clone(),
                            line: inline.line,
                            start_line: crate::review::parse_start_line(&inline.start_line_input, inline.line),
                            side: inline.side.clone(),
                            body: inline.body.clone(),
                            suggestion: inline.suggestion,
                        };
                        comments.push(pending.to_json());
                    }
                }
                if event == "COMMENT" && body.is_empty() && comments.is_empty() {
                    self.toast(BadgeKind::Warning, "Write a review comment or add an inline comment before submitting.");
                    return Task::none();
                }
                let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
                if let Some(p) = self.pull_view.as_mut() {
                    p.busy = true;
                }
                Task::perform(
                    async move {
                        let comment_count = comments.len();
                        gh.create_review(&owner, &repo, number, &event, &body, comments)
                            .await
                            .map(|_| {
                                let label = match event.as_str() {
                                    "APPROVE" => "Review submitted: approved.",
                                    "REQUEST_CHANGES" => "Review submitted: changes requested.",
                                    _ => "Review submitted.",
                                };
                                if comment_count > 0 { format!("{label} {comment_count} inline comment(s) included.") } else { label.to_string() }
                            })
                            .map_err(|e| e.user_message())
                    },
                    move |r| Message::Pull(PullMsg::ReviewSubmitted { key: key.clone(), message: r }),
                )
            }
            PullMsg::ReviewSubmitted { key, message } => {
                let matches = self.pull_view.as_ref().map(|pv| pv.key() == key).unwrap_or(false);
                if let Some(pv) = self.pull_view.as_mut() {
                    if pv.key() == key {
                        pv.busy = false;
                        match &message {
                            Ok(_) => {
                                pv.pending_review.clear();
                                pv.inline = None;
                                pv.review_body.clear();
                                pv.review_content = iced::widget::text_editor::Content::new();
                            }
                            Err(e) => pv.error = Some(e.clone()),
                        }
                    }
                }
                match message {
                    Ok(msg) => self.toast_success(msg),
                    Err(e) => self.toast_error(e),
                }
                if matches {
                    self.update_pull(PullMsg::Refresh)
                } else {
                    Task::none()
                }
            }
            PullMsg::OpenInline { path, line, side } => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.inline = Some(InlineCommentForm::new(path, line, side, String::new(), String::new(), false));
                }
                Task::none()
            }
            PullMsg::OpenInlineSuggestion { path, line, side, line_text } => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.inline = Some(InlineCommentForm::new(path, line, side, line_text.clone(), line_text, true));
                }
                Task::none()
            }
            PullMsg::InlineBody(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some(inline) = pv.inline.as_mut() {
                        inline.body = v;
                    }
                }
                Task::none()
            }
            PullMsg::InlineAction(action) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some(inline) = pv.inline.as_mut() {
                        inline.content.perform(action);
                        inline.body = inline.content.text();
                    }
                }
                Task::none()
            }
            PullMsg::InlineStartLine(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some(inline) = pv.inline.as_mut() {
                        inline.start_line_input = v;
                    }
                }
                Task::none()
            }
            PullMsg::ToggleInlineSuggestion => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some(inline) = pv.inline.as_mut() {
                        inline.suggestion = !inline.suggestion;
                        if inline.suggestion && inline.body.trim().is_empty() && !inline.line_text.is_empty() {
                            inline.body = inline.line_text.clone();
                            inline.content = iced::widget::text_editor::Content::with_text(&inline.body);
                        }
                    }
                }
                Task::none()
            }
            PullMsg::QueueInline => {
                let mut queued = false;
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some(inline) = pv.inline.take() {
                        if !inline.body.trim().is_empty() {
                            pv.pending_review.push(crate::review::PendingReviewComment {
                                path: inline.path,
                                line: inline.line,
                                start_line: crate::review::parse_start_line(&inline.start_line_input, inline.line),
                                side: inline.side,
                                body: inline.body.trim().to_string(),
                                suggestion: inline.suggestion,
                            });
                            queued = true;
                        } else {
                            pv.inline = Some(inline);
                        }
                    }
                }
                if queued {
                    self.toast(BadgeKind::Info, "Comment added to the pending review.");
                }
                Task::none()
            }
            PullMsg::RemovePendingComment(i) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if i < pv.pending_review.len() {
                        pv.pending_review.remove(i);
                    }
                }
                Task::none()
            }
            PullMsg::DiscardPendingReview => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.pending_review.clear();
                }
                self.toast(BadgeKind::Info, "Pending review comments discarded.");
                Task::none()
            }
            PullMsg::CancelInline => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.inline = None;
                }
                Task::none()
            }
            PullMsg::SubmitInline => {
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let Some((path, line, side, body, start_line_input, suggestion)) = pv.inline.as_ref().map(|i| {
                    (
                        i.path.clone(),
                        i.line,
                        i.side.clone(),
                        i.body.clone(),
                        i.start_line_input.clone(),
                        i.suggestion,
                    )
                }) else {
                    return Task::none();
                };
                if body.trim().is_empty() {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let Some(d) = pv.detail.ready() else {
                    return Task::none();
                };
                let commit_id = d.pr.head.sha.clone();
                if commit_id.is_empty() {
                    self.toast_error("The pull request head commit is unknown; refresh and try again.");
                    return Task::none();
                }
                let start_line = crate::review::parse_start_line(&start_line_input, line);
                let pending = crate::review::PendingReviewComment {
                    path: path.clone(),
                    line,
                    start_line,
                    side: side.clone(),
                    body,
                    suggestion,
                };
                let rendered = pending.rendered_body();
                let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
                Task::perform(
                    async move {
                        gh.create_review_comment(&owner, &repo, number, &rendered, &commit_id, &path, line, &side, start_line)
                            .await
                            .map(|_| "Inline comment added.".to_string())
                            .map_err(|e| e.user_message())
                    },
                    move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                )
            }
            PullMsg::ReplyStart(comment_id, _author, body) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.reply_to = Some((comment_id, body));
                }
                Task::none()
            }
            PullMsg::ReplyBody(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some((_, b)) = pv.reply_to.as_mut() {
                        *b = v;
                    }
                }
                Task::none()
            }
            PullMsg::CancelReply => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.reply_to = None;
                }
                Task::none()
            }
            PullMsg::SubmitReply => {
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let Some((comment_id, body)) = pv.reply_to.clone() else {
                    return Task::none();
                };
                if body.trim().is_empty() {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
                Task::perform(
                    async move { gh.reply_review_comment(&owner, &repo, number, comment_id, body.trim()).await.map(|_| "Reply posted.".to_string()).map_err(|e| e.user_message()) },
                    move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                )
            }
            PullMsg::EditReviewComment(id, body) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.editing_comment = Some((id, body));
                }
                Task::none()
            }
            PullMsg::DeleteReviewComment(id) => {
                let (owner, repo, key) = match &self.pull_view {
                    Some(pv) => (pv.owner.clone(), pv.repo.clone(), pv.key()),
                    None => return Task::none(),
                };
                let _ = key;
                self.confirm("Delete review comment?", "The comment is permanently removed from the pull request.", "Delete comment", true, PendingAction::DeleteReviewComment { owner, repo, comment_id: id });
                Task::none()
            }
            PullMsg::SaveReviewComment(id, body) => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let (owner, repo, key) = (pv.owner.clone(), pv.repo.clone(), pv.key());
                if body.trim().is_empty() {
                    return Task::none();
                }
                Task::perform(
                    async move { gh.update_review_comment(&owner, &repo, id, body.trim()).await.map(|_| "Review comment updated.".to_string()).map_err(|e| e.user_message()) },
                    move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                )
            }
            PullMsg::ResolveThread(thread_id, resolved) => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let key = pv.key();
                let (owner, repo, number) = (pv.owner.clone(), pv.repo.clone(), pv.number);
                let gh2 = gh.clone();
                let key2 = key.clone();
                let (o2, r2) = (owner.clone(), repo.clone());
                Task::batch(vec![
                    Task::perform(
                        async move { gh.resolve_review_thread(&thread_id, resolved).await.map(|_| if resolved { "Conversation resolved.".to_string() } else { "Conversation reopened.".to_string() }).map_err(|e| e.user_message()) },
                        move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                    ),
                    Task::perform(
                        async move { gh2.review_threads(&o2, &r2, number).await.map_err(|e| e.user_message()) },
                        move |r| Message::Pull(PullMsg::ThreadsLoaded { key: key2.clone(), result: r }),
                    ),
                ])
            }
            PullMsg::ToggleDraft => {
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let Some(d) = pv.detail.ready() else {
                    return Task::none();
                };
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let node_id = d.pr.node_id.clone();
                let draft = !d.pr.is_draft();
                let key = pv.key();
                Task::perform(
                    async move { gh.set_pull_request_draft(&node_id, draft).await.map(|_| if draft { "Marked as draft.".to_string() } else { "Marked as ready for review.".to_string() }).map_err(|e| e.user_message()) },
                    move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                )
            }
            PullMsg::ToggleState => {
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let Some(d) = pv.detail.ready() else {
                    return Task::none();
                };
                if d.pr.is_merged() {
                    self.toast(BadgeKind::Info, "Merged pull requests cannot be reopened here.");
                    return Task::none();
                }
                if d.pr.state == "open" {
                    let (owner, repo, number) = (pv.owner.clone(), pv.repo.clone(), pv.number);
                    self.confirm("Close pull request?", "You can reopen it later. The source branch is not deleted.", "Close pull request", true, PendingAction::ClosePull { owner, repo, number });
                    Task::none()
                } else {
                    self.pull_patch(json!({ "state": "open" }), "Pull request reopened.")
                }
            }
            PullMsg::ToggleMergeMethod(m) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.merge_method = m;
                }
                Task::none()
            }
            PullMsg::MergeTitle(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.merge_title = v;
                }
                Task::none()
            }
            PullMsg::MergeMessage(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.merge_message = v;
                }
                Task::none()
            }
            PullMsg::Merge => {
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                if pv.busy {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
                let method = pv.merge_method.api_value().to_string();
                let title = pv.merge_title.trim().to_string();
                let message = pv.merge_message.trim().to_string();
                let sha = pv.detail.ready().map(|d| d.pr.head.sha.clone()).unwrap_or_default();
                if let Some(p) = self.pull_view.as_mut() {
                    p.busy = true;
                }
                Task::perform(
                    async move {
                        gh.merge_pull(&owner, &repo, number, &method, Some(title.as_str()), Some(message.as_str()), Some(sha.as_str()))
                            .await
                            .map(|v| v.get("message").and_then(|m| m.as_str()).unwrap_or("Pull request merged.").to_string())
                            .map_err(|e| e.user_message())
                    },
                    move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                )
            }
            PullMsg::UpdateBranch => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let Some(pv) = self.pull_view.as_ref() else {
                    return Task::none();
                };
                let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
                Task::perform(
                    async move { gh.update_pull_branch(&owner, &repo, number, None).await.map(|_| "Branch updated from base.".to_string()).map_err(|e| e.user_message()) },
                    move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
                )
            }
            PullMsg::StartEditTitle => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some(d) = pv.detail.ready() {
                        pv.title_input = d.pr.title.clone();
                        pv.editing_title = true;
                    }
                }
                Task::none()
            }
            PullMsg::TitleInput(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.title_input = v;
                }
                Task::none()
            }
            PullMsg::SaveTitle => {
                let title = self.pull_view.as_ref().map(|pv| pv.title_input.trim().to_string()).unwrap_or_default();
                if title.is_empty() {
                    return Task::none();
                }
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.editing_title = false;
                }
                self.pull_patch(json!({ "title": title }), "Title updated.")
            }
            PullMsg::CancelTitle => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.editing_title = false;
                }
                Task::none()
            }
            PullMsg::StartEditBody => {
                if let Some(pv) = self.pull_view.as_mut() {
                    if let Some(d) = pv.detail.ready() {
                        pv.body_input = d.pr.body_text().to_string();
                        pv.editing_body = true;
                    }
                }
                Task::none()
            }
            PullMsg::BodyInput(v) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.body_input = v;
                }
                Task::none()
            }
            PullMsg::SaveBody => {
                let body = self.pull_view.as_ref().map(|pv| pv.body_input.clone()).unwrap_or_default();
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.editing_body = false;
                }
                self.pull_patch(json!({ "body": body }), "Description updated.")
            }
            PullMsg::CancelBody => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.editing_body = false;
                }
                Task::none()
            }
            PullMsg::SelectFile(i) => {
                if let Some(pv) = self.pull_view.as_mut() {
                    pv.selected_file = i;
                }
                Task::none()
            }
            PullMsg::ActionDone { key, message } => {
                let matches = self.pull_view.as_ref().map(|pv| pv.key() == key).unwrap_or(false);
                if let Some(pv) = self.pull_view.as_mut() {
                    if pv.key() == key {
                        pv.busy = false;
                        match &message {
                            Ok(_) => {
                                pv.inline = None;
                                pv.reply_to = None;
                                pv.editing_comment = None;
                            }
                            Err(e) => pv.error = Some(e.clone()),
                        }
                    }
                }
                match message {
                    Ok(msg) => self.toast_success(msg),
                    Err(e) => self.toast_error(e),
                }
                if matches {
                    self.update_pull(PullMsg::Refresh)
                } else {
                    Task::none()
                }
            }
            PullMsg::OpenIssueRef { number } => {
                if let Some(pv) = &self.pull_view {
                    let (owner, repo) = (pv.owner.clone(), pv.repo.clone());
                    self.open_issue(&owner, &repo, number)
                } else {
                    Task::none()
                }
            }
            PullMsg::OpenInBrowser => {
                if let Some(url) = self.pull_view.as_ref().and_then(|pv| pv.detail.ready()).map(|d| d.pr.html_url.clone()) {
                    if let Err(e) = crate::util::open_url(&url) {
                        self.toast_error(format!("Could not open the browser: {e}"));
                    }
                }
                Task::none()
            }
            PullMsg::OpenRun { owner, repo, run_id } => {
                self.pull_view = None;
                self.actions = ActionsState::for_repo(&owner, &repo);
                let nav = self.navigate(Route::Actions);
                let open = self.update_actions(ActionsMsg::OpenRun(run_id));
                Task::batch(vec![nav, open])
            }
        }
    }

    fn pull_threads_task(&self) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let Some(pv) = &self.pull_view else {
            return Task::none();
        };
        let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
        Task::perform(
            async move { gh.review_threads(&owner, &repo, number).await.map_err(|e| e.user_message()) },
            move |r| Message::Pull(PullMsg::ThreadsLoaded { key: key.clone(), result: r }),
        )
    }

    fn pull_patch(&mut self, patch: serde_json::Value, ok_message: &'static str) -> Task<Message> {
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let Some(pv) = self.pull_view.as_ref() else {
            return Task::none();
        };
        let (owner, repo, number, key) = (pv.owner.clone(), pv.repo.clone(), pv.number, pv.key());
        Task::perform(
            async move { gh.update_pull(&owner, &repo, number, patch).await.map(|_| ok_message.to_string()).map_err(|e| e.user_message()) },
            move |r| Message::Pull(PullMsg::ActionDone { key: key.clone(), message: r }),
        )
    }
}

/// Loads the full issue view model (issue, comments, timeline, reactions, labels, milestones).
pub(crate) async fn load_issue_detail(gh: crate::github::GitHub, owner: String, repo: String, number: u64) -> Result<IssueDetailData, String> {
    let issue = gh.issue(&owner, &repo, number).await.map_err(|e| e.user_message())?;
    let comments = gh.issue_comments(&owner, &repo, number).await.unwrap_or_default();
    let timeline = gh.issue_timeline(&owner, &repo, number).await.unwrap_or_default();
    let reactions = gh.issue_reactions(&owner, &repo, number).await.unwrap_or_default();
    let labels_all = gh.labels(&owner, &repo).await.unwrap_or_default();
    let milestones = gh.milestones(&owner, &repo).await.unwrap_or_default();
    Ok(IssueDetailData { issue, comments, timeline, reactions, labels_all, milestones })
}

/// Loads the full pull request view model.
pub(crate) async fn load_pull_detail(gh: crate::github::GitHub, owner: String, repo: String, number: u64) -> Result<PullDetailData, String> {
    let pr = gh.pull(&owner, &repo, number).await.map_err(|e| e.user_message())?;
    let files = gh.pull_files(&owner, &repo, number).await.unwrap_or_default();
    let commits = gh.pull_commits(&owner, &repo, number).await.unwrap_or_default();
    let reviews = gh.pull_reviews(&owner, &repo, number).await.unwrap_or_default();
    let review_comments = gh.pull_review_comments(&owner, &repo, number).await.unwrap_or_default();
    let workflows = gh.pull_request_workflow_runs(&owner, &repo, number).await.unwrap_or_default();
    Ok(PullDetailData { pr, files, commits, reviews, review_comments, workflows })
}

/// Extracts `owner/name` from a GitHub web or API URL.
pub(crate) fn url_to_repo(url: &str) -> Option<(String, String)> {
    let rest = url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("github.com/")
        .trim_start_matches("api.github.com/repos/");
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let name = parts.next()?.trim_end_matches(".git");
    if owner.is_empty() || name.is_empty() {
        return None;
    }
    Some((owner.to_string(), name.to_string()))
}

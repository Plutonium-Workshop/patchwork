//! Update handlers: global issue / pull lists, Actions, notifications, search, profiles, orgs,
//! gists, developer activity and application updates.

use crate::app::App;
use crate::github::types::*;
use crate::message::Message;
use crate::state::*;
use iced::Task;
use std::path::PathBuf;
use std::time::Instant;

impl App {
    // =====================================================================
    // Global issues list (Search API)
    // =====================================================================

    fn issues_query(&self) -> String {
        let state = match self.issues.filter {
            ListFilter::Open => "is:open",
            ListFilter::Closed => "is:closed",
            ListFilter::All => "",
        };
        let extra = self.issues.query.trim();
        format!("is:issue {state} {extra}").trim().to_string()
    }

    fn issues_task(&self, page: u32, append: bool) -> Task<Message> {
        let gh = self.github.clone();
        let q = self.issues_query();
        Task::perform(
            async move { gh.search_issues(&q, Some("updated"), page).await.map_err(|e| e.user_message()) },
            move |result| Message::Issues(IssuesMsg::Loaded { page, append, result }),
        )
    }

    pub(crate) fn update_issues(&mut self, msg: IssuesMsg) -> Task<Message> {
        match msg {
            IssuesMsg::Refresh => {
                if !self.signed_in() {
                    self.issues.items = Load::Failed("Sign in to see issues assigned to you or matching your filters.".into());
                    return Task::none();
                }
                self.issues.page = 1;
                self.issues.loaded_account = Some(self.login_name());
                self.issues.items = Load::Loading;
                self.issues_task(1, false)
            }
            IssuesMsg::SetFilter(f) => {
                self.issues.filter = f;
                self.update_issues(IssuesMsg::Refresh)
            }
            IssuesMsg::Query(q) => {
                self.issues.query = q;
                Task::none()
            }
            IssuesMsg::Search => self.update_issues(IssuesMsg::Refresh),
            IssuesMsg::Loaded { page, append, result } => {
                match result {
                    Ok((total, items)) => {
                        self.issues.total = total;
                        self.issues.page = page;
                        if append {
                            if let Some(list) = self.issues.items.ready_mut() {
                                list.extend(items);
                            }
                        } else {
                            self.issues.items = Load::Ready(items);
                        }
                    }
                    Err(e) => {
                        if append {
                            self.toast_error(e);
                        } else {
                            self.issues.items = Load::Failed(e);
                        }
                    }
                }
                Task::none()
            }
            IssuesMsg::LoadMore => {
                if self.issues.items.is_loading() {
                    return Task::none();
                }
                let next = self.issues.page + 1;
                let loaded = self.issues.items.ready().map(|v| v.len()).unwrap_or(0) as u64;
                if loaded >= self.issues.total {
                    return Task::none();
                }
                self.issues_task(next, true)
            }
            IssuesMsg::NewIssue { owner, repo } => {
                if !self.signed_in() {
                    self.toast(BadgeKind::Warning, "Sign in to create issues.");
                    return Task::none();
                }
                self.open_modal(Modal::NewIssue(NewIssueForm {
                    owner: owner.clone(),
                    repo: repo.clone(),
                    title: String::new(),
                    body: String::new(),
                    labels_input: String::new(),
                    assignee: String::new(),
                    busy: false,
                    error: None,
                    templates: Vec::new(),
                    template_loading: true,
                }));
                let gh = self.github.clone();
                Task::perform(async move { load_issue_templates(gh, owner, repo).await }, |r| Message::Modal(ModalMsg::IssueTemplatesLoaded(r)))
            }
            IssuesMsg::OpenIssue { owner, repo, number } => self.open_issue(&owner, &repo, number),
            IssuesMsg::OpenRepo(full) => {
                if let Some((o, n)) = full.split_once('/') {
                    self.open_remote_repo(o, n)
                } else {
                    Task::none()
                }
            }
        }
    }

    // =====================================================================
    // Global pull requests list (Search API)
    // =====================================================================

    fn pulls_query(&self) -> String {
        self.pulls.filter.qualifier(&self.login_name())
    }

    fn pulls_task(&self, page: u32, append: bool) -> Task<Message> {
        let gh = self.github.clone();
        let q = self.pulls_query();
        Task::perform(
            async move { gh.search_issues(&q, Some("updated"), page).await.map_err(|e| e.user_message()) },
            move |result| Message::Pulls(PullsMsg::Loaded { page, append, result }),
        )
    }

    pub(crate) fn update_pulls(&mut self, msg: PullsMsg) -> Task<Message> {
        match msg {
            PullsMsg::Refresh => {
                if !self.signed_in() {
                    self.pulls.items = Load::Failed("Sign in to see pull requests that involve you.".into());
                    return Task::none();
                }
                self.pulls.page = 1;
                self.pulls.loaded_account = Some(self.login_name());
                self.pulls.items = Load::Loading;
                self.pulls_task(1, false)
            }
            PullsMsg::SetFilter(f) => {
                self.pulls.filter = f;
                self.update_pulls(PullsMsg::Refresh)
            }
            PullsMsg::Loaded { page, append, result } => {
                match result {
                    Ok((total, items)) => {
                        self.pulls.total = total;
                        self.pulls.page = page;
                        if append {
                            if let Some(list) = self.pulls.items.ready_mut() {
                                list.extend(items);
                            }
                        } else {
                            self.pulls.items = Load::Ready(items);
                        }
                    }
                    Err(e) => {
                        if append {
                            self.toast_error(e);
                        } else {
                            self.pulls.items = Load::Failed(e);
                        }
                    }
                }
                Task::none()
            }
            PullsMsg::LoadMore => {
                if self.pulls.items.is_loading() {
                    return Task::none();
                }
                let next = self.pulls.page + 1;
                let loaded = self.pulls.items.ready().map(|v| v.len()).unwrap_or(0) as u64;
                if loaded >= self.pulls.total {
                    return Task::none();
                }
                self.pulls_task(next, true)
            }
            PullsMsg::NewPull { owner, repo } => {
                if !self.signed_in() {
                    self.toast(BadgeKind::Warning, "Sign in to create pull requests.");
                    return Task::none();
                }
                self.open_modal(Modal::NewPull(NewPullForm {
                    owner: owner.clone(),
                    repo: repo.clone(),
                    title: String::new(),
                    body: String::new(),
                    head: String::new(),
                    base: String::new(),
                    draft: false,
                    busy: false,
                    error: None,
                    template_loaded: false,
                    branches: Vec::new(),
                }));
                let gh = self.github.clone();
                let gh2 = self.github.clone();
                let (o, r) = (owner.clone(), repo.clone());
                let (o2, r2) = (owner, repo);
                Task::batch(vec![
                    Task::perform(
                        async move {
                            let repo_info = gh.repo(&o, &r).await.map_err(|e| e.user_message())?;
                            let mut names: Vec<String> = gh.branches(&o, &r).await.map_err(|e| e.user_message())?.into_iter().map(|b| b.name).collect();
                            if !names.iter().any(|n| n == &repo_info.default_branch) && !repo_info.default_branch.is_empty() {
                                names.insert(0, repo_info.default_branch.clone());
                            }
                            Ok::<(Vec<String>, String), String>((names, repo_info.default_branch))
                        },
                        |r| match r {
                            Ok((branches, default_branch)) => Message::Modal(ModalMsg::PullBranchesLoaded(Ok((branches, default_branch)))),
                            Err(e) => Message::Modal(ModalMsg::PullBranchesLoaded(Err(e))),
                        },
                    ),
                    Task::perform(async move { load_pull_template(gh2, o2, r2).await }, |r| Message::Modal(ModalMsg::PullTemplateLoaded(r))),
                ])
            }
            PullsMsg::OpenPull { owner, repo, number } => self.open_pull(&owner, &repo, number),
            PullsMsg::OpenRepo(full) => {
                if let Some((o, n)) = full.split_once('/') {
                    self.open_remote_repo(o, n)
                } else {
                    Task::none()
                }
            }
        }
    }

    // =====================================================================
    // Actions
    // =====================================================================

    fn actions_repo(&self) -> Option<(String, String)> {
        self.actions.repo.clone()
    }

    fn actions_runs_task(&self, page: u32, append: bool) -> Task<Message> {
        let Some((owner, repo)) = self.actions_repo() else {
            return Task::none();
        };
        let gh = self.github.clone();
        let wf = self.actions.selected_workflow;
        let status = self.actions.status_filter.clone();
        let branch = self.actions.branch_filter.clone();
        Task::perform(
            async move { gh.workflow_runs(&owner, &repo, wf, Some(status.as_str()), Some(branch.as_str()), page).await.map_err(|e| e.user_message()) },
            move |result| Message::Actions(ActionsMsg::RunsLoaded { page, result }),
        )
    }

    pub(crate) fn update_actions(&mut self, msg: ActionsMsg) -> Task<Message> {
        match msg {
            ActionsMsg::RepoInput(v) => {
                self.actions.repo_input = v;
                Task::none()
            }
            ActionsMsg::LoadRepo => {
                let input = self.actions.repo_input.trim().trim_start_matches("https://github.com/").trim_end_matches('/').to_string();
                let Some((owner, repo)) = input.split_once('/') else {
                    self.toast(BadgeKind::Warning, "Enter a repository as owner/name.");
                    return Task::none();
                };
                let (owner, repo) = (owner.to_string(), repo.trim_end_matches(".git").to_string());
                self.actions = ActionsState::for_repo(&owner, &repo);
                self.update_actions(ActionsMsg::Refresh)
            }
            ActionsMsg::SelectRecent(full) => {
                if let Some((owner, repo)) = full.split_once('/') {
                    self.actions = ActionsState::for_repo(owner, repo);
                    self.update_actions(ActionsMsg::Refresh)
                } else {
                    Task::none()
                }
            }
            ActionsMsg::SelectWorkflow(id) => {
                self.actions.selected_workflow = id;
                self.actions.page = 1;
                self.actions.runs = Load::Loading;
                self.actions_runs_task(1, false)
            }
            ActionsMsg::SetStatusFilter(s) => {
                self.actions.status_filter = s;
                self.actions.page = 1;
                self.actions.runs = Load::Loading;
                self.actions_runs_task(1, false)
            }
            ActionsMsg::BranchFilter(v) => {
                self.actions.branch_filter = v;
                Task::none()
            }
            ActionsMsg::Refresh => {
                let Some((owner, repo)) = self.actions_repo() else {
                    self.actions.recent_repos = self.db.recent_list(12);
                    self.actions.workflows = Load::Idle;
                    self.actions.runs = Load::Idle;
                    return Task::none();
                };
                if !self.signed_in() {
                    self.actions.workflows = Load::Failed("Sign in to view Actions.".into());
                    self.actions.runs = Load::Failed("Sign in to view Actions.".into());
                    return Task::none();
                }
                let gh = self.github.clone();
                let gh2 = self.github.clone();
                if self.actions.workflows.ready().is_none() {
                    self.actions.workflows = Load::Loading;
                }
                if self.actions.runs.ready().is_none() {
                    self.actions.runs = Load::Loading;
                }
                let wf = self.actions.selected_workflow;
                let status = self.actions.status_filter.clone();
                let branch = self.actions.branch_filter.clone();
                let page = self.actions.page.max(1);
                let (o2, r2) = (owner.clone(), repo.clone());
                Task::batch(vec![
                    Task::perform(async move { gh.workflows(&owner, &repo).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::WorkflowsLoaded(r))),
                    Task::perform(
                        async move { gh2.workflow_runs(&o2, &r2, wf, Some(status.as_str()), Some(branch.as_str()), page).await.map_err(|e| e.user_message()) },
                        move |result| Message::Actions(ActionsMsg::RunsLoaded { page, result }),
                    ),
                ])
            }
            ActionsMsg::WorkflowsLoaded(r) => {
                self.actions.workflows = Load::from_result(r);
                Task::none()
            }
            ActionsMsg::RunsLoaded { page, result } => {
                match result {
                    Ok((total, runs)) => {
                        if page > 1 {
                            if let Some((t, list)) = self.actions.runs.ready_mut() {
                                *t = total;
                                list.extend(runs);
                            } else {
                                self.actions.runs = Load::Ready((total, runs));
                            }
                        } else {
                            self.actions.runs = Load::Ready((total, runs));
                        }
                        self.actions.page = page;
                    }
                    Err(e) => {
                        if page > 1 {
                            self.toast_error(e);
                        } else {
                            self.actions.runs = Load::Failed(e);
                        }
                    }
                }
                Task::none()
            }
            ActionsMsg::LoadMoreRuns => {
                let loaded = self.actions.runs.ready().map(|(_, v)| v.len()).unwrap_or(0) as u64;
                let total = self.actions.runs.ready().map(|(t, _)| *t).unwrap_or(0);
                if loaded >= total || self.actions.runs.is_loading() {
                    return Task::none();
                }
                self.actions_runs_task(self.actions.page + 1, true)
            }
            ActionsMsg::OpenRun(run_id) => {
                let Some((owner, repo)) = self.actions_repo() else {
                    return Task::none();
                };
                self.actions.run_detail = Some(RunDetailState {
                    owner: owner.clone(),
                    repo: repo.clone(),
                    run_id,
                    run: Load::Loading,
                    jobs: Load::Loading,
                    selected_job: None,
                    logs: Load::Idle,
                    logs_updated: None,
                    artifacts: Load::Loading,
                    artifact_busy: None,
                    busy: false,
                    error: None,
                });
                let gh = self.github.clone();
                let gh2 = self.github.clone();
                let gh3 = self.github.clone();
                let (o2, r2) = (owner.clone(), repo.clone());
                let (o3, r3) = (owner.clone(), repo.clone());
                Task::batch(vec![
                    Task::perform(async move { gh.workflow_run(&owner, &repo, run_id).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::RunLoaded(r))),
                    Task::perform(async move { gh2.workflow_run_jobs(&o2, &r2, run_id).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::JobsLoaded(r))),
                    Task::perform(async move { gh3.workflow_run_artifacts(&o3, &r3, run_id).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::ArtifactsLoaded(r))),
                ])
            }
            ActionsMsg::CloseRun => {
                self.actions.run_detail = None;
                Task::none()
            }
            ActionsMsg::RunLoaded(r) => {
                if let Some(d) = self.actions.run_detail.as_mut() {
                    d.run = Load::from_result(r);
                }
                Task::none()
            }
            ActionsMsg::JobsLoaded(r) => {
                let mut auto_select: Option<i64> = None;
                if let Some(d) = self.actions.run_detail.as_mut() {
                    match r {
                        Ok(jobs) => {
                            if d.selected_job.is_none() {
                                auto_select = jobs.first().map(|j| j.id);
                            }
                            d.jobs = Load::Ready(jobs);
                        }
                        Err(e) => d.jobs = Load::Failed(e),
                    }
                }
                if let Some(id) = auto_select {
                    self.update_actions(ActionsMsg::SelectJob(id))
                } else {
                    Task::none()
                }
            }
            ActionsMsg::SelectJob(job_id) => {
                let Some(d) = self.actions.run_detail.as_mut() else {
                    return Task::none();
                };
                d.selected_job = Some(job_id);
                d.logs = Load::Loading;
                d.logs_updated = None;
                let (owner, repo) = (d.owner.clone(), d.repo.clone());
                let gh = self.github.clone();
                Task::perform(async move { gh.job_logs(&owner, &repo, job_id).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::LogsLoaded(r)))
            }
            ActionsMsg::LogsLoaded(r) => {
                if let Some(d) = self.actions.run_detail.as_mut() {
                    match r {
                        Ok(text) => {
                            d.logs = Load::Ready(text);
                            d.logs_updated = Some(Instant::now());
                        }
                        Err(e) => {
                            // While a job is still running GitHub may not have a log archive yet.
                            // Keep the last lines on screen and retry on the next live poll.
                            let active = d.run.ready().and_then(|run| run.status.as_deref()).map(|s| s != "completed").unwrap_or(false);
                            if !(active && d.logs.ready().is_some()) {
                                d.logs = Load::Failed(e);
                            }
                        }
                    }
                }
                Task::none()
            }
            ActionsMsg::ArtifactsLoaded(r) => {
                if let Some(d) = self.actions.run_detail.as_mut() {
                    d.artifacts = Load::from_result(r);
                }
                Task::none()
            }
            ActionsMsg::DownloadArtifact { id, name } => {
                let Some(d) = self.actions.run_detail.as_ref() else {
                    return Task::none();
                };
                if d.artifact_busy.is_some() {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to download workflow artifacts.");
                    return Task::none();
                };
                let (owner, repo) = (d.owner.clone(), d.repo.clone());
                if let Some(d) = self.actions.run_detail.as_mut() {
                    d.artifact_busy = Some(id);
                }
                let safe_name: String = name
                    .chars()
                    .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
                    .collect();
                let file_name = if safe_name.to_ascii_lowercase().ends_with(".zip") {
                    safe_name
                } else {
                    format!("{safe_name}.zip")
                };
                Task::perform(
                    async move {
                        let dialog_name = file_name.clone();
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
                        let bytes = gh.download_artifact(&owner, &repo, id).await.map_err(|e| e.user_message())?;
                        let target_display = target.display().to_string();
                        crate::update::run_blocking(move || {
                            std::fs::write(&target, &bytes).map_err(|e| format!("Could not save the artifact: {e}"))
                        })
                        .await??;
                        Ok::<String, String>(format!("Downloaded {file_name} to {target_display}."))
                    },
                    |r| Message::Actions(ActionsMsg::ArtifactDownloadDone(r)),
                )
            }
            ActionsMsg::ArtifactDownloadDone(result) => {
                if let Some(d) = self.actions.run_detail.as_mut() {
                    d.artifact_busy = None;
                }
                match result {
                    Ok(msg) => self.toast_success(msg),
                    Err(e) if e == "Download cancelled." => self.toast(BadgeKind::Info, e),
                    Err(e) => self.toast_error(e),
                }
                Task::none()
            }
            ActionsMsg::StartDispatch(workflow_id) => {
                let Some((owner, repo)) = self.actions_repo() else {
                    return Task::none();
                };
                let Some(workflow) = self.actions.workflows.ready().and_then(|list| list.iter().find(|w| w.id == workflow_id)).cloned() else {
                    self.toast(BadgeKind::Warning, "Refresh workflows and try again.");
                    return Task::none();
                };
                let full = format!("{owner}/{repo}");
                let default_ref = self
                    .remote
                    .repo
                    .ready()
                    .filter(|r| r.full_name.eq_ignore_ascii_case(&full))
                    .map(|r| r.default_branch.clone())
                    .filter(|b| !b.is_empty())
                    .unwrap_or_else(|| "main".into());
                self.actions.dispatch = Some(DispatchForm {
                    workflow_id,
                    workflow_name: workflow.name.clone(),
                    ref_name: default_ref,
                    inputs: Vec::new(),
                    loading: true,
                    busy: false,
                    error: None,
                });
                let gh = self.github.clone();
                let path = workflow.path.clone();
                Task::perform(
                    async move { gh.workflow_dispatch_setup(&owner, &repo, &path).await.map_err(|e| e.user_message()) },
                    move |result| Message::Actions(ActionsMsg::DispatchInputsLoaded { workflow_id, result }),
                )
            }
            ActionsMsg::DispatchInputsLoaded { workflow_id, result } => {
                let Some(form) = self.actions.dispatch.as_mut().filter(|f| f.workflow_id == workflow_id) else {
                    return Task::none();
                };
                form.loading = false;
                match result {
                    Ok((defs, default_ref)) => {
                        if !default_ref.trim().is_empty() {
                            form.ref_name = default_ref;
                        }
                        form.inputs = defs
                            .into_iter()
                            .map(|def| {
                                let mut value = def.default_value.clone();
                                if def.kind == "boolean" && value.is_empty() {
                                    value = "false".into();
                                }
                                WorkflowInputValue { def, value }
                            })
                            .collect();
                        form.error = None;
                    }
                    Err(e) => form.error = Some(e),
                }
                Task::none()
            }
            ActionsMsg::DispatchRef(v) => {
                if let Some(form) = self.actions.dispatch.as_mut() {
                    form.ref_name = v;
                }
                Task::none()
            }
            ActionsMsg::DispatchInputValue { index, value } => {
                if let Some(form) = self.actions.dispatch.as_mut() {
                    if let Some(input) = form.inputs.get_mut(index) {
                        input.value = value;
                    }
                }
                Task::none()
            }
            ActionsMsg::DispatchInputBool { index, value } => {
                if let Some(form) = self.actions.dispatch.as_mut() {
                    if let Some(input) = form.inputs.get_mut(index) {
                        input.value = if value { "true".into() } else { "false".into() };
                    }
                }
                Task::none()
            }
            ActionsMsg::CloseDispatch => {
                if !self.actions.dispatch.as_ref().map(|f| f.busy).unwrap_or(false) {
                    self.actions.dispatch = None;
                }
                Task::none()
            }
            ActionsMsg::SubmitDispatch => {
                let Some(form) = self.actions.dispatch.clone() else {
                    return Task::none();
                };
                if form.loading || form.busy {
                    return Task::none();
                }
                let Some((owner, repo)) = self.actions_repo() else {
                    self.toast(BadgeKind::Warning, "Load a repository first.");
                    return Task::none();
                };
                let ref_name = form.ref_name.trim().to_string();
                if ref_name.is_empty() {
                    if let Some(form) = self.actions.dispatch.as_mut() {
                        form.error = Some("Enter a branch or tag to run the workflow on.".into());
                    }
                    return Task::none();
                }
                let mut payload = serde_json::Map::new();
                for input in &form.inputs {
                    let value = input.value.trim();
                    if input.def.required && value.is_empty() {
                        if let Some(form) = self.actions.dispatch.as_mut() {
                            form.error = Some(format!("{} is required.", input.def.name));
                        }
                        return Task::none();
                    }
                    if value.is_empty() && input.def.kind != "boolean" {
                        continue;
                    }
                    let normalized = if input.def.kind == "boolean" {
                        if input.value.eq_ignore_ascii_case("true") { "true" } else { "false" }
                    } else {
                        value
                    };
                    payload.insert(input.def.name.clone(), serde_json::Value::String(normalized.to_string()));
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let workflow_id = form.workflow_id;
                let name = form.workflow_name.clone();
                if let Some(form) = self.actions.dispatch.as_mut() {
                    form.busy = true;
                    form.error = None;
                }
                Task::perform(
                    async move {
                        gh.dispatch_workflow(&owner, &repo, workflow_id, &ref_name, serde_json::Value::Object(payload))
                            .await
                            .map(|_| format!("Started {name} on {ref_name}."))
                            .map_err(|e| e.user_message())
                    },
                    |r| Message::Actions(ActionsMsg::DispatchDone(r)),
                )
            }
            ActionsMsg::DispatchDone(result) => {
                if let Some(form) = self.actions.dispatch.as_mut() {
                    form.busy = false;
                }
                match result {
                    Ok(msg) => {
                        self.actions.dispatch = None;
                        self.toast_success(msg);
                        self.actions_runs_task(self.actions.page.max(1), false)
                    }
                    Err(e) => {
                        if let Some(form) = self.actions.dispatch.as_mut() {
                            form.error = Some(e);
                        }
                        Task::none()
                    }
                }
            }
            ActionsMsg::CancelRun => {
                let Some(d) = self.actions.run_detail.as_ref() else {
                    return Task::none();
                };
                let (owner, repo, run_id) = (d.owner.clone(), d.repo.clone(), d.run_id);
                self.confirm("Cancel this workflow run?", "GitHub stops all running jobs in this run. Completed jobs are kept.", "Cancel run", true, PendingAction::CancelWorkflowRun { owner, repo, run_id });
                Task::none()
            }
            ActionsMsg::RerunRun => self.actions_control(ActionsControl::Rerun),
            ActionsMsg::RerunFailed => self.actions_control(ActionsControl::RerunFailed),
            ActionsMsg::ToggleWorkflowEnabled { id, enable } => {
                let Some((owner, repo)) = self.actions_repo() else {
                    return Task::none();
                };
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        if enable {
                            gh.enable_workflow(&owner, &repo, id).await.map(|_| "Workflow enabled.".to_string()).map_err(|e| e.user_message())
                        } else {
                            gh.disable_workflow(&owner, &repo, id).await.map(|_| "Workflow disabled.".to_string()).map_err(|e| e.user_message())
                        }
                    },
                    |r| Message::Actions(ActionsMsg::ActionDone(r)),
                )
            }
            ActionsMsg::RefreshRun => {
                let Some(d) = self.actions.run_detail.as_mut() else {
                    return Task::none();
                };
                let (owner, repo, run_id) = (d.owner.clone(), d.repo.clone(), d.run_id);
                if d.run.ready().is_none() {
                    d.run = Load::Loading;
                }
                if d.jobs.ready().is_none() {
                    d.jobs = Load::Loading;
                }
                let gh = self.github.clone();
                let gh2 = self.github.clone();
                let selected = d.selected_job;
                let (o2, r2) = (owner.clone(), repo.clone());
                let (o3, r3) = (owner.clone(), repo.clone());
                let gh4 = self.github.clone();
                let (o4, r4) = (owner.clone(), repo.clone());
                let mut tasks = vec![
                    Task::perform(async move { gh.workflow_run(&owner, &repo, run_id).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::RunLoaded(r))),
                    Task::perform(async move { gh2.workflow_run_jobs(&o2, &r2, run_id).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::JobsLoaded(r))),
                    Task::perform(async move { gh4.workflow_run_artifacts(&o4, &r4, run_id).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::ArtifactsLoaded(r))),
                ];
                if let Some(job) = selected {
                    let gh3 = self.github.clone();
                    tasks.push(Task::perform(async move { gh3.job_logs(&o3, &r3, job).await.map_err(|e| e.user_message()) }, |r| Message::Actions(ActionsMsg::LogsLoaded(r))));
                }
                Task::batch(tasks)
            }
            ActionsMsg::ActionDone(result) => {
                match result {
                    Ok(msg) => self.toast_success(msg),
                    Err(e) => self.toast_error(e),
                }
                let mut tasks = vec![];
                if self.actions.run_detail.is_some() {
                    tasks.push(self.update_actions(ActionsMsg::RefreshRun));
                }
                if self.actions.repo.is_some() {
                    tasks.push(self.actions_runs_task(self.actions.page.max(1), false));
                }
                Task::batch(tasks)
            }
            ActionsMsg::OpenInBrowser(url) => {
                if let Err(e) = crate::util::open_url(&url) {
                    self.toast_error(format!("Could not open the browser: {e}"));
                }
                Task::none()
            }
        }
    }

    fn actions_control(&mut self, which: ActionsControl) -> Task<Message> {
        let Some(d) = self.actions.run_detail.as_ref() else {
            return Task::none();
        };
        let Some(gh) = self.api_client() else {
            return Task::none();
        };
        let (owner, repo, run_id) = (d.owner.clone(), d.repo.clone(), d.run_id);
        Task::perform(
            async move {
                match which {
                    ActionsControl::Rerun => gh.rerun_workflow_run(&owner, &repo, run_id).await.map(|_| "Re-run requested.".to_string()),
                    ActionsControl::RerunFailed => gh.rerun_failed_jobs(&owner, &repo, run_id).await.map(|_| "Re-run of failed jobs requested.".to_string()),
                }
                .map_err(|e| e.user_message())
            },
            |r| Message::Actions(ActionsMsg::ActionDone(r)),
        )
    }

    // =====================================================================
    // Notifications
    // =====================================================================

    fn notifications_task(&self, filter: NotifFilter) -> Task<Message> {
        let gh = self.github.clone();
        Task::perform(
            async move {
                let threads = match filter {
                    NotifFilter::Inbox => gh.notifications(false, false).await,
                    NotifFilter::All => gh.notifications(true, false).await,
                    NotifFilter::Participating => gh.notifications(true, true).await,
                };
                threads.map_err(|e| e.user_message())
            },
            |r| Message::Notifications(NotificationsMsg::Loaded(r)),
        )
    }

    pub(crate) fn update_notifications(&mut self, msg: NotificationsMsg) -> Task<Message> {
        match msg {
            NotificationsMsg::Refresh => {
                if !self.signed_in() {
                    self.notifications.list = Load::Failed("Sign in to see your GitHub notifications.".into());
                    return Task::none();
                }
                let filter = self.notifications.filter;
                self.notifications.loaded_account = Some(self.login_name());
                if self.notifications.list.ready().is_none() {
                    self.notifications.list = Load::Loading;
                }
                self.notifications.last_poll = Some(Instant::now());
                self.notifications_task(filter)
            }
            NotificationsMsg::Polled(result) => {
                if let Ok(threads) = result {
                    let unread: Vec<&NotificationThread> = threads.iter().filter(|t| t.unread).collect();
                    let current: std::collections::HashSet<String> = unread.iter().map(|t| t.id.clone()).collect();
                    if !self.notifications.baseline_done {
                        self.notifications.known_unread = current.clone();
                        self.notifications.baseline_done = true;
                    } else {
                        let mut fresh: Vec<&NotificationThread> = unread.iter().filter(|t| !self.notifications.known_unread.contains(&t.id)).copied().collect();
                        fresh.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                        for (i, t) in fresh.iter().enumerate() {
                            let repo = t.repo_full_name();
                            let title = format!("{} · {repo}", t.subject.title);
                            let body = format!("{} — {}", readable_reason(&t.reason), t.subject.r#type);
                            let _ = self.db.alerts_add(&self.login_name(), &title, &body, &thread_web_url(t));
                            if i < 3 {
                                self.toast(BadgeKind::Info, format!("New notification: {title}"));
                                if self.settings.notifications_enabled {
                                    // Native toast; AUMID requires the installed Start Menu shortcut.
                                    if let Err(e) = crate::windows::notify("Patchwork", &format!("{title}\n{body}")) {
                                        self.toast(BadgeKind::Warning, format!("Windows toast failed: {e}"));
                                    }
                                }
                            }
                        }
                        self.notifications.known_unread = current;
                    }
                    self.unread_notifications = unread.len();
                }
                Task::none()
            }
            NotificationsMsg::SetFilter(f) => {
                self.notifications.filter = f;
                self.update_notifications(NotificationsMsg::Refresh)
            }
            NotificationsMsg::FilterRepo(opt) => {
                self.notifications.repo_filter = opt;
                Task::none()
            }
            NotificationsMsg::Loaded(result) => {
                if let Ok(threads) = &result {
                    let unread_ids: std::collections::HashSet<String> = threads.iter().filter(|t| t.unread).map(|t| t.id.clone()).collect();
                    if !self.notifications.baseline_done {
                        self.notifications.known_unread = unread_ids.clone();
                        self.notifications.baseline_done = true;
                    }
                    if self.notifications.filter == NotifFilter::Inbox {
                        self.unread_notifications = unread_ids.len();
                    }
                }
                self.notifications.list = Load::from_result(result);
                Task::none()
            }
            NotificationsMsg::Open(thread_id) => {
                let thread = self.notifications.list.ready().and_then(|list| list.iter().find(|t| t.id == thread_id)).cloned();
                let Some(thread) = thread else {
                    return Task::none();
                };
                let kind = thread.subject.r#type.as_str();
                let repo_full = thread.repo_full_name();
                let mut tasks: Vec<Task<Message>> = Vec::new();
                if thread.unread {
                    tasks.push(self.update_notifications(NotificationsMsg::ToggleRead(thread_id.clone(), true)));
                }
                match kind {
                    "Issue" | "PullRequest" => {
                        if let (Some((owner, repo)), Some(number)) = (repo_full.split_once('/'), thread.subject_number()) {
                            if kind == "PullRequest" {
                                tasks.push(self.open_pull(owner, repo, number));
                            } else {
                                tasks.push(self.open_issue(owner, repo, number));
                            }
                        } else if let Err(e) = crate::util::open_url(&thread_web_url(&thread)) {
                            self.toast_error(format!("Could not open the browser: {e}"));
                        }
                    }
                    "Release" => {
                        if let Err(e) = crate::util::open_url(&format!("https://github.com/{repo_full}/releases")) {
                            self.toast_error(format!("Could not open the browser: {e}"));
                        }
                    }
                    "Commit" => {
                        let sha = thread.subject.url.as_deref().and_then(|u| u.rsplit('/').next()).unwrap_or("");
                        let url = format!("https://github.com/{repo_full}/commit/{sha}");
                        if let Err(e) = crate::util::open_url(&url) {
                            self.toast_error(format!("Could not open the browser: {e}"));
                        }
                    }
                    "Discussion" => {
                        let n = thread.subject_number().unwrap_or(0);
                        let url = format!("https://github.com/{repo_full}/discussions/{n}");
                        if let Err(e) = crate::util::open_url(&url) {
                            self.toast_error(format!("Could not open the browser: {e}"));
                        }
                    }
                    _ => {
                        if let Some((owner, repo)) = repo_full.split_once('/') {
                            tasks.push(self.open_remote_repo(owner, repo));
                        } else if let Err(e) = crate::util::open_url(&thread_web_url(&thread)) {
                            self.toast_error(format!("Could not open the browser: {e}"));
                        }
                    }
                }
                Task::batch(tasks)
            }
            NotificationsMsg::ToggleRead(thread_id, read) => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                if self.notifications.busy_thread.is_some() {
                    return Task::none();
                }
                self.notifications.busy_thread = Some(thread_id.clone());
                let id2 = thread_id.clone();
                Task::perform(
                    async move {
                        if read {
                            gh.mark_thread_read(&id2).await.map(|_| "Marked as read.".to_string())
                        } else {
                            gh.mark_thread_unread(&id2).await.map(|_| "Marked as unread.".to_string())
                        }
                        .map_err(|e| e.user_message())
                    },
                    move |message| Message::Notifications(NotificationsMsg::ActionDone { thread_id: thread_id.clone(), message, reload: true }),
                )
            }
            NotificationsMsg::MarkAllRead => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                Task::perform(
                    async move { gh.mark_all_notifications_read(None).await.map(|_| "All notifications marked as read.".to_string()).map_err(|e| e.user_message()) },
                    |r| Message::Notifications(NotificationsMsg::ActionDone { thread_id: String::new(), message: r, reload: true }),
                )
            }
            NotificationsMsg::Unsubscribe(thread_id) => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let id2 = thread_id.clone();
                Task::perform(
                    async move { gh.set_thread_subscription(&id2, true).await.map(|_| "Unsubscribed from thread.".to_string()).map_err(|e| e.user_message()) },
                    move |message| Message::Notifications(NotificationsMsg::ActionDone { thread_id: thread_id.clone(), message, reload: true }),
                )
            }
            NotificationsMsg::ActionDone { thread_id, message, reload } => {
                self.notifications.busy_thread = None;
                match &message {
                    Ok(msg) => {
                        self.toast_success(msg.clone());
                        // Reflect the change locally right away; the refresh confirms it.
                        if let Some(list) = self.notifications.list.ready_mut() {
                            if let Some(t) = list.iter_mut().find(|t| t.id == thread_id) {
                                if msg.contains("read.") && !msg.contains("unread") {
                                    t.unread = false;
                                    self.unread_notifications = self.unread_notifications.saturating_sub(1);
                                } else if msg.contains("unread") {
                                    t.unread = true;
                                }
                            }
                        }
                    }
                    Err(e) => self.toast_error(e.clone()),
                }
                if reload && matches!(self.route, Route::Notifications) {
                    self.update_notifications(NotificationsMsg::Refresh)
                } else {
                    Task::none()
                }
            }
        }
    }

    // =====================================================================
    // Search
    // =====================================================================

    fn search_task(&self, page: u32) -> Task<Message> {
        let gh = self.github.clone();
        let q = self.search.query.trim().to_string();
        let kind = self.search.kind;
        Task::perform(
            async move {
                if q.is_empty() {
                    return Err("Enter a search query first.".to_string());
                }
                match kind {
                    SearchKind::Repositories => {
                        let (total, items) = gh.search_repos(&q, None, page).await.map_err(|e| e.user_message())?;
                        Ok((total, SearchResults::Repos(items)))
                    }
                    SearchKind::Code => {
                        if !gh.has_token() {
                            return Err("Code search needs a signed-in GitHub account.".to_string());
                        }
                        let (total, items) = gh.search_code(&q, page).await.map_err(|e| e.user_message())?;
                        Ok((total, SearchResults::Code(items)))
                    }
                    SearchKind::Issues => {
                        let (total, items) = gh.search_issues(&q, None, page).await.map_err(|e| e.user_message())?;
                        Ok((total, SearchResults::Issues(items)))
                    }
                    SearchKind::Users => {
                        let (total, items) = gh.search_users(&q, page).await.map_err(|e| e.user_message())?;
                        Ok((total, SearchResults::Users(items)))
                    }
                    SearchKind::Commits => {
                        let (total, items) = gh.search_commits(&q, page).await.map_err(|e| e.user_message())?;
                        Ok((total, SearchResults::Commits(items)))
                    }
                }
            },
            move |result| Message::Search(SearchMsg::Loaded { page, append: page > 1, result }),
        )
    }

    pub(crate) fn update_search(&mut self, msg: SearchMsg) -> Task<Message> {
        match msg {
            SearchMsg::Query(q) => {
                self.search.query = q;
                Task::none()
            }
            SearchMsg::SetKind(k) => {
                if self.search.kind != k {
                    self.search.kind = k;
                    self.search.results = Load::Idle;
                }
                Task::none()
            }
            SearchMsg::Submit => {
                if self.search.query.trim().is_empty() {
                    self.search.results = Load::Idle;
                    return Task::none();
                }
                self.search.page = 1;
                self.search.loaded_query = self.search.query.trim().to_string();
                self.search.results = Load::Loading;
                self.search_task(1)
            }
            SearchMsg::Loaded { page, append, result } => {
                // Repository results show the owner's avatar, so start those public downloads now.
                let avatars = match &result {
                    Ok((_, SearchResults::Repos(items))) => self.ensure_repo_avatars(items),
                    _ => Task::none(),
                };
                match result {
                    Ok((total, res)) => {
                        self.search.total = total;
                        self.search.page = page;
                        if append {
                            if let Some(existing) = self.search.results.ready_mut() {
                                merge_search_results(existing, res);
                            }
                        } else {
                            self.search.results = Load::Ready(res);
                        }
                    }
                    Err(e) => {
                        if append {
                            self.toast_error(e);
                        } else {
                            self.search.results = Load::Failed(e);
                        }
                    }
                }
                avatars
            }
            SearchMsg::LoadMore => {
                let loaded = match self.search.results.ready() {
                    Some(SearchResults::Repos(v)) => v.len(),
                    Some(SearchResults::Code(v)) => v.len(),
                    Some(SearchResults::Issues(v)) => v.len(),
                    Some(SearchResults::Users(v)) => v.len(),
                    Some(SearchResults::Commits(v)) => v.len(),
                    None => return Task::none(),
                } as u64;
                if loaded >= self.search.total || self.search.results.is_loading() {
                    return Task::none();
                }
                self.search_task(self.search.page + 1)
            }
            SearchMsg::OpenRepo(owner, name) => self.open_remote_repo(&owner, &name),
            SearchMsg::OpenUser(login) => self.navigate(Route::Profile { login }),
            SearchMsg::OpenIssue { owner, repo, number } => self.open_issue(&owner, &repo, number),
            SearchMsg::OpenCommit { owner, repo, sha } => {
                let t1 = self.open_remote_repo(&owner, &repo);
                let t2 = self.update_remote(RemoteMsg::OpenCommit(sha));
                Task::batch(vec![t1, t2])
            }
            SearchMsg::OpenInBrowser(url) => {
                if let Err(e) = crate::util::open_url(&url) {
                    self.toast_error(format!("Could not open the browser: {e}"));
                }
                Task::none()
            }
        }
    }

    // =====================================================================
    // Social: profiles, organizations, gists
    // =====================================================================

    pub(crate) fn update_social(&mut self, msg: SocialMsg) -> Task<Message> {
        match msg {
            SocialMsg::LoadProfile(login) => {
                self.social.profile.login = login.clone();
                self.social.profile.data = Load::Loading;
                self.social.profile.tab = ProfileTab::Overview;
                let gh = self.github.clone();
                let l2 = login.clone();
                Task::perform(
                    async move {
                        let user = gh.user(&l2).await.map_err(|e| e.user_message())?;
                        let repos = gh.user_repos(&l2).await.unwrap_or_default();
                        let followers = gh.followers(&l2).await.unwrap_or_default();
                        let following = gh.following(&l2).await.unwrap_or_default();
                        let is_following = if gh.has_token() { gh.is_following(&l2).await.unwrap_or(false) } else { false };
                        let contributions = if gh.has_token() {
                            Some(gh.contribution_calendar(&l2).await.map_err(|e| e.user_message()))
                        } else {
                            None
                        };
                        let pinned = if gh.has_token() {
                            gh.pinned_repos(&l2).await.map_err(|e| e.user_message())
                        } else {
                            Ok(Vec::new())
                        };
                        // GitHub profile README lives in the special `{login}/{login}` repository.
                        let readme = match gh.readme(&l2, &l2, None).await {
                            Ok(Some(item)) => {
                                let bytes = match item.decoded_content() {
                                    Some(b) => Some(b),
                                    None => gh.raw_content(&l2, &l2, &item.path, None).await.ok(),
                                };
                                bytes.map(|b| (item.name.clone(), String::from_utf8_lossy(&b).into_owned()))
                            }
                            Ok(None) => None,
                            Err(e) if e.is_not_found() => None,
                            Err(_) => None,
                        };
                        Ok(ProfileData {
                            user,
                            repos,
                            followers,
                            following,
                            is_following,
                            is_self: false,
                            contributions,
                            pinned,
                            readme,
                        })
                    },
                    move |result| Message::Social(SocialMsg::ProfileLoaded { login: login.clone(), result }),
                )
            }
            SocialMsg::ProfileLoaded { login, result } => {
                if self.social.profile.login == login {
                    let result = result.map(|mut d| {
                        d.is_self = self.signed_in() && self.login_name().eq_ignore_ascii_case(&login);
                        d
                    });
                    self.social.profile.data = Load::from_result(result);
                }
                let mut urls: Vec<String> = Vec::new();
                if let Load::Ready(d) = &self.social.profile.data {
                    urls.push(d.user.avatar_url.clone());
                    urls.extend(d.followers.iter().map(|u| u.avatar_url.clone()));
                    urls.extend(d.following.iter().map(|u| u.avatar_url.clone()));
                    urls.extend(d.repos.iter().map(|r| r.owner.avatar_url.clone()));
                }
                let mut tasks: Vec<Task<Message>> = Vec::new();
                for u in urls {
                    tasks.push(self.ensure_avatar(&u));
                }
                Task::batch(tasks)
            }
            SocialMsg::SetProfileTab(tab) => {
                self.social.profile.tab = tab;
                Task::none()
            }
            SocialMsg::ToggleFollow => {
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to follow users.");
                    return Task::none();
                };
                let Some(data) = self.social.profile.data.ready() else {
                    return Task::none();
                };
                if data.is_self || self.social.profile.follow_busy {
                    return Task::none();
                }
                let login = data.user.login.clone();
                let was = data.is_following;
                self.social.profile.follow_busy = true;
                Task::perform(
                    async move {
                        if was {
                            gh.unfollow(&login).await.map_err(|e| e.user_message())?;
                        } else {
                            gh.follow(&login).await.map_err(|e| e.user_message())?;
                        }
                        Ok(!was)
                    },
                    |r| Message::Social(SocialMsg::FollowDone(r)),
                )
            }
            SocialMsg::FollowDone(result) => {
                self.social.profile.follow_busy = false;
                match result {
                    Ok(following) => {
                        if let Some(d) = self.social.profile.data.ready_mut() {
                            d.is_following = following;
                            d.user.followers = Some(if following { d.user.followers.unwrap_or(0) + 1 } else { d.user.followers.unwrap_or(0).saturating_sub(1) });
                        }
                        self.toast_success(if following { "Following user." } else { "Unfollowed user." });
                    }
                    Err(e) => self.toast_error(e),
                }
                Task::none()
            }
            SocialMsg::LoadOrgs => {
                if !self.signed_in() {
                    self.social.orgs.list = Load::Failed("Sign in to see your organizations.".into());
                    return Task::none();
                }
                self.social.orgs.list = Load::Loading;
                let gh = self.github.clone();
                Task::perform(async move { gh.user_orgs().await.map_err(|e| e.user_message()) }, |r| Message::Social(SocialMsg::OrgsLoaded(r)))
            }
            SocialMsg::OrgsLoaded(result) => {
                match result {
                    Ok(list) => {
                        let first = list.first().map(|o| o.login.clone());
                        let avatars: Vec<String> = list.iter().map(|o| o.avatar_url.clone()).collect();
                        self.social.orgs.list = Load::Ready(list);
                        let mut tasks: Vec<Task<Message>> = avatars.into_iter().map(|u| self.ensure_avatar(&u)).collect();
                        if self.social.orgs.selected.is_none() {
                            if let Some(login) = first {
                                tasks.push(self.update_social(SocialMsg::SelectOrg(login)));
                            }
                        }
                        return Task::batch(tasks);
                    }
                    Err(e) => self.social.orgs.list = Load::Failed(e),
                }
                Task::none()
            }
            SocialMsg::SelectOrg(org) => {
                self.social.orgs.selected = Some(org.clone());
                self.social.orgs.detail = Load::Loading;
                let gh = self.github.clone();
                let o = org.clone();
                Task::perform(
                    async move {
                        let info = gh.org(&o).await.map_err(|e| e.user_message())?;
                        let members = gh.org_members(&o).await.unwrap_or_default();
                        let teams = gh.org_teams(&o).await.unwrap_or_default();
                        let repos = gh.org_repos(&o).await.unwrap_or_default();
                        Ok(OrgDetail { org: info, members, teams, repos })
                    },
                    move |result| Message::Social(SocialMsg::OrgLoaded { org: org.clone(), result }),
                )
            }
            SocialMsg::OrgLoaded { org, result } => {
                if self.social.orgs.selected.as_deref() == Some(org.as_str()) {
                    self.social.orgs.detail = Load::from_result(result);
                }
                let mut urls: Vec<String> = Vec::new();
                if let Load::Ready(d) = &self.social.orgs.detail {
                    urls.push(d.org.avatar_url.clone());
                    urls.extend(d.members.iter().map(|u| u.avatar_url.clone()));
                    urls.extend(d.repos.iter().map(|r| r.owner.avatar_url.clone()));
                }
                let mut tasks: Vec<Task<Message>> = Vec::new();
                for u in urls {
                    tasks.push(self.ensure_avatar(&u));
                }
                Task::batch(tasks)
            }
            SocialMsg::LoadGists => {
                if !self.signed_in() {
                    self.social.gists.list = Load::Failed("Sign in to see your gists.".into());
                    return Task::none();
                }
                self.social.gists.list = Load::Loading;
                let gh = self.github.clone();
                Task::perform(async move { gh.gists().await.map_err(|e| e.user_message()) }, |r| Message::Social(SocialMsg::GistsLoaded(r)))
            }
            SocialMsg::GistsLoaded(result) => {
                self.social.gists.list = Load::from_result(result);
                Task::none()
            }
            SocialMsg::OpenGist(id) => {
                self.social.gists.selected = Some(id.clone());
                self.social.gists.detail = Load::Loading;
                self.social.gists.comments = Load::Loading;
                self.social.gists.starred = None;
                self.social.gists.new_comment.clear();
                let gh = self.github.clone();
                let id2 = id.clone();
                Task::perform(
                    async move {
                        let gist = gh.gist(&id2).await.map_err(|e| e.user_message())?;
                        let comments = gh.gist_comments(&id2).await.unwrap_or_default();
                        let starred = if gh.has_token() { gh.is_gist_starred(&id2).await.unwrap_or(false) } else { false };
                        Ok((gist, comments, starred))
                    },
                    move |result| Message::Social(SocialMsg::GistLoaded { id: id.clone(), result }),
                )
            }
            SocialMsg::GistLoaded { id, result } => {
                if self.social.gists.selected.as_deref() == Some(id.as_str()) {
                    match result {
                        Ok((gist, comments, starred)) => {
                            self.social.gists.detail = Load::Ready(gist);
                            self.social.gists.comments = Load::Ready(comments);
                            self.social.gists.starred = Some(starred);
                        }
                        Err(e) => {
                            self.social.gists.detail = Load::Failed(e.clone());
                            self.social.gists.comments = Load::Failed(e);
                        }
                    }
                }
                Task::none()
            }
            SocialMsg::CloseGist => {
                self.social.gists.selected = None;
                self.social.gists.detail = Load::Idle;
                self.social.gists.comments = Load::Idle;
                self.social.gists.starred = None;
                Task::none()
            }
            SocialMsg::ToggleGistStar => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let Some(id) = self.social.gists.selected.clone() else {
                    return Task::none();
                };
                let now = self.social.gists.starred.unwrap_or(false);
                Task::perform(
                    async move {
                        if now {
                            gh.unstar_gist(&id).await.map_err(|e| e.user_message())?;
                        } else {
                            gh.star_gist(&id).await.map_err(|e| e.user_message())?;
                        }
                        Ok(!now)
                    },
                    |r| Message::Social(SocialMsg::GistStarDone(r)),
                )
            }
            SocialMsg::GistStarDone(result) => {
                match result {
                    Ok(starred) => {
                        self.social.gists.starred = Some(starred);
                        self.toast_success(if starred { "Gist starred." } else { "Gist unstarred." });
                    }
                    Err(e) => self.toast_error(e),
                }
                Task::none()
            }
            SocialMsg::NewGist => {
                if !self.signed_in() {
                    self.toast(BadgeKind::Warning, "Sign in to create gists.");
                    return Task::none();
                }
                self.open_modal(Modal::Gist(GistForm {
                    id: None,
                    description: String::new(),
                    files: vec![GistFileEdit { name: "gistfile1.txt".into(), content: String::new(), original_name: None, removed: false }],
                    public: false,
                    busy: false,
                    error: None,
                }));
                Task::none()
            }
            SocialMsg::EditGist => {
                let Some(gist) = self.social.gists.detail.ready().cloned() else {
                    return Task::none();
                };
                let mut names: Vec<&String> = gist.files.keys().collect();
                names.sort();
                let files = names
                    .into_iter()
                    .map(|n| {
                        let f = &gist.files[n];
                        GistFileEdit { name: n.clone(), content: f.content.clone().unwrap_or_default(), original_name: Some(n.clone()), removed: false }
                    })
                    .collect();
                self.open_modal(Modal::Gist(GistForm { id: Some(gist.id.clone()), description: gist.description.clone().unwrap_or_default(), files, public: gist.public, busy: false, error: None }));
                Task::none()
            }
            SocialMsg::DeleteGist => {
                let Some(id) = self.social.gists.selected.clone() else {
                    return Task::none();
                };
                self.confirm("Delete this gist?", "The gist and all of its files are permanently deleted from GitHub.", "Delete gist", true, PendingAction::DeleteGist { id });
                Task::none()
            }
            SocialMsg::GistComment(v) => {
                self.social.gists.new_comment = v;
                Task::none()
            }
            SocialMsg::SubmitGistComment => {
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let Some(id) = self.social.gists.selected.clone() else {
                    return Task::none();
                };
                let body = self.social.gists.new_comment.trim().to_string();
                if body.is_empty() {
                    return Task::none();
                }
                Task::perform(
                    async move {
                        gh.create_gist_comment(&id, &body).await.map_err(|e| e.user_message())?;
                        gh.gist_comments(&id).await.map_err(|e| e.user_message())
                    },
                    |r| Message::Social(SocialMsg::GistCommentDone(r)),
                )
            }
            SocialMsg::GistCommentDone(result) => match result {
                Ok(comments) => {
                    self.social.gists.comments = Load::Ready(comments);
                    self.social.gists.new_comment.clear();
                    self.toast_success("Comment posted.");
                    Task::none()
                }
                Err(e) => {
                    self.toast_error(e);
                    Task::none()
                }
            },
            SocialMsg::GistDeleted(result) => {
                match result {
                    Ok(msg) => {
                        self.toast_success(msg);
                        self.social.gists.selected = None;
                        self.social.gists.detail = Load::Idle;
                        self.update_social(SocialMsg::LoadGists)
                    }
                    Err(e) => {
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            SocialMsg::OpenInBrowser(url) => {
                if let Err(e) = crate::util::open_url(&url) {
                    self.toast_error(format!("Could not open the browser: {e}"));
                }
                Task::none()
            }
            SocialMsg::OpenOrgRepo { owner, repo } => self.open_remote_repo(&owner, &repo),
        }
    }

    // =====================================================================
    // Developer activity
    // =====================================================================

    pub(crate) fn update_activity(&mut self, msg: ActivityMsg) -> Task<Message> {
        match msg {
            ActivityMsg::Refresh => {
                let paths: Vec<(String, PathBuf)> = self.workspace_paths().into_iter().enumerate().map(|(i, p)| (p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| format!("repo-{i}")), p)).collect();
                self.activity.workspace_paths = paths.iter().map(|(_, p)| p.to_string_lossy().into_owned()).collect();
                self.activity.loaded = true;
                self.activity.local_commits = Load::Loading;
                let mut tasks = vec![Task::perform(
                    async move {
                        crate::update::run_blocking(move || {
                            let mut all: Vec<(String, crate::git::CommitNode)> = Vec::new();
                            for (name, path) in paths {
                                if let Ok(nodes) = crate::git::Git::new(path).log(25, true) {
                                    for n in nodes {
                                        all.push((name.clone(), n));
                                    }
                                }
                            }
                            all.sort_by(|a, b| b.1.time.cmp(&a.1.time));
                            all.truncate(80);
                            all
                        })
                        .await
                    },
                    |r| Message::Activity(ActivityMsg::LocalLoaded(r)),
                )];
                if self.signed_in() {
                    let gh = self.github.clone();
                    let gh2 = self.github.clone();
                    let gh3 = self.github.clone();
                    let login = self.login_name();
                    self.activity.events = Load::Loading;
                    self.activity.assigned = Load::Loading;
                    self.activity.review_requested = Load::Loading;
                    tasks.push(Task::perform(async move { gh.received_events(&login).await.map_err(|e| e.user_message()) }, |r| Message::Activity(ActivityMsg::EventsLoaded(r))));
                    tasks.push(Task::perform(
                        async move { gh2.search_issues("is:issue is:open assignee:@me", Some("updated"), 1).await.map(|(_, i)| i).map_err(|e| e.user_message()) },
                        |r| Message::Activity(ActivityMsg::AssignedLoaded(r)),
                    ));
                    tasks.push(Task::perform(
                        async move { gh3.search_issues("is:pr is:open review-requested:@me", Some("updated"), 1).await.map(|(_, i)| i).map_err(|e| e.user_message()) },
                        |r| Message::Activity(ActivityMsg::ReviewLoaded(r)),
                    ));
                } else {
                    self.activity.events = Load::Idle;
                    self.activity.assigned = Load::Idle;
                    self.activity.review_requested = Load::Idle;
                }
                Task::batch(tasks)
            }
            ActivityMsg::LocalLoaded(result) => {
                self.activity.local_commits = Load::from_result(result);
                Task::none()
            }
            ActivityMsg::EventsLoaded(result) => {
                self.activity.events = Load::from_result(result);
                Task::none()
            }
            ActivityMsg::AssignedLoaded(result) => {
                self.activity.assigned = Load::from_result(result);
                Task::none()
            }
            ActivityMsg::ReviewLoaded(result) => {
                self.activity.review_requested = Load::from_result(result);
                Task::none()
            }
            ActivityMsg::OpenLocalCommit { repo, sha } => {
                let path = self
                    .workspace_paths()
                    .into_iter()
                    .find(|p| p.file_name().map(|n| n.to_string_lossy() == repo.as_str()).unwrap_or(false));
                let Some(path) = path else {
                    self.toast(BadgeKind::Warning, "That repository is no longer in the active workspace.");
                    return Task::none();
                };
                let open = self.open_local_repo(path, false);
                self.history = HistoryState { repo_path: self.local.current.as_ref().map(|r| r.path.clone()), selected: Some(sha), ..Default::default() };
                let nav = self.navigate(Route::History);
                Task::batch(vec![open, nav])
            }
            ActivityMsg::OpenRepo(full) => {
                if let Some((o, n)) = full.split_once('/') {
                    self.open_remote_repo(o, n)
                } else {
                    Task::none()
                }
            }
            ActivityMsg::OpenIssue { owner, repo, number } => self.open_issue(&owner, &repo, number),
        }
    }

    // =====================================================================
    // Updates
    // =====================================================================

    pub(crate) fn update_updater(&mut self, msg: UpdateMsg) -> Task<Message> {
        match msg {
            UpdateMsg::Checked(result) => {
                self.update.checking = false;
                self.settings_ui.checking_updates = false;
                self.update.last_checked = Some(chrono::Utc::now().timestamp());
                match &result {
                    Ok(Some(info)) => self.toast(BadgeKind::Info, format!("Patchwork {} is available.", info.version)),
                    Ok(None) => self.toast_success("Patchwork is up to date."),
                    Err(e) => self.toast_error(format!("Update check failed: {e}")),
                }
                self.update.result = Some(result);
                Task::none()
            }
            UpdateMsg::BackgroundChecked(result) => {
                self.update.checking = false;
                self.update.last_checked = Some(chrono::Utc::now().timestamp());
                match result {
                    Ok(Some(info)) => {
                        self.update.result = Some(Ok(Some(info)));
                    }
                    Ok(None) => {
                        self.update.result = Some(Ok(None));
                    }
                    // Background failures stay silent and keep any earlier result.
                    Err(_) => {}
                }
                Task::none()
            }
            UpdateMsg::Downloaded(result) => {
                self.update.downloading = false;
                match result {
                    Ok(path) => {
                        self.update.downloaded_path = Some(path);
                        // Apply the update right after the download; the helper waits for this
                        // process to exit, installs in place and starts Patchwork again.
                        self.install_downloaded_update()
                    }
                    Err(e) => {
                        self.toast_error(format!("Update download failed: {e}"));
                        Task::none()
                    }
                }
            }
            UpdateMsg::InstallStarted(result) => {
                self.update.installing = false;
                match result {
                    Ok(_) => {
                        self.save_settings();
                        self.terminals.close_all();
                        self.ports.shutdown_all();
                        iced::exit()
                    }
                    Err(e) => {
                        // Do not keep a bad installer cached: the next attempt must download it again.
                        if let Some(path) = self.update.downloaded_path.take() {
                            let _ = std::fs::remove_file(path);
                        }
                        self.toast_error(format!("Could not start the update: {e}"));
                        Task::none()
                    }
                }
            }
            UpdateMsg::OpenRelease => {
                if let Some(Ok(Some(info))) = &self.update.result {
                    if let Err(e) = crate::util::open_url(&info.html_url) {
                        self.toast_error(format!("Could not open the browser: {e}"));
                    }
                }
                Task::none()
            }
        }
    }

    /// Starts a release check against `settings.update_repo` ("owner/repo").
    pub(crate) fn check_updates_task(&mut self) -> Task<Message> {
        self.check_updates_task_inner(false)
    }

    /// Silent background release check used after startup and every 24 hours. It reports
    /// failures only through `UpdateMsg::BackgroundChecked` and never shows a toast.
    pub(crate) fn check_updates_task_silent(&mut self) -> Task<Message> {
        self.check_updates_task_inner(true)
    }

    fn check_updates_task_inner(&mut self, background: bool) -> Task<Message> {
        if self.update.checking || self.update.downloading || self.update.installing {
            return Task::none();
        }
        if !background {
            self.update.downloaded_path = None;
        }
        let configured = self.settings.update_repo.trim().trim_start_matches("https://github.com/").trim_end_matches('/');
        let repo_setting = if configured.is_empty() { crate::config::DEFAULT_UPDATE_REPO } else { configured };
        let Some((owner, repo)) = repo_setting.split_once('/') else {
            if background {
                return Task::none();
            }
            let msg = "Set an update repository (owner/repo) in Settings → Updates first.".to_string();
            self.update.result = Some(Err(msg.clone()));
            self.toast(BadgeKind::Warning, msg);
            return Task::none();
        };
        let (owner, repo) = (owner.to_string(), repo.trim_end_matches(".git").to_string());
        self.update.checking = true;
        if !background {
            self.settings_ui.checking_updates = true;
        }
        let gh = self.github.clone();
        Task::perform(
            async move {
                let releases = gh.releases(&owner, &repo).await.map_err(|e| e.user_message())?;
                let current = env!("CARGO_PKG_VERSION");
                let latest = releases.into_iter().find(|r| !r.draft);
                let Some(latest) = latest else {
                    return Ok(None);
                };
                let latest_version = latest.tag_name.trim_start_matches(['v', 'V']).to_string();
                if !version_is_newer(&latest_version, current) {
                    return Ok(None);
                }
                let asset = latest
                    .assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with("setup.exe"))
                    .or_else(|| latest.assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".exe")))
                    .or_else(|| latest.assets.iter().find(|a| a.name.to_ascii_lowercase().ends_with(".msi")));
                Ok(Some(UpdateInfo {
                    version: latest_version,
                    html_url: latest.html_url.clone(),
                    notes: latest.body.clone().unwrap_or_default(),
                    asset_url: asset.map(|a| a.url.clone()),
                    asset_name: asset.map(|a| a.name.clone()),
                }))
            },
            move |r| {
                Message::Update(if background {
                    UpdateMsg::BackgroundChecked(r)
                } else {
                    UpdateMsg::Checked(r)
                })
            },
        )
    }

    /// Downloads the installer asset of the available update into the app data directory.
    pub(crate) fn download_update_task(&mut self) -> Task<Message> {
        let Some(Ok(Some(info))) = &self.update.result else {
            self.toast(BadgeKind::Warning, "Check for updates first.");
            return Task::none();
        };
        let (Some(url), Some(name)) = (info.asset_url.clone(), info.asset_name.clone()) else {
            self.toast(BadgeKind::Warning, "The latest release has no downloadable installer asset. Use Open release page instead.");
            return Task::none();
        };
        if self.update.downloading || self.update.installing {
            return Task::none();
        }
        self.update.downloading = true;
        let gh = self.github.clone();
        Task::perform(
            async move {
                let bytes = gh.download_release_asset(&url).await.map_err(|e| e.user_message())?;
                let dir = super::self_update::updates_dir();
                tokio::fs::create_dir_all(&dir).await.map_err(|e| format!("Could not create updates folder: {e}"))?;
                let path = dir.join(super::self_update::safe_file_name(&name));
                tokio::fs::write(&path, &bytes).await.map_err(|e| format!("Could not save update file: {e}"))?;
                if let Err(e) = super::self_update::validate_installer_file(&path) {
                    let _ = tokio::fs::remove_file(&path).await;
                    return Err(e);
                }
                Ok(path.to_string_lossy().into_owned())
            },
            |r| Message::Update(UpdateMsg::Downloaded(r)),
        )
    }

    /// Starts the helper that installs the downloaded update after this process exits.
    pub(crate) fn install_downloaded_update(&mut self) -> Task<Message> {
        let Some(path) = self.update.downloaded_path.clone() else {
            self.toast(BadgeKind::Warning, "Download an update first.");
            return Task::none();
        };
        if self.update.installing {
            return Task::none();
        }
        let Ok(exe) = std::env::current_exe() else {
            self.toast_error("Could not locate the running Patchwork executable.");
            return Task::none();
        };
        let pid = std::process::id();
        let expected_version = match &self.update.result {
            Some(Ok(Some(info))) => info.version.clone(),
            _ => String::new(),
        };
        self.update.installing = true;
        Task::perform(
            async move {
                super::run_blocking(move || {
                    super::self_update::launch_update(std::path::Path::new(&path), &exe, pid, &expected_version)
                })
                .await
                .and_then(|x| x)
                .map(|p| p.to_string_lossy().into_owned())
            },
            |r| Message::Update(UpdateMsg::InstallStarted(r)),
        )
    }
}

enum ActionsControl {
    Rerun,
    RerunFailed,
}

fn readable_reason(reason: &str) -> &str {
    match reason {
        "assign" => "Assigned",
        "author" => "You authored this",
        "comment" => "New comment",
        "ci_activity" => "Workflow run",
        "invitation" => "Invitation",
        "manual" => "Subscribed",
        "mention" => "Mentioned",
        "review_requested" => "Review requested",
        "security_alert" => "Security alert",
        "state_change" => "State changed",
        "subscribed" => "Watching",
        "team_mention" => "Team mentioned",
        other => other,
    }
}

fn thread_web_url(t: &NotificationThread) -> String {
    let repo = t.repo_full_name();
    match t.subject.r#type.as_str() {
        "Issue" | "PullRequest" => match t.subject_number() {
            Some(n) => {
                let kind = if t.subject.r#type == "PullRequest" { "pull" } else { "issues" };
                format!("https://github.com/{repo}/{kind}/{n}")
            }
            None => format!("https://github.com/{repo}"),
        },
        "Release" => format!("https://github.com/{repo}/releases"),
        "Commit" => format!("https://github.com/{repo}/commits"),
        "Discussion" => format!("https://github.com/{repo}/discussions"),
        _ => format!("https://github.com/{repo}"),
    }
}

fn merge_search_results(existing: &mut SearchResults, incoming: SearchResults) {
    match (existing, incoming) {
        (SearchResults::Repos(a), SearchResults::Repos(b)) => a.extend(b),
        (SearchResults::Code(a), SearchResults::Code(b)) => a.extend(b),
        (SearchResults::Issues(a), SearchResults::Issues(b)) => a.extend(b),
        (SearchResults::Users(a), SearchResults::Users(b)) => a.extend(b),
        (SearchResults::Commits(a), SearchResults::Commits(b)) => a.extend(b),
        _ => {}
    }
}

/// Simple dotted numeric version comparison ("1.10.0" > "1.9.3").
pub(crate) fn version_is_newer(candidate: &str, current: &str) -> bool {
    fn parts(v: &str) -> Vec<u64> {
        v.split(['.', '-', '+']).take(3).map(|p| p.parse::<u64>().unwrap_or(0)).collect()
    }
    let a = parts(candidate);
    let b = parts(current);
    for i in 0..3 {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Loads issue templates from `.github/ISSUE_TEMPLATE` (markdown and YAML forms).
pub(crate) async fn load_issue_templates(gh: crate::github::GitHub, owner: String, repo: String) -> Result<Vec<(String, String, String)>, String> {
    let items = match gh.contents(&owner, &repo, ".github/ISSUE_TEMPLATE", None).await {
        Ok(items) => items,
        Err(_) => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for item in items.into_iter().filter(|i| i.is_file()).take(12) {
        let lower = item.name.to_ascii_lowercase();
        if !(lower.ends_with(".md") || lower.ends_with(".yml") || lower.ends_with(".yaml")) {
            continue;
        }
        let raw = match item.decoded_content() {
            Some(b) => String::from_utf8_lossy(&b).into_owned(),
            None => match gh.raw_content(&owner, &repo, &item.path, None).await {
                Ok(b) => String::from_utf8_lossy(&b).into_owned(),
                Err(_) => continue,
            },
        };
        let (name, description, body) = parse_issue_template(&item.name, &raw);
        out.push((name, description, body));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn parse_issue_template(filename: &str, raw: &str) -> (String, String, String) {
    let trimmed = raw.trim_start_matches('\u{feff}');
    if trimmed.starts_with("---") {
        let mut parts = trimmed.splitn(3, "---");
        let _ = parts.next();
        let front = parts.next().unwrap_or("");
        let body = parts.next().unwrap_or("").trim().to_string();
        let mut name = String::new();
        let mut description = String::new();
        for line in front.lines() {
            if let Some((k, v)) = line.split_once(':') {
                let v = v.trim().trim_matches('"').trim_matches('\'').to_string();
                match k.trim() {
                    "name" => name = v,
                    "description" => description = v,
                    _ => {}
                }
            }
        }
        if filename.to_ascii_lowercase().ends_with(".md") || !front.contains("body:") {
            if name.is_empty() {
                name = filename.trim_end_matches(".md").to_string();
            }
            return (name, description, body);
        }
    }
    // YAML issue form: collect simple `name:` / `description:` and attribute bodies of textarea inputs.
    let mut name = String::new();
    let mut description = String::new();
    let mut body_parts: Vec<String> = Vec::new();
    let mut in_body_block = false;
    let mut block_indent = 0usize;
    for line in trimmed.lines() {
        let indent = line.len() - line.trim_start().len();
        let t = line.trim();
        if in_body_block {
            if t.is_empty() {
                continue;
            }
            if indent <= block_indent {
                in_body_block = false;
            } else {
                body_parts.push(t.to_string());
                continue;
            }
        }
        if let Some((k, v)) = t.split_once(':') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            match key {
                "name" if name.is_empty() => name = val.to_string(),
                "description" if description.is_empty() => description = val.to_string(),
                "body" if t.starts_with("body:") => {
                    in_body_block = true;
                    block_indent = indent;
                }
                _ => {}
            }
        }
    }
    if name.is_empty() {
        name = filename.trim_end_matches(".yml").trim_end_matches(".yaml").to_string();
    }
    let body = if body_parts.is_empty() { String::new() } else { body_parts.join("\n\n") };
    (name, description, body)
}

/// Loads the repository's pull request template, if one exists in a standard location.
pub(crate) async fn load_pull_template(gh: crate::github::GitHub, owner: String, repo: String) -> Result<Option<String>, String> {
    let candidates = [
        ".github/pull_request_template.md",
        ".github/PULL_REQUEST_TEMPLATE.md",
        ".github/Pull_Request_Template.md",
        "pull_request_template.md",
        "PULL_REQUEST_TEMPLATE.md",
        "docs/pull_request_template.md",
    ];
    for path in candidates {
        let raw = match gh.raw_content(&owner, &repo, path, None).await {
            Ok(b) => b,
            Err(_) => continue,
        };
        let text = String::from_utf8_lossy(&raw).into_owned();
        if !text.trim().is_empty() {
            return Ok(Some(text));
        }
    }
    Ok(None)
}

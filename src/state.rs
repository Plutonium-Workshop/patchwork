//! All UI state types for Patchwork. Kept in one module so the message, update and view
//! modules can share them without circular dependencies.

use crate::auth::Secret;
use crate::cloudflare::{
    AnalyticsRange, CloudflareAccount, CloudflareClient, CloudflareTunnel, CloudflareZone, DnsRecord,
    DnsRecordInput, PagesDeployment, PagesProject, TunnelRouteGroup, WorkerDeployment, WorkerScript,
};
use crate::config::{AccentChoice, MergeMethod, Settings, ThemeChoice};
use crate::db::{
    AccountRow, CloudflareCredentialRow, GitCommandRow, LocalRepoRow, LocalTemplateRow, RecentRepo,
    Workspace, WorkspaceRepo,
};
use crate::git::{BranchInfo, CommitNode, FileDiff, InProgress, RemoteInfo, RepoStatus, StashEntry, TagInfo};
use crate::github::types::*;
use crate::github::RateInfo;
use crate::theme::Colors;
use iced::widget::text_editor;
use iced::window;
pub use crate::review::PendingReviewComment;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

// ---------- Generic loading wrapper ----------

#[derive(Clone, Debug, Default)]
pub enum Load<T> {
    #[default]
    Idle,
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
    pub fn ready_mut(&mut self) -> Option<&mut T> {
        match self {
            Load::Ready(v) => Some(v),
            _ => None,
        }
    }
    pub fn is_loading(&self) -> bool {
        matches!(self, Load::Loading)
    }
    pub fn error(&self) -> Option<&str> {
        match self {
            Load::Failed(e) => Some(e),
            _ => None,
        }
    }
    pub fn set_loading(&mut self) {
        *self = Load::Loading;
    }
    pub fn from_result(r: Result<T, String>) -> Load<T> {
        match r {
            Ok(v) => Load::Ready(v),
            Err(e) => Load::Failed(e),
        }
    }
}

// ---------- Routes ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Dashboard,
    Activity,
    Notifications,
    Search,
    Repositories,
    Templates,
    RemoteRepo { owner: String, name: String },
    Issues,
    Pulls,
    Actions,
    Gists,
    Organizations,
    Profile { login: String },
    Local,
    Branches,
    Stashes,
    GitHistory,
    History,
    Compare,
    Workspace,
    Terminal,
    Editor,
    Ports,
    Cloudflare,
    Settings,
}

impl Route {
    pub fn title(&self) -> String {
        match self {
            Route::Dashboard => "Dashboard".into(),
            Route::Activity => "Activity".into(),
            Route::Notifications => "Notifications".into(),
            Route::Search => "Search".into(),
            Route::Repositories => "Repositories".into(),
            Route::Templates => "Templates".into(),
            Route::RemoteRepo { owner, name } => format!("{owner}/{name}"),
            Route::Issues => "Issues".into(),
            Route::Pulls => "Pull requests".into(),
            Route::Actions => "Actions".into(),
            Route::Gists => "Gists".into(),
            Route::Organizations => "Organizations".into(),
            Route::Profile { login } => format!("@{login}"),
            Route::Local => "Local changes".into(),
            Route::Branches => "Branches".into(),
            Route::Stashes => "Stashes".into(),
            Route::GitHistory => "Git command history".into(),
            Route::History => "History".into(),
            Route::Compare => "Compare".into(),
            Route::Workspace => "Workspace".into(),
            Route::Terminal => "Terminal".into(),
            Route::Editor => "Editor".into(),
            Route::Ports => "Ports & tunnels".into(),
            Route::Cloudflare => "Cloudflare".into(),
            Route::Settings => "Settings".into(),
        }
    }

    /// Stable string used to restore the route between sessions.
    pub fn to_key(&self) -> String {
        match self {
            Route::Dashboard => "dashboard".into(),
            Route::Activity => "activity".into(),
            Route::Notifications => "notifications".into(),
            Route::Search => "search".into(),
            Route::Repositories => "repositories".into(),
            Route::Templates => "templates".into(),
            Route::RemoteRepo { owner, name } => format!("repo:{owner}/{name}"),
            Route::Issues => "issues".into(),
            Route::Pulls => "pulls".into(),
            Route::Actions => "actions".into(),
            Route::Gists => "gists".into(),
            Route::Organizations => "organizations".into(),
            Route::Profile { login } => format!("profile:{login}"),
            Route::Local => "local".into(),
            Route::Branches => "branches".into(),
            Route::Stashes => "stashes".into(),
            Route::GitHistory => "git_history".into(),
            Route::History => "history".into(),
            Route::Compare => "compare".into(),
            Route::Workspace => "workspace".into(),
            Route::Terminal => "terminal".into(),
            Route::Editor => "editor".into(),
            Route::Ports => "ports".into(),
            Route::Cloudflare => "cloudflare".into(),
            Route::Settings => "settings".into(),
        }
    }

    pub fn from_key(key: &str) -> Option<Route> {
        let k = key.trim();
        if let Some(rest) = k.strip_prefix("repo:") {
            let (owner, name) = rest.split_once('/')?;
            return Some(Route::RemoteRepo { owner: owner.to_string(), name: name.to_string() });
        }
        if let Some(login) = k.strip_prefix("profile:") {
            return Some(Route::Profile { login: login.to_string() });
        }
        Some(match k {
            "dashboard" => Route::Dashboard,
            "activity" => Route::Activity,
            "notifications" => Route::Notifications,
            "search" => Route::Search,
            "repositories" => Route::Repositories,
            "templates" => Route::Templates,
            "issues" => Route::Issues,
            "pulls" => Route::Pulls,
            "actions" => Route::Actions,
            "gists" => Route::Gists,
            "organizations" => Route::Organizations,
            "local" => Route::Local,
            "branches" => Route::Branches,
            "stashes" => Route::Stashes,
            "git_history" => Route::GitHistory,
            "history" => Route::History,
            "compare" => Route::Compare,
            "workspace" => Route::Workspace,
            "terminal" => Route::Terminal,
            "editor" => Route::Editor,
            "ports" => Route::Ports,
            "cloudflare" => Route::Cloudflare,
            "settings" => Route::Settings,
            _ => return None,
        })
    }
}

// ---------- Toasts & modals ----------

/// How long a toast stays on screen before it starts to leave.
pub const TOAST_LIFETIME: std::time::Duration = std::time::Duration::from_secs(6);

#[derive(Clone, Debug)]
pub struct Toast {
    pub id: u64,
    pub kind: crate::ui::style::BadgeKind,
    pub text: String,
    pub created: Instant,
}

#[derive(Clone, Debug)]
pub struct ConfirmDialog {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
    pub danger: bool,
    pub action: PendingAction,
}

#[derive(Clone, Debug)]
pub enum PendingAction {
    DeleteRepo { owner: String, repo: String },
    ArchiveRepo { owner: String, repo: String, archived: bool },
    DeleteRelease { owner: String, repo: String, id: i64 },
    DeleteRemoteBranch { owner: String, repo: String, name: String },
    DeleteRemoteTag { owner: String, repo: String, name: String },
    DeleteLocalBranch { name: String, force: bool },
    DeleteLabel { owner: String, repo: String, name: String },
    DeleteMilestone { owner: String, repo: String, number: i64 },
    DeleteGist { id: String },
    DeleteWebhook { owner: String, repo: String, id: i64 },
    DeleteDeployKey { owner: String, repo: String, id: i64 },
    DeleteSecret { owner: String, repo: String, name: String },
    DeleteVariable { owner: String, repo: String, name: String },
    DeletePackageVersion { namespace_kind: String, namespace: String, package_type: String, package_name: String, version_id: i64 },
    DeleteCodespace { name: String },
    RemoveCollaborator { owner: String, repo: String, login: String },
    DiscardFiles { paths: Vec<String> },
    RemoveWorkspace { id: i64 },
    RemoveWorkspaceRepo { workspace_id: i64, path: String },
    RemoveLocalRepo { path: String },
    DeleteStash { index: usize },
    DeleteRemoteTrackingBranch { name: String },
    DeleteReleaseAsset { owner: String, repo: String, asset_id: i64 },
    DeleteLocalTemplate { id: i64 },
    ClearGitHistory,
    DisconnectCloudflare { id: i64, label: String },
    DeleteDnsRecord { zone_id: String, record_id: String, name: String },
    DeleteDnsRecords { zone_id: String, record_ids: Vec<String> },
    RollbackCloudflarePagesDeployment { account_id: String, project: String, deployment_id: String },
    DeleteCloudflareWorker { account_id: String, name: String },
    DeleteCloudflarePagesProject { account_id: String, name: String },
    DeleteCloudflareTunnel { account_id: String, tunnel_id: String, name: String },
    DeleteRemote { name: String },
    DeleteLocalTag { name: String },
    Logout { id: i64, login: String },
    DeleteComment { owner: String, repo: String, comment_id: i64, thread_key: Option<String> },
    DeleteReviewComment { owner: String, repo: String, comment_id: i64 },
    CancelWorkflowRun { owner: String, repo: String, run_id: i64 },
    ClosePull { owner: String, repo: String, number: u64 },
    DeleteRemoteRepoComment { owner: String, repo: String, comment_id: i64 },
    DeleteRemoteFile { owner: String, repo: String, path: String, sha: String, branch: String },
    ForcePush,
    CloseEditorFile { id: u64 },
    InstallUpdate,
    UndoLastCommit,
    LeaveEditor { route: Route },
    CloseApp,
}

/// Free-text prompt dialog used for actions that need one value (for example a repository transfer).
#[derive(Clone, Debug)]
pub struct PromptForm {
    pub title: String,
    pub label: String,
    pub value: String,
    pub confirm_label: String,
    pub busy: bool,
    pub error: Option<String>,
    pub action: PromptAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptAction {
    TransferRepo { owner: String, repo: String },
    NewRemote,
    EditRemote { name: String },
    NewTag,
    InitRepo,
    NewRemoteFile { owner: String, repo: String, branch: String },
}

#[derive(Clone, Debug)]
pub struct CreateRepoForm {
    pub name: String,
    pub description: String,
    pub private: bool,
    pub auto_init: bool,
    pub gitignore: String,
    pub license: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct NewIssueForm {
    pub owner: String,
    pub repo: String,
    pub title: String,
    pub body: String,
    pub labels_input: String,
    pub assignee: String,
    pub busy: bool,
    pub error: Option<String>,
    pub templates: Vec<(String, String, String)>, // (name, description, body)
    pub template_loading: bool,
}

#[derive(Clone, Debug, Default)]
pub struct NewPullForm {
    pub owner: String,
    pub repo: String,
    pub title: String,
    pub body: String,
    pub head: String,
    pub base: String,
    pub draft: bool,
    pub busy: bool,
    pub error: Option<String>,
    pub template_loaded: bool,
    pub branches: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CloneForm {
    pub url: String,
    pub dest_dir: String,
    pub folder_name: String,
    pub branch: String,
    pub depth: String,
    pub submodules: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchFormMode {
    Create,
    Rename(String),
    CreateRemote { owner: String, repo: String, start_sha: String, start_point: String },
    CreateTag { owner: String, repo: String, start_sha: String },
}

#[derive(Clone, Debug)]
pub struct BranchForm {
    pub mode: BranchFormMode,
    pub name: String,
    pub checkout: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct WorkspaceForm {
    pub id: Option<i64>,
    pub name: String,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ReleaseForm {
    pub owner: String,
    pub repo: String,
    pub id: Option<i64>,
    pub tag: String,
    pub target: String,
    pub previous_tag: String,
    pub name: String,
    pub body: String,
    pub draft: bool,
    pub prerelease: bool,
    pub generating_notes: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CloneUiState {
    pub pending: bool,
    pub running: bool,
    pub url: String,
    pub destination: String,
    pub stage: String,
    pub detail: String,
    pub percent: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct LabelForm {
    pub owner: String,
    pub repo: String,
    pub name: String,
    pub color: String,
    pub description: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MilestoneForm {
    pub owner: String,
    pub repo: String,
    pub title: String,
    pub description: String,
    pub due_on: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct GistFileEdit {
    pub name: String,
    pub content: String,
    pub original_name: Option<String>,
    pub removed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct GistForm {
    pub id: Option<String>,
    pub description: String,
    pub files: Vec<GistFileEdit>,
    pub public: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct WebhookForm {
    pub owner: String,
    pub repo: String,
    pub url: String,
    pub content_type: String,
    pub secret: String,
    pub events: String,
    pub active: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DeployKeyForm {
    pub owner: String,
    pub repo: String,
    pub title: String,
    pub key: String,
    pub read_only: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct SecretForm {
    pub owner: String,
    pub repo: String,
    pub name: String,
    pub value: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct VariableForm {
    pub owner: String,
    pub repo: String,
    pub name: String,
    pub value: String,
    pub editing: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Modal {
    Confirm(ConfirmDialog),
    CreateRepo(CreateRepoForm),
    NewIssue(NewIssueForm),
    NewPull(NewPullForm),
    Clone(CloneForm),
    Branch(BranchForm),
    Workspace(WorkspaceForm),
    Release(ReleaseForm),
    Label(LabelForm),
    Milestone(MilestoneForm),
    Gist(GistForm),
    Webhook(WebhookForm),
    DeployKey(DeployKeyForm),
    Secret(SecretForm),
    Variable(VariableForm),
    Prompt(PromptForm),
}

#[derive(Clone, Debug)]
pub enum ModalMsg {
    Close,
    Confirm,
    CreateRepoName(String),
    CreateRepoDescription(String),
    CreateRepoPrivate(bool),
    CreateRepoAutoInit(bool),
    CreateRepoGitignore(String),
    CreateRepoLicense(String),
    CreateRepoSubmit,
    IssueTitle(String),
    IssueBody(String),
    IssueLabels(String),
    IssueAssignee(String),
    IssueSubmit,
    IssueUseTemplate(usize),
    PullTitle(String),
    PullBody(String),
    PullHead(String),
    PullBase(String),
    PullDraft(bool),
    PullSubmit,
    CloneUrl(String),
    CloneDest(String),
    CloneBranch(String),
    CloneDepth(String),
    CloneSubmodules(bool),
    CloneSubmit,
    BranchName(String),
    BranchCheckout(bool),
    BranchSubmit,
    WorkspaceName(String),
    WorkspaceSubmit,
    ReleaseTag(String),
    ReleaseTarget(String),
    ReleasePreviousTag(String),
    ReleaseGenerateNotes,
    ReleaseNotesGenerated(Result<GeneratedReleaseNotes, String>),
    ReleaseName(String),
    ReleaseBody(String),
    ReleaseDraft(bool),
    ReleasePrerelease(bool),
    ReleaseSubmit,
    LabelName(String),
    LabelColor(String),
    LabelDescription(String),
    LabelSubmit,
    MilestoneTitle(String),
    MilestoneDescription(String),
    MilestoneDue(String),
    MilestoneSubmit,
    GistDescription(String),
    GistPublic(bool),
    GistFileName(usize, String),
    GistFileContent(usize, String),
    GistFileAdd,
    GistFileRemove(usize),
    GistSubmit,
    WebhookUrl(String),
    WebhookContentType(String),
    WebhookSecret(String),
    WebhookEvents(String),
    WebhookActive(bool),
    WebhookSubmit,
    DeployKeyTitle(String),
    DeployKeyKey(String),
    DeployKeyReadOnly(bool),
    DeployKeySubmit,
    SecretName(String),
    SecretValue(String),
    SecretSubmit,
    VariableName(String),
    VariableValue(String),
    VariableSubmit,
    PromptValue(String),
    PromptSubmit,
    ComposerAction(text_editor::Action),
    ComposerPreview(bool),
    ComposerHeight(f32),
    ComposerAttach,
    ComposerFilePicked(Option<PathBuf>),
    ComposerFileDropped(PathBuf),
    ComposerHover(bool),
    ComposerRemoveAttachment(usize),
    IssueTemplatesLoaded(Result<Vec<(String, String, String)>, String>),
    PullTemplateLoaded(Result<Option<String>, String>),
    PullBranchesLoaded(Result<(Vec<String>, String), String>),
    CreateRepoDone(Result<(String, String), String>),
    CreateIssueDone(Result<(String, String, u64), String>),
    CreatePullDone(Result<(String, String, u64), String>),
    CloneDone(Result<String, String>),
    CloneStarted(Result<(), String>),
    CloneCancelled,
    BranchDone { result: Result<String, String>, remote: bool },
    ReleaseDone(Result<String, String>),
    AdminDone(Result<String, String>),
    GistDone(Result<String, String>),
    PromptDone { result: Result<String, String>, target_repo: Option<(String, String)>, target_local: Option<String>, refresh_local: bool },
}

// ---------- Login ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginMethod {
    Token,
    OAuth,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceAuth {
    pub device_code: Secret,
    pub user_code: String,
    pub verification_uri: String,
    /// OAuth App client ID used to start this device authorization (needed for polling).
    pub client_id: String,
    pub expires_at: i64,
    pub interval: u64,
}

#[derive(Clone, Debug)]
pub struct LoginUi {
    pub method: LoginMethod,
    pub token_input: String,
    pub show_token: bool,
    pub client_id_input: String,
    pub busy: bool,
    pub error: Option<String>,
    pub device: Option<DeviceAuth>,
    pub status: String,
    pub next_poll: Option<Instant>,
    pub guest: bool,
}

impl Default for LoginUi {
    fn default() -> Self {
        LoginUi {
            method: LoginMethod::OAuth,
            token_input: String::new(),
            show_token: false,
            client_id_input: String::new(),
            busy: false,
            error: None,
            device: None,
            status: String::new(),
            next_poll: None,
            guest: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum LoginMsg {
    SetMethod(LoginMethod),
    TokenInput(String),
    ToggleShowToken,
    ClientIdInput(String),
    SubmitToken,
    StartDeviceFlow,
    DeviceFlowOpenBrowser,
    DeviceFlowCancel,
    ContinueAsGuest,
    BackToLogin,
    DismissError,
    TokenValidated { token: Secret, result: Result<(crate::auth::TokenUser, Vec<String>), String> },
    DeviceRequested { client_id: String, result: Result<crate::auth::DeviceCode, String> },
    DevicePolled(Result<crate::auth::TokenPoll, String>),
    DeviceAuthorized { token: Secret, scopes: Vec<String> },
}

// ---------- Shell ----------

#[derive(Clone, Debug)]
pub struct PaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    /// True while the palette is in Ctrl+P quick-open mode (repos, branches, settings).
    pub quick_open: bool,
}

impl Default for PaletteState {
    fn default() -> Self {
        PaletteState { open: false, query: String::new(), selected: 0, quick_open: false }
    }
}

/// Number of pages in the first-run welcome tour.
pub const TUTORIAL_STEP_COUNT: usize = 6;

/// First-run welcome tour overlay state.
#[derive(Clone, Debug, Default)]
pub struct TutorialState {
    pub open: bool,
    pub step: usize,
    /// True when the tour was opened from guest mode, so the GitHub step shows a hint.
    pub is_guest: bool,
}

impl TutorialState {
    pub fn current_step(&self) -> usize {
        self.step.min(TUTORIAL_STEP_COUNT.saturating_sub(1))
    }
    pub fn is_last_step(&self) -> bool {
        self.current_step() + 1 >= TUTORIAL_STEP_COUNT
    }
    /// Advances one step. Returns `true` when already on the last step, so the caller can close
    /// and save the tour instead of advancing past the end.
    pub fn advance(&mut self) -> bool {
        if self.is_last_step() {
            true
        } else {
            self.step = self.current_step() + 1;
            false
        }
    }
    /// Moves back one step, stopping at the first step.
    pub fn retreat(&mut self) {
        self.step = self.current_step().saturating_sub(1);
    }
}

#[derive(Clone, Debug)]
pub enum TutorialMsg {
    Open,
    Next,
    Back,
    Skip,
    /// Swallows clicks on the dimmed backdrop behind the tour.
    Noop,
}

#[derive(Clone, Debug)]
pub enum PaletteMsg {
    Open,
    OpenQuick,
    Close,
    Query(String),
    Select(usize),
    MoveUp,
    MoveDown,
    Execute,
    ExecuteIndex(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CommandId {
    Navigate(Route),
    Refresh,
    ToggleSidebar,
    OpenPalette,
    QuickOpen,
    SwitchBranch(String),
    NewTerminal,
    TerminalInRepo,
    OpenSettingsSection(SettingsSection),
    OpenTutorial,
    Theme(ThemeChoice),
    Accent(AccentChoice),
    SwitchAccount(i64),
    LogoutCurrent,
    SwitchWorkspace(i64),
    OpenLocalRepo(String),
    LocalFetch,
    LocalPull,
    LocalPush,
    LocalPublish,
    LocalCommit,
    LocalRefresh,
    OpenRepository,
    NewBranchDialog,
    NewWorkspaceDialog,
    AddCurrentRepoToWorkspace,
    OpenCurrentInExplorer,
    OpenCurrentInEditor,
    OpenCurrentInTerminal,
    SaveEditorFile,
    SaveAllEditorFiles,
    EditorGoToLine,
    ToggleEditorPreview,
    CloseEditorFile,
    OpenFileDialog,
    CheckUpdates,
    ClearHttpCache,
    OpenInBrowser(String),
    CopyText(String, String),
    GoBack,
    DismissAuthExpired,
    CopyDiagnostics,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaletteEntry {
    pub label: String,
    pub hint: String,
    pub icon: &'static str,
    pub group: &'static str,
    pub command: CommandId,
}

#[derive(Clone, Debug)]
pub struct UpdateState {
    pub checking: bool,
    pub result: Option<Result<Option<UpdateInfo>, String>>,
    pub last_checked: Option<i64>,
    pub downloading: bool,
    pub downloaded_path: Option<String>,
    pub installing: bool,
}

impl Default for UpdateState {
    fn default() -> Self {
        UpdateState { checking: false, result: None, last_checked: None, downloading: false, downloaded_path: None, installing: false }
    }
}

impl UpdateState {
    /// The newer release reported by the last successful check, when one is available.
    pub fn available_update(&self) -> Option<&UpdateInfo> {
        match &self.result {
            Some(Ok(Some(info))) => Some(info),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub html_url: String,
    pub notes: String,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
}

// ---------- Repos ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoTab {
    Mine,
    Starred,
    Explore,
    Recent,
}

impl RepoTab {
    pub const ALL: [RepoTab; 4] = [RepoTab::Mine, RepoTab::Starred, RepoTab::Explore, RepoTab::Recent];
    pub fn label(self) -> &'static str {
        match self {
            RepoTab::Mine => "My repositories",
            RepoTab::Starred => "Starred",
            RepoTab::Explore => "Explore",
            RepoTab::Recent => "Recently visited",
        }
    }
}

#[derive(Default)]
pub struct ReposState {
    pub tab: RepoTab,
    pub mine: Load<Vec<Repo>>,
    pub starred: Load<Vec<Repo>>,
    pub explore: Load<Vec<Repo>>,
    pub explore_query: String,
    pub filter: String,
    /// Selected organization filter (`owner.login`); empty means all organizations.
    pub org_filter: String,
    pub sort: RepoSort,
    pub loaded_mine: bool,
    pub loaded_starred: bool,
}

/// Ordering applied to repository lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RepoSort {
    /// Best match for the filter text (name hits first, then topics, description, stars).
    #[default]
    Relevance,
    RecentlyUpdated,
    MostStars,
    Name,
}

impl RepoSort {
    pub const ALL: [RepoSort; 4] = [RepoSort::Relevance, RepoSort::RecentlyUpdated, RepoSort::MostStars, RepoSort::Name];
    pub fn label(self) -> &'static str {
        match self {
            RepoSort::Relevance => "Relevance",
            RepoSort::RecentlyUpdated => "Recently updated",
            RepoSort::MostStars => "Most stars",
            RepoSort::Name => "Name (A-Z)",
        }
    }
}

impl Default for RepoTab {
    fn default() -> Self {
        RepoTab::Mine
    }
}

#[derive(Clone, Debug)]
pub enum ReposMsg {
    SetTab(RepoTab),
    Refresh,
    Filter(String),
    SetOrgFilter(String),
    SetSort(RepoSort),
    ExploreQuery(String),
    ExploreSearch,
    MineLoaded(Result<Vec<Repo>, String>),
    StarredLoaded(Result<Vec<Repo>, String>),
    ExploreLoaded(Result<Vec<Repo>, String>),
    OpenCreateRepo,
    OpenRepo { owner: String, name: String },
    OpenRepoUrl(String),
    CloneRepo { url: String, name: String },
    RecentRemove(String),
}

// ---------- Remote repository ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum RemoteTab {
    #[default]
    Code,
    Commits,
    Branches,
    Tags,
    Issues,
    Pulls,
    Actions,
    Releases,
    Projects,
    Settings,
}

impl RemoteTab {
    pub const ALL: [RemoteTab; 10] = [
        RemoteTab::Code,
        RemoteTab::Commits,
        RemoteTab::Branches,
        RemoteTab::Tags,
        RemoteTab::Issues,
        RemoteTab::Pulls,
        RemoteTab::Actions,
        RemoteTab::Releases,
        RemoteTab::Projects,
        RemoteTab::Settings,
    ];
    pub fn label(self) -> &'static str {
        match self {
            RemoteTab::Code => "Code",
            RemoteTab::Commits => "Commits",
            RemoteTab::Branches => "Branches",
            RemoteTab::Tags => "Tags",
            RemoteTab::Issues => "Issues",
            RemoteTab::Pulls => "Pull requests",
            RemoteTab::Actions => "Actions",
            RemoteTab::Releases => "Releases",
            RemoteTab::Projects => "Projects",
            RemoteTab::Settings => "Settings",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            RemoteTab::Code => "code",
            RemoteTab::Commits => "commits",
            RemoteTab::Branches => "branches",
            RemoteTab::Tags => "tags",
            RemoteTab::Issues => "issues",
            RemoteTab::Pulls => "pulls",
            RemoteTab::Actions => "actions",
            RemoteTab::Releases => "releases",
            RemoteTab::Projects => "projects",
            RemoteTab::Settings => "settings",
        }
    }
    pub fn from_key(k: &str) -> RemoteTab {
        RemoteTab::ALL.into_iter().find(|t| t.key() == k).unwrap_or(RemoteTab::Code)
    }
}

#[derive(Clone, Debug)]
pub struct RemoteFileView {
    pub path: String,
    pub language: String,
    pub size: u64,
    pub sha: String,
    pub content: RemoteFileContent,
    pub from_commit: Option<String>,
    pub history: Load<Vec<Commit>>,
    pub show_history: bool,
    pub editing: bool,
    pub edit_buffer: String,
    pub commit_message: String,
    pub saving: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum RemoteFileContent {
    Text { lines: Vec<Vec<crate::syntax::StyledSpan>>, raw: String },
    Image { data: Vec<u8>, mime: String },
    Binary { size: u64 },
    Loading,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct RemoteCommitDetail {
    pub sha: String,
    pub commit: Option<Commit>,
    pub diffs: Vec<FileDiff>,
    pub error: Option<String>,
    pub loading: bool,
}

#[derive(Clone, Debug, Default)]
pub struct RepoEditForm {
    pub description: String,
    pub homepage: String,
    pub topics: String,
    pub default_branch: String,
    pub has_issues: bool,
    pub has_wiki: bool,
    pub has_projects: bool,
    pub has_discussions: bool,
    pub allow_squash_merge: bool,
    pub allow_merge_commit: bool,
    pub allow_rebase_merge: bool,
    pub delete_branch_on_merge: bool,
    pub initialized: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectFieldEdit {
    pub project_id: String,
    pub item_id: String,
    pub field_id: String,
    pub field_name: String,
    pub data_type: String,
    pub options: Vec<ProjectFieldOption>,
    pub value: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectAddState {
    pub project_id: String,
    pub candidates: Load<Vec<ProjectItemCandidate>>,
    pub selected: Option<String>,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct RemoteRepoState {
    pub owner: String,
    pub name: String,
    pub repo: Load<Repo>,
    pub tab: RemoteTab,
    pub starred: Option<bool>,
    pub watching: Option<(bool, bool)>,
    pub current_ref: Option<String>,
    pub path: String,
    pub contents: Load<Vec<ContentItem>>,
    pub readme: Load<Option<(String, String)>>, // (name, markdown)
    pub file_view: Option<RemoteFileView>,
    pub branches: Load<Vec<Branch>>,
    pub commits: Load<Vec<Commit>>,
    pub commit_detail: Option<RemoteCommitDetail>,
    pub tags: Load<Vec<Tag>>,
    pub issues: Load<Vec<Issue>>,
    pub issues_state: String,
    pub pulls: Load<Vec<PullRequest>>,
    pub pulls_state: String,
    pub releases: Load<Vec<Release>>,
    pub release_action_busy: bool,
    pub projects: Load<Vec<ProjectV2>>,
    pub project_edit: Option<ProjectFieldEdit>,
    pub project_add: Option<ProjectAddState>,
    pub project_busy: bool,
    pub project_error: Option<String>,
    pub collaborators: Load<Vec<Collaborator>>,
    pub webhooks: Load<Vec<Webhook>>,
    pub deploy_keys: Load<Vec<DeployKey>>,
    pub secrets: Load<Vec<crate::github::types::Secret>>,
    pub variables: Load<Vec<Variable>>,
    pub edit: RepoEditForm,
    pub saving: bool,
    pub loading_contents: bool,
    pub clone_busy: bool,
    pub error: Option<String>,
    pub repo_loaded_for: String,
}

#[derive(Clone, Debug)]
pub enum RemoteMsg {
    Open { owner: String, name: String },
    OpenTab(RemoteTab),
    Refresh,
    RepoLoaded(Result<Repo, String>),
    MetaLoaded { starred: Option<bool>, watch: Option<(bool, bool)> },
    ContentsLoaded(Result<Vec<ContentItem>, String>),
    ReadmeLoaded(Result<Option<(String, String)>, String>),
    OpenDir(String),
    UpDir,
    OpenFile { path: String, sha: String, size: u64, from_commit: Option<String> },
    FileContentLoaded { path: String, result: Result<(RemoteFileContent, String), String> },
    CloseFile,
    ToggleHistory,
    HistoryLoaded(Result<Vec<Commit>, String>),
    StartEditFile,
    CancelEditFile,
    EditBuffer(String),
    EditCommitMessage(String),
    SaveRemoteFile,
    SaveRemoteFileDone(Result<String, String>),
    BranchesLoaded(Result<Vec<Branch>, String>),
    SelectRef(String),
    CommitsLoaded(Result<Vec<Commit>, String>),
    LoadMoreCommits,
    MoreCommitsLoaded(Result<Vec<Commit>, String>),
    OpenCommit(String),
    CommitLoaded { sha: String, result: Result<(Commit, Vec<FileDiff>), String> },
    CloseCommit,
    TagsLoaded(Result<Vec<Tag>, String>),
    IssuesLoaded(Result<Vec<Issue>, String>),
    SetIssuesState(String),
    PullsLoaded(Result<Vec<PullRequest>, String>),
    SetPullsState(String),
    ReleasesLoaded(Result<Vec<Release>, String>),
    UploadReleaseAsset(i64),
    DeleteReleaseAsset { release_id: i64, asset_id: i64 },
    DownloadReleaseAsset { url: String, name: String },
    ReleaseAssetActionDone(Result<String, String>),
    ProjectsLoaded(Result<Vec<ProjectV2>, String>),
    ProjectAddStart(String),
    ProjectAddCancel,
    ProjectAddSelect(String),
    ProjectAddSubmit,
    ProjectCandidatesLoaded { project_id: String, result: Result<Vec<ProjectItemCandidate>, String> },
    ProjectEditField(ProjectFieldEdit),
    ProjectEditValue(String),
    ProjectEditCancel,
    ProjectEditSubmit,
    ProjectMoveStatus { project_id: String, item_id: String, option_id: String },
    ProjectAddDone(Result<String, String>),
    ProjectEditDone(Result<String, String>),
    ProjectMoveDone(Result<String, String>),
    CollaboratorsLoaded(Result<Vec<Collaborator>, String>),
    WebhooksLoaded(Result<Vec<Webhook>, String>),
    KeysLoaded(Result<Vec<DeployKey>, String>),
    SecretsLoaded(Result<Vec<crate::github::types::Secret>, String>),
    VariablesLoaded(Result<Vec<Variable>, String>),
    ToggleStar,
    StarDone(Result<bool, String>),
    SetWatch { subscribed: bool, ignored: bool },
    WatchDone(Result<(), String>),
    Fork,
    ForkDone(Result<Repo, String>),
    Clone,
    CloneDone(Result<(String, crate::git::Git), String>),
    EditField(String),
    EditHomepage(String),
    EditTopics(String),
    EditDefaultBranch(String),
    EditHasIssues(bool),
    EditHasWiki(bool),
    EditHasProjects(bool),
    EditHasDiscussions(bool),
    EditAllowSquash(bool),
    EditAllowMerge(bool),
    EditAllowRebase(bool),
    EditDeleteBranchOnMerge(bool),
    SaveRepo,
    SaveRepoDone(Result<Repo, String>),
    ArchiveToggle,
    DeleteRepo,
    TransferRepo,
    NewRelease,
    EditRelease(i64),
    DeleteRelease(i64),
    NewLabel,
    DeleteLabel(String),
    NewMilestone,
    DeleteMilestone(i64),
    NewWebhook,
    DeleteWebhook(i64),
    PingWebhook(i64),
    NewDeployKey,
    DeleteDeployKey(i64),
    NewSecret,
    DeleteSecret(String),
    NewVariable,
    EditVariable(String, String),
    DeleteVariable(String),
    NewBranch,
    DeleteBranch(String),
    RenameBranch(String),
    NewTag,
    DeleteTag(String),
    UpdateFile,
    DeleteFile,
    NewFile,
    UploadFile,
    AdminActionDone(Result<String, String>),
    OpenInBrowser,
    BadgeRefresh,
}

// ---------- Issues (detail overlay) ----------

#[derive(Clone, Debug, Default)]
pub struct IssueDetailData {
    pub issue: Issue,
    pub comments: Vec<IssueComment>,
    pub timeline: Vec<TimelineItem>,
    pub reactions: Vec<Reaction>,
    pub labels_all: Vec<Label>,
    pub milestones: Vec<Milestone>,
}

pub struct IssueViewState {
    pub owner: String,
    pub repo: String,
    pub number: u64,
    pub detail: Load<IssueDetailData>,
    pub comment_text: String,
    pub editing_title: bool,
    pub title_input: String,
    pub editing_body: bool,
    pub body_input: String,
    pub editing_comment: Option<(i64, String)>,
    pub label_picker: bool,
    pub assignee_input: String,
    pub new_label_name: String,
    pub new_label_color: String,
    pub busy: bool,
    pub error: Option<String>,
}

impl IssueViewState {
    pub fn new(owner: &str, repo: &str, number: u64) -> Self {
        IssueViewState {
            owner: owner.to_string(),
            repo: repo.to_string(),
            number,
            detail: Load::Loading,
            comment_text: String::new(),
            editing_title: false,
            title_input: String::new(),
            editing_body: false,
            body_input: String::new(),
            editing_comment: None,
            label_picker: false,
            assignee_input: String::new(),
            new_label_name: String::new(),
            new_label_color: "9CD3C0".into(),
            busy: false,
            error: None,
        }
    }
    pub fn key(&self) -> String {
        format!("{}/{}/{}", self.owner, self.repo, self.number)
    }
}

#[derive(Clone, Debug)]
pub enum IssueMsg {
    Open { owner: String, repo: String, number: u64 },
    Close,
    Refresh,
    Loaded { key: String, result: Result<IssueDetailData, String> },
    CommentText(String),
    SubmitComment,
    ToggleCommentEdit(i64, String),
    EditingCommentText(String),
    SaveCommentEdit,
    CancelCommentEdit,
    DeleteComment(i64),
    StartEditTitle,
    TitleInput(String),
    SaveTitle,
    CancelTitle,
    StartEditBody,
    BodyInput(String),
    SaveBody,
    CancelBody,
    ToggleState,
    ToggleLabelPicker,
    ToggleLabel(String),
    NewLabelName(String),
    NewLabelColor(String),
    CreateLabel,
    AssigneeInput(String),
    AssignSelf,
    AssignUser,
    RemoveAssignee(String),
    ClearAssignees,
    SetMilestone(Option<i64>),
    AddReaction(String),
    RemoveReaction(i64),
    ActionDone(Result<String, String>),
    OpenLinked(String, u64),
    OpenInBrowser,
    UseRepo(String, String),
}

// ---------- Pull requests (detail overlay) ----------

#[derive(Clone, Debug, Default)]
pub struct PullDetailData {
    pub pr: PullRequest,
    pub files: Vec<PrFile>,
    pub commits: Vec<Commit>,
    pub reviews: Vec<Review>,
    pub review_comments: Vec<ReviewComment>,
    pub workflows: Vec<WorkflowRun>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullTab {
    Conversation,
    Files,
    Commits,
    Checks,
}

impl PullTab {
    pub const ALL: [PullTab; 4] = [PullTab::Conversation, PullTab::Files, PullTab::Commits, PullTab::Checks];
    pub fn label(self) -> &'static str {
        match self {
            PullTab::Conversation => "Conversation",
            PullTab::Files => "Files changed",
            PullTab::Commits => "Commits",
            PullTab::Checks => "Checks",
        }
    }
}

pub struct InlineCommentForm {
    pub path: String,
    pub line: u64,
    pub side: String,
    pub body: String,
    pub start_line_input: String,
    pub suggestion: bool,
    /// Starting content of the clicked line, used when pre-filling a suggestion.
    pub line_text: String,
    pub content: text_editor::Content,
    pub busy: bool,
    pub error: Option<String>,
}

impl InlineCommentForm {
    pub fn new(path: String, line: u64, side: String, line_text: String, body: String, suggestion: bool) -> Self {
        InlineCommentForm {
            path,
            line,
            side,
            body: body.clone(),
            start_line_input: String::new(),
            suggestion,
            line_text,
            content: text_editor::Content::with_text(&body),
            busy: false,
            error: None,
        }
    }
}

pub struct PullViewState {
    pub owner: String,
    pub repo: String,
    pub number: u64,
    pub detail: Load<PullDetailData>,
    pub tab: PullTab,
    pub comment_text: String,
    pub review_body: String,
    pub review_content: text_editor::Content,
    pub review_event: String,
    pub pending_review: Vec<PendingReviewComment>,
    pub inline: Option<InlineCommentForm>,
    pub reply_to: Option<(i64, String)>,
    pub threads: Load<Vec<ReviewThread>>,
    pub busy: bool,
    pub error: Option<String>,
    pub merge_method: MergeMethod,
    pub merge_title: String,
    pub merge_message: String,
    pub editing_title: bool,
    pub title_input: String,
    pub editing_body: bool,
    pub body_input: String,
    pub selected_file: usize,
    pub editing_comment: Option<(i64, String)>,
}

impl PullViewState {
    pub fn new(owner: &str, repo: &str, number: u64, merge_method: MergeMethod) -> Self {
        PullViewState {
            owner: owner.to_string(),
            repo: repo.to_string(),
            number,
            detail: Load::Loading,
            tab: PullTab::Conversation,
            comment_text: String::new(),
            review_body: String::new(),
            review_content: text_editor::Content::new(),
            review_event: "COMMENT".into(),
            pending_review: Vec::new(),
            inline: None,
            reply_to: None,
            threads: Load::Loading,
            busy: false,
            error: None,
            merge_method,
            merge_title: String::new(),
            merge_message: String::new(),
            editing_title: false,
            title_input: String::new(),
            editing_body: false,
            body_input: String::new(),
            selected_file: 0,
            editing_comment: None,
        }
    }
    pub fn key(&self) -> String {
        format!("{}/{}/{}", self.owner, self.repo, self.number)
    }
}

#[derive(Clone, Debug)]
pub enum PullMsg {
    Open { owner: String, repo: String, number: u64 },
    Close,
    Refresh,
    Loaded { key: String, result: Result<PullDetailData, String> },
    ThreadsLoaded { key: String, result: Result<Vec<ReviewThread>, String> },
    SetTab(PullTab),
    CommentText(String),
    SubmitComment,
    ReviewBody(String),
    ReviewAction(text_editor::Action),
    SetReviewEvent(String),
    SubmitReview,
    ReviewSubmitted { key: String, message: Result<String, String> },
    OpenInline { path: String, line: u64, side: String },
    OpenInlineSuggestion { path: String, line: u64, side: String, line_text: String },
    InlineBody(String),
    InlineAction(text_editor::Action),
    InlineStartLine(String),
    ToggleInlineSuggestion,
    QueueInline,
    RemovePendingComment(usize),
    DiscardPendingReview,
    CancelInline,
    SubmitInline,
    ReplyStart(i64, String, String), // comment_id, author hint, body prefix? store body in reply_to tuple
    ReplyBody(String),
    CancelReply,
    SubmitReply,
    EditReviewComment(i64, String),
    DeleteReviewComment(i64),
    SaveReviewComment(i64, String),
    ResolveThread(String, bool),
    ToggleDraft,
    ToggleState,
    ToggleMergeMethod(MergeMethod),
    MergeTitle(String),
    MergeMessage(String),
    Merge,
    UpdateBranch,
    StartEditTitle,
    TitleInput(String),
    SaveTitle,
    CancelTitle,
    StartEditBody,
    BodyInput(String),
    SaveBody,
    CancelBody,
    SelectFile(usize),
    ActionDone { key: String, message: Result<String, String> },
    OpenIssueRef { number: u64 },
    OpenInBrowser,
    OpenRun { owner: String, repo: String, run_id: i64 },
}

// ---------- Global issues / pulls lists ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListFilter {
    Open,
    Closed,
    All,
}

impl ListFilter {
    pub const ALL: [ListFilter; 3] = [ListFilter::Open, ListFilter::Closed, ListFilter::All];
    pub fn label(self) -> &'static str {
        match self {
            ListFilter::Open => "Open",
            ListFilter::Closed => "Closed",
            ListFilter::All => "All",
        }
    }
    pub fn api(self) -> &'static str {
        match self {
            ListFilter::Open => "open",
            ListFilter::Closed => "closed",
            ListFilter::All => "all",
        }
    }
}

#[derive(Default)]
pub struct IssuesState {
    pub items: Load<Vec<Issue>>,
    pub filter: ListFilter,
    pub query: String,
    pub page: u32,
    pub total: u64,
    pub loaded_account: Option<String>,
}

impl Default for ListFilter {
    fn default() -> Self {
        ListFilter::Open
    }
}

#[derive(Clone, Debug)]
pub enum IssuesMsg {
    Refresh,
    SetFilter(ListFilter),
    Query(String),
    Search,
    Loaded { page: u32, append: bool, result: Result<(u64, Vec<Issue>), String> },
    LoadMore,
    NewIssue { owner: String, repo: String },
    OpenIssue { owner: String, repo: String, number: u64 },
    OpenRepo(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PullListFilter {
    Created,
    Assigned,
    ReviewRequested,
    AllOpen,
    Closed,
    Merged,
    Drafts,
}

impl PullListFilter {
    pub const ALL: [PullListFilter; 7] = [
        PullListFilter::ReviewRequested,
        PullListFilter::Created,
        PullListFilter::Assigned,
        PullListFilter::AllOpen,
        PullListFilter::Closed,
        PullListFilter::Merged,
        PullListFilter::Drafts,
    ];
    pub fn label(self) -> &'static str {
        match self {
            PullListFilter::Created => "Created by me",
            PullListFilter::Assigned => "Assigned to me",
            PullListFilter::ReviewRequested => "Review requested",
            PullListFilter::AllOpen => "All open",
            PullListFilter::Closed => "Closed",
            PullListFilter::Merged => "Merged",
            PullListFilter::Drafts => "Drafts",
        }
    }
    pub fn qualifier(self, login: &str) -> String {
        match self {
            PullListFilter::Created => format!("is:pr is:open author:{login}"),
            PullListFilter::Assigned => format!("is:pr is:open assignee:{login}"),
            PullListFilter::ReviewRequested => format!("is:pr is:open review-requested:{login}"),
            PullListFilter::AllOpen => "is:pr is:open".into(),
            PullListFilter::Closed => "is:pr is:closed".into(),
            PullListFilter::Merged => "is:pr is:merged".into(),
            PullListFilter::Drafts => "is:pr is:open draft:true".into(),
        }
    }
}

#[derive(Default)]
pub struct PullsState {
    pub items: Load<Vec<Issue>>,
    pub filter: PullListFilter,
    pub page: u32,
    pub total: u64,
    pub loaded_account: Option<String>,
}

impl Default for PullListFilter {
    fn default() -> Self {
        PullListFilter::ReviewRequested
    }
}

#[derive(Clone, Debug)]
pub enum PullsMsg {
    Refresh,
    SetFilter(PullListFilter),
    Loaded { page: u32, append: bool, result: Result<(u64, Vec<Issue>), String> },
    LoadMore,
    NewPull { owner: String, repo: String },
    OpenPull { owner: String, repo: String, number: u64 },
    OpenRepo(String),
}

// ---------- Actions ----------

#[derive(Clone, Debug, Default)]
pub struct WorkflowInputValue {
    pub def: WorkflowInputDef,
    pub value: String,
}

#[derive(Clone, Debug, Default)]
pub struct DispatchForm {
    pub workflow_id: i64,
    pub workflow_name: String,
    pub ref_name: String,
    pub inputs: Vec<WorkflowInputValue>,
    pub loading: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct RunDetailState {
    pub owner: String,
    pub repo: String,
    pub run_id: i64,
    pub run: Load<WorkflowRun>,
    pub jobs: Load<Vec<WorkflowJob>>,
    pub selected_job: Option<i64>,
    pub logs: Load<String>,
    pub logs_updated: Option<Instant>,
    pub artifacts: Load<Vec<WorkflowArtifact>>,
    pub artifact_busy: Option<i64>,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct ActionsState {
    pub repo_input: String,
    pub repo: Option<(String, String)>,
    pub workflows: Load<Vec<Workflow>>,
    pub runs: Load<(u64, Vec<WorkflowRun>)>,
    pub selected_workflow: Option<i64>,
    pub status_filter: String,
    pub branch_filter: String,
    pub page: u32,
    pub run_detail: Option<RunDetailState>,
    pub dispatch: Option<DispatchForm>,
    pub recent_repos: Vec<RecentRepo>,
}

impl Default for ActionsState {
    fn default() -> Self {
        ActionsState {
            repo_input: String::new(),
            repo: None,
            workflows: Load::Idle,
            runs: Load::Idle,
            selected_workflow: None,
            status_filter: "all".into(),
            branch_filter: String::new(),
            page: 1,
            run_detail: None,
            dispatch: None,
            recent_repos: Vec::new(),
        }
    }
}

impl ActionsState {
    pub fn for_repo(owner: &str, repo: &str) -> Self {
        ActionsState { repo_input: format!("{owner}/{repo}"), repo: Some((owner.to_string(), repo.to_string())), ..Default::default() }
    }
}

#[derive(Clone, Debug)]
pub enum ActionsMsg {
    RepoInput(String),
    LoadRepo,
    SelectRecent(String),
    SelectWorkflow(Option<i64>),
    SetStatusFilter(String),
    BranchFilter(String),
    Refresh,
    WorkflowsLoaded(Result<Vec<Workflow>, String>),
    RunsLoaded { page: u32, result: Result<(u64, Vec<WorkflowRun>), String> },
    LoadMoreRuns,
    OpenRun(i64),
    CloseRun,
    RunLoaded(Result<WorkflowRun, String>),
    JobsLoaded(Result<Vec<WorkflowJob>, String>),
    SelectJob(i64),
    LogsLoaded(Result<String, String>),
    ArtifactsLoaded(Result<Vec<WorkflowArtifact>, String>),
    DownloadArtifact { id: i64, name: String },
    ArtifactDownloadDone(Result<String, String>),
    StartDispatch(i64),
    CloseDispatch,
    DispatchInputsLoaded { workflow_id: i64, result: Result<(Vec<WorkflowInputDef>, String), String> },
    DispatchRef(String),
    DispatchInputValue { index: usize, value: String },
    DispatchInputBool { index: usize, value: bool },
    SubmitDispatch,
    DispatchDone(Result<String, String>),
    CancelRun,
    RerunRun,
    RerunFailed,
    ToggleWorkflowEnabled { id: i64, enable: bool },
    RefreshRun,
    ActionDone(Result<String, String>),
    OpenInBrowser(String),
}

// ---------- Notifications ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotifFilter {
    Inbox,
    All,
    Participating,
}

impl NotifFilter {
    pub const ALL: [NotifFilter; 3] = [NotifFilter::Inbox, NotifFilter::All, NotifFilter::Participating];
    pub fn label(self) -> &'static str {
        match self {
            NotifFilter::Inbox => "Unread",
            NotifFilter::All => "All",
            NotifFilter::Participating => "Participating",
        }
    }
}

impl Default for NotifFilter {
    fn default() -> Self {
        NotifFilter::Inbox
    }
}

#[derive(Default)]
pub struct NotificationsState {
    pub list: Load<Vec<NotificationThread>>,
    pub filter: NotifFilter,
    pub repo_filter: Option<String>,
    pub busy_thread: Option<String>,
    pub loaded_account: Option<String>,
    /// Thread ids that were already unread when Patchwork last saw them (baseline for toast alerts).
    pub known_unread: std::collections::HashSet<String>,
    pub baseline_done: bool,
    pub last_poll: Option<Instant>,
}

#[derive(Clone, Debug)]
pub enum NotificationsMsg {
    Refresh,
    Polled(Result<Vec<NotificationThread>, String>),
    SetFilter(NotifFilter),
    FilterRepo(Option<String>),
    Loaded(Result<Vec<NotificationThread>, String>),
    Open(String),
    ToggleRead(String, bool),
    MarkAllRead,
    Unsubscribe(String),
    ActionDone { thread_id: String, message: Result<String, String>, reload: bool },
}

// ---------- Search ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    Repositories,
    Code,
    Issues,
    Users,
    Commits,
}

impl SearchKind {
    pub const ALL: [SearchKind; 5] = [SearchKind::Repositories, SearchKind::Code, SearchKind::Issues, SearchKind::Users, SearchKind::Commits];
    pub fn label(self) -> &'static str {
        match self {
            SearchKind::Repositories => "Repositories",
            SearchKind::Code => "Code",
            SearchKind::Issues => "Issues & PRs",
            SearchKind::Users => "Users",
            SearchKind::Commits => "Commits",
        }
    }
}

impl Default for SearchKind {
    fn default() -> Self {
        SearchKind::Repositories
    }
}

#[derive(Clone, Debug)]
pub enum SearchResults {
    Repos(Vec<Repo>),
    Code(Vec<CodeSearchItem>),
    Issues(Vec<Issue>),
    Users(Vec<User>),
    Commits(Vec<Commit>),
}

#[derive(Default)]
pub struct SearchState {
    pub query: String,
    pub kind: SearchKind,
    pub results: Load<SearchResults>,
    pub page: u32,
    pub total: u64,
    pub loaded_query: String,
    pub code_needs_auth: bool,
}

impl SearchState {
    pub fn search(&mut self) {
        self.page = 1;
        self.results = Load::Loading;
        self.total = 0;
        self.loaded_query = self.query.trim().to_string();
    }
}

#[derive(Clone, Debug)]
pub enum SearchMsg {
    Query(String),
    SetKind(SearchKind),
    Submit,
    Loaded { page: u32, append: bool, result: Result<(u64, SearchResults), String> },
    LoadMore,
    OpenRepo(String, String),
    OpenUser(String),
    OpenIssue { owner: String, repo: String, number: u64 },
    OpenCommit { owner: String, repo: String, sha: String },
    OpenInBrowser(String),
}

// ---------- Social: profile, orgs, gists ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileTab {
    Overview,
    Repositories,
    Followers,
    Following,
}

impl ProfileTab {
    pub const ALL: [ProfileTab; 4] = [ProfileTab::Overview, ProfileTab::Repositories, ProfileTab::Followers, ProfileTab::Following];
    pub fn label(self) -> &'static str {
        match self {
            ProfileTab::Overview => "Overview",
            ProfileTab::Repositories => "Repositories",
            ProfileTab::Followers => "Followers",
            ProfileTab::Following => "Following",
        }
    }
}

impl Default for ProfileTab {
    fn default() -> Self {
        ProfileTab::Overview
    }
}

#[derive(Clone, Debug)]
pub struct ProfileData {
    pub user: User,
    pub repos: Vec<Repo>,
    pub followers: Vec<User>,
    pub following: Vec<User>,
    pub is_following: bool,
    pub is_self: bool,
    /// Contribution calendar: `None` when no token is available, `Some(Err)` when the request failed.
    pub contributions: Option<Result<ContributionCalendar, String>>,
    /// Pinned repositories; an error is kept so the profile can show it instead of an empty list.
    pub pinned: Result<Vec<PinnedRepo>, String>,
    /// Contents of the profile repo README (`{login}/{login}`), when the user has one.
    pub readme: Option<(String, String)>,
}

#[derive(Default)]
pub struct ProfileState {
    pub login: String,
    pub data: Load<ProfileData>,
    pub tab: ProfileTab,
    pub follow_busy: bool,
}

#[derive(Clone, Debug)]
pub struct OrgDetail {
    pub org: OrgSimple,
    pub members: Vec<User>,
    pub teams: Vec<Team>,
    pub repos: Vec<Repo>,
}

#[derive(Default)]
pub struct OrgsState {
    pub list: Load<Vec<OrgSimple>>,
    pub selected: Option<String>,
    pub detail: Load<OrgDetail>,
}

#[derive(Default)]
pub struct GistsState {
    pub list: Load<Vec<Gist>>,
    pub selected: Option<String>,
    pub detail: Load<Gist>,
    pub comments: Load<Vec<GistComment>>,
    pub starred: Option<bool>,
    pub new_comment: String,
}

#[derive(Default)]
pub struct SocialState {
    pub profile: ProfileState,
    pub orgs: OrgsState,
    pub gists: GistsState,
}

#[derive(Clone, Debug)]
pub enum SocialMsg {
    LoadProfile(String),
    ProfileLoaded { login: String, result: Result<ProfileData, String> },
    SetProfileTab(ProfileTab),
    ToggleFollow,
    FollowDone(Result<bool, String>),
    LoadOrgs,
    OrgsLoaded(Result<Vec<OrgSimple>, String>),
    SelectOrg(String),
    OrgLoaded { org: String, result: Result<OrgDetail, String> },
    LoadGists,
    GistsLoaded(Result<Vec<Gist>, String>),
    OpenGist(String),
    GistLoaded { id: String, result: Result<(Gist, Vec<GistComment>, bool), String> },
    CloseGist,
    ToggleGistStar,
    GistStarDone(Result<bool, String>),
    NewGist,
    EditGist,
    DeleteGist,
    GistComment(String),
    SubmitGistComment,
    GistCommentDone(Result<Vec<GistComment>, String>),
    GistDeleted(Result<String, String>),
    OpenInBrowser(String),
    OpenOrgRepo { owner: String, repo: String },
}

// ---------- Activity ----------

#[derive(Default)]
pub struct ActivityState {
    pub loaded: bool,
    pub local_commits: Load<Vec<(String, CommitNode)>>,
    pub events: Load<Vec<Event>>,
    pub assigned: Load<Vec<Issue>>,
    pub review_requested: Load<Vec<Issue>>,
    pub workspace_paths: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum ActivityMsg {
    Refresh,
    LocalLoaded(Result<Vec<(String, CommitNode)>, String>),
    EventsLoaded(Result<Vec<Event>, String>),
    AssignedLoaded(Result<Vec<Issue>, String>),
    ReviewLoaded(Result<Vec<Issue>, String>),
    OpenLocalCommit { repo: String, sha: String },
    OpenRepo(String),
    OpenIssue { owner: String, repo: String, number: u64 },
}

// ---------- Local Git ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalRepo {
    pub path: PathBuf,
    pub name: String,
}

/// Number of changed files a Local changes list shows before **Load more**.
pub const CHANGES_PAGE_SIZE: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalTab {
    Changes,
    Branches,
    Stashes,
    Remotes,
    Identity,
}

impl LocalTab {
    pub const ALL: [LocalTab; 5] = [LocalTab::Changes, LocalTab::Branches, LocalTab::Stashes, LocalTab::Remotes, LocalTab::Identity];
    pub fn label(self) -> &'static str {
        match self {
            LocalTab::Changes => "Changes",
            LocalTab::Branches => "Branches",
            LocalTab::Stashes => "Stashes",
            LocalTab::Remotes => "Remotes",
            LocalTab::Identity => "Identity",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalDiffSource {
    Unstaged,
    Staged,
    Commit,
    Stash(usize),
}

#[derive(Clone, Debug)]
pub struct LocalDiffView {
    pub source: LocalDiffSource,
    pub path: Option<String>,
    pub files: Load<Vec<FileDiff>>,
    pub selected: usize,
}

pub struct LocalState {
    pub current: Option<LocalRepo>,
    pub repo_list: Vec<LocalRepoRow>,
    pub status: Load<RepoStatus>,
    pub diff: Option<LocalDiffView>,
    pub branches: Load<Vec<BranchInfo>>,
    pub commit_summary: String,
    pub commit_description: String,
    pub amend: bool,
    pub committing: bool,
    pub busy: bool,
    pub op_result: Option<Result<String, String>>,
    pub stashes: Load<Vec<StashEntry>>,
    pub remotes: Load<Vec<RemoteInfo>>,
    pub tags: Load<Vec<TagInfo>>,
    pub tab: LocalTab,
    pub merge_source: String,
    pub fetch_summary: Option<String>,
    pub identity_local_name: String,
    pub identity_local_email: String,
    pub identity_global_name: String,
    pub identity_global_email: String,
    pub last_loaded: Option<PathBuf>,
    pub publish_busy: bool,
    pub conflict_continue_msg: String,
    pub branch_filter: String,
    pub branch_track_for: Option<String>,
    pub branch_track_value: String,
    pub stash_message: String,
    pub stash_include_untracked: bool,
    /// How many files each Local changes list shows before **Load more** is pressed.
    pub staged_limit: usize,
    pub unstaged_limit: usize,
    pub conflict_limit: usize,
}

impl Default for LocalState {
    fn default() -> Self {
        LocalState {
            current: None,
            repo_list: Vec::new(),
            status: Load::Idle,
            diff: None,
            branches: Load::Idle,
            commit_summary: String::new(),
            commit_description: String::new(),
            amend: false,
            committing: false,
            busy: false,
            op_result: None,
            stashes: Load::Idle,
            remotes: Load::Idle,
            tags: Load::Idle,
            tab: LocalTab::Changes,
            merge_source: String::new(),
            fetch_summary: None,
            identity_local_name: String::new(),
            identity_local_email: String::new(),
            identity_global_name: String::new(),
            identity_global_email: String::new(),
            last_loaded: None,
            publish_busy: false,
            conflict_continue_msg: String::new(),
            branch_filter: String::new(),
            branch_track_for: None,
            branch_track_value: String::new(),
            stash_message: String::new(),
            stash_include_untracked: true,
            staged_limit: CHANGES_PAGE_SIZE,
            unstaged_limit: CHANGES_PAGE_SIZE,
            conflict_limit: CHANGES_PAGE_SIZE,
        }
    }
}

#[derive(Clone, Debug)]
pub enum LocalMsg {
    RefreshList,
    RepoListLoaded(Vec<LocalRepoRow>),
    OpenRepo(String),
    OpenRepoPath(PathBuf),
    /// Returns to the first Local page (the list of repositories).
    ShowHome,
    AddExisting,
    AddExistingPicked(Result<String, String>),
    InitRepo { path: String, name: String, branch: String },
    InitDialog,
    InitDone { path: PathBuf, result: Result<String, String> },
    CloneDialog { url: String, name: String },
    ShowCloneDialog,
    RemoveRepo(String),
    TogglePin(String),
    SetTab(LocalTab),
    LoadMoreStaged,
    LoadMoreUnstaged,
    LoadMoreConflicts,
    Refresh,
    StatusLoaded(Result<RepoStatus, String>),
    BranchesLoaded(Result<Vec<BranchInfo>, String>),
    StashesLoaded(Result<Vec<StashEntry>, String>),
    RemotesLoaded(Result<Vec<RemoteInfo>, String>),
    TagsLoaded(Result<Vec<TagInfo>, String>),
    IdentityLoaded { local_name: Option<String>, local_email: Option<String>, global_name: Option<String>, global_email: Option<String> },
    SelectFile { path: String, staged: bool },
    SelectAllDiff { staged: bool },
    DiffLoaded { source: LocalDiffSource, path: Option<String>, result: Result<Vec<FileDiff>, String> },
    SelectDiffFile(usize),
    CloseDiff,
    StageFile(String),
    UnstageFile(String),
    StageAll,
    UnstageAll,
    DiscardFile(String),
    DiscardAll,
    CommitSummary(String),
    CommitDescription(String),
    AmendToggle(bool),
    Commit,
    CommitDone(Result<String, String>),
    CreateBranch { name: String, checkout: bool, start_point: Option<String> },
    SwitchBranch(String),
    SwitchRemoteBranch(String),
    NewBranchDialog,
    RenameBranchDialog(String),
    DeleteBranch { name: String, force: bool },
    BranchFilter(String),
    TrackDialog(String),
    TrackValue(String),
    SaveUpstream,
    CancelTrack,
    DeleteRemoteTracking(String),
    PushBranch(String),
    CompareBranch { base: String, head: String },
    MergeBranch(String),
    RebaseBranch(String),
    CherryPickCommit { path: String, sha: String },
    RevertCommit { path: String, sha: String },
    MergeSource(String),
    PublishBranch,
    AbortOperation,
    ContinueRebase,
    ContinueCherryPick,
    ContinueRevert,
    UndoLastCommit,
    ResolveConflict { path: String, use_theirs: bool },
    MarkResolved(String),
    ContinueMerge,
    Fetch,
    Pull,
    Push,
    PushForce,
    PushTags,
    StashPush,
    StashPop(usize),
    StashApply(usize),
    StashDrop(usize),
    StashShow(usize),
    StashMessage(String),
    StashIncludeUntracked(bool),
    RelocateRepo(String),
    RelocatePicked { old_path: String, result: Result<String, String> },
    NewRemote { name: String, url: String },
    NewRemoteDialog,
    EditRemoteDialog { name: String, url: String },
    RemoveRemote(String),
    SetRemoteUrl { name: String, url: String },
    NewTag { name: String, message: String },
    NewTagDialog,
    DeleteTag(String),
    IdentityName(String),
    IdentityEmail(String),
    SaveIdentity { global: bool, name: String, email: String },
    OpDone { label: String, result: Result<String, String>, reload: bool },
    SyncDone { label: String, result: Result<crate::git::SyncOutcome, String> },
    OpenInExplorer,
    OpenInEditor,
    OpenInVscode(String),
    OpenInTerminal,
    OpenHistory,
    OpenCompare,
    OpenInBrowser,
    OpenGitHubRepo,
}

// ---------- History (commit graph) ----------

#[derive(Clone, Debug, Default)]
pub struct GraphRow {
    pub lane: usize,
    pub edges: Vec<GraphEdge>, // edges to parents
}

#[derive(Clone, Debug)]
pub struct GraphEdge {
    pub to_row: usize,
    pub to_lane: usize,
    pub color_lane: usize,
}

#[derive(Clone, Debug, Default)]
pub struct CommitDetailData {
    pub meta: crate::git::CommitMeta,
    pub diffs: Vec<FileDiff>,
    pub selected_file: usize,
    pub history_of_file: Option<(String, Vec<CommitNode>)>,
    pub blame_lines: Option<Load<(String, Vec<crate::git::BlameLine>)>>,
}

pub struct HistoryState {
    pub repo_path: Option<PathBuf>,
    pub commits: Load<Vec<CommitNode>>,
    pub graph: Vec<GraphRow>,
    pub selected: Option<String>,
    pub detail: Option<Load<CommitDetailData>>,
    pub filter: String,
    pub author_filter: String,
    pub date_from: String,
    pub date_to: String,
    pub all_refs: bool,
    pub search_active: bool,
    pub limit: usize,
    pub loaded_for: Option<PathBuf>,
}

impl Default for HistoryState {
    fn default() -> Self {
        HistoryState {
            repo_path: None,
            commits: Load::Idle,
            graph: Vec::new(),
            selected: None,
            detail: None,
            filter: String::new(),
            author_filter: String::new(),
            date_from: String::new(),
            date_to: String::new(),
            all_refs: true,
            search_active: false,
            limit: 200,
            loaded_for: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum HistoryMsg {
    Load,
    Loaded { path: PathBuf, result: Result<Vec<CommitNode>, String> },
    Select(usize),
    LoadDetail(String),
    DetailLoaded { sha: String, result: Result<CommitDetailData, String> },
    CloseDetail,
    Filter(String),
    AuthorFilter(String),
    DateFrom(String),
    DateTo(String),
    AllRefs(bool),
    Search,
    ClearSearch,
    SelectFile(usize),
    LoadMore,
    BlameFile(String),
    BlameLoaded { path: String, result: Result<Vec<crate::git::BlameLine>, String> },
    FileHistory { path: String, commits: Vec<CommitNode> },
    OpenInBrowser,
}

// ---------- Compare ----------

#[derive(Default)]
pub struct CompareState {
    pub repo_path: Option<PathBuf>,
    pub base: String,
    pub head: String,
    pub branches: Load<Vec<BranchInfo>>,
    pub result: Load<CompareData>,
    pub side_by_side: bool,
    pub selected_file: usize,
    pub loading: bool,
}

#[derive(Clone, Debug, Default)]
pub struct CompareData {
    pub commits: Vec<CommitNode>,
    pub diffs: Vec<FileDiff>,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Clone, Debug)]
pub enum CompareMsg {
    Load,
    BranchesLoaded(Result<Vec<BranchInfo>, String>),
    Base(String),
    Head(String),
    Swap,
    Run,
    Loaded(Result<CompareData, String>),
    ToggleMode,
    SelectFile(usize),
    OpenCommit(String),
}

// ---------- Workspace ----------

#[derive(Clone, Debug)]
pub struct WorkspaceBatchResult {
    pub repo: String,
    pub result: Result<String, String>,
}

#[derive(Default)]
pub struct WorkspaceState {
    pub list: Vec<Workspace>,
    pub active: Option<i64>,
    pub repos: Vec<WorkspaceRepo>,
    pub statuses: HashMap<String, Load<RepoStatus>>,
    pub shell_override: String,
    pub editor_override: String,
    /// Saved command run across every repository in the active workspace.
    pub command: String,
    pub batch_busy: bool,
    pub batch_results: Vec<WorkspaceBatchResult>,
    pub settings_loaded_for: Option<i64>,
    pub loaded_once: bool,
}

#[derive(Clone, Debug)]
pub enum WorkspaceMsg {
    Load,
    WorkspacesLoaded { workspaces: Vec<Workspace>, workspaces_repos: Vec<WorkspaceRepo> },
    Select(i64),
    New,
    Rename(i64),
    Delete(i64),
    AddRepo,
    AddRepoPath { workspace_id: i64, path: String },
    RemoveRepo { workspace_id: i64, path: String },
    RepoStatusLoaded { path: String, result: Result<RepoStatus, String> },
    RefreshStatuses,
    OpenRepo(String),
    ShellOverride(String),
    EditorOverride(String),
    CommandChanged(String),
    SaveSettings,
    BatchFetchAll,
    BatchPullAll,
    BatchRunCommand,
    BatchOpenEditor,
    BatchOpenTerminal,
    BatchDone { action: String, results: Vec<WorkspaceBatchResult> },
    NewTerminal(String),
    OpenHistory(String),
    OpenCompare(String),
}

// ---------- Terminal UI ----------

pub struct TerminalUiState {
    pub active: Option<u64>,
    pub focused: bool,
    pub cwd: PathBuf,
    pub show_shells: bool,
    pub last_size: (u16, u16),
    pub search_open: bool,
    pub search_query: String,
    pub search_results: Vec<(usize, String)>,
    pub search_index: usize,
    /// Visible terminal rows selected with two clicks: inclusive `(start, end)`.
    pub selection: Option<(u16, u16)>,
}

impl Default for TerminalUiState {
    fn default() -> Self {
        TerminalUiState {
            active: None,
            focused: false,
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            show_shells: false,
            last_size: (24, 100),
            search_open: false,
            search_query: String::new(),
            search_results: Vec::new(),
            search_index: 0,
            selection: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum TerminalMsg {
    New,
    NewInCwd,
    NewWithShell(String),
    Select(u64),
    Focus(u64),
    Blur,
    Close(u64),
    Exited(u64),
    SetCwd(PathBuf),
    ToggleShellMenu,
    ToggleSearch,
    SearchQuery(String),
    SearchNext,
    SearchPrev,
    CloseSearch,
    SelectRow { session: u64, row: u16 },
    ClearSelection,
    CopySelection,
}

// ---------- Editor ----------

pub struct OpenFile {
    pub id: u64,
    pub title: String,
    pub path: Option<PathBuf>,
    pub remote: Option<RemoteTarget>,
    pub content: text_editor::Content,
    pub saved_text: String,
    pub syntax_hint: String,
    pub loading: bool,
    pub error: Option<String>,
}

impl OpenFile {
    pub fn is_dirty(&self) -> bool {
        !self.loading && self.content.text() != self.saved_text
    }
}

#[derive(Clone, Debug)]
pub struct RemoteTarget {
    pub owner: String,
    pub repo: String,
    pub path: String,
    pub sha: String,
    pub branch: String,
}

pub struct EditorState {
    pub files: Vec<OpenFile>,
    pub active: Option<u64>,
    pub next_id: u64,
    pub find_open: bool,
    pub find_query: String,
    pub replace_query: String,
    pub find_matches: Vec<(usize, String)>,
    pub status: Option<(String, Instant)>,
    pub saving: bool,
    pub pending_saves: usize,
    pub pending_remote: Option<RemoteTarget>,
    pub markdown_preview: bool,
    pub goto_open: bool,
    pub goto_line: String,
    /// Allows one route change or window close while the unsaved-files guard is active.
    pub bypass_leave_guard: bool,
}

impl Default for EditorState {
    fn default() -> Self {
        EditorState {
            files: Vec::new(),
            active: None,
            next_id: 0,
            find_open: false,
            find_query: String::new(),
            replace_query: String::new(),
            find_matches: Vec::new(),
            status: None,
            saving: false,
            pending_saves: 0,
            pending_remote: None,
            markdown_preview: true,
            goto_open: false,
            goto_line: String::new(),
            bypass_leave_guard: false,
        }
    }
}

impl EditorState {
    pub fn active_file(&self) -> Option<&OpenFile> {
        let id = self.active?;
        self.files.iter().find(|f| f.id == id)
    }
    pub fn active_file_mut(&mut self) -> Option<&mut OpenFile> {
        let id = self.active?;
        self.files.iter_mut().find(|f| f.id == id)
    }
    pub fn active_index(&self) -> Option<usize> {
        let id = self.active?;
        self.files.iter().position(|f| f.id == id)
    }
}

#[derive(Clone, Debug)]
pub enum EditorMsg {
    Action(u64, text_editor::Action),
    Select(u64),
    Close(u64),
    OpenDialog,
    OpenLocalPath(PathBuf),
    OpenLocalFileLoaded { path: PathBuf, result: Result<String, String> },
    OpenRemote { owner: String, repo: String, path: String, branch: String },
    RemoteLoaded { path: String, result: Result<(String, String), String> },
    SaveActive,
    SaveAll,
    LocalSaved { id: u64, path: PathBuf, text: String, result: Result<String, String> },
    RemoteSaved { id: u64, path: String, text: String, result: Result<String, String> },
    ToggleFind,
    FindQuery(String),
    ReplaceQuery(String),
    ReplaceAll,
    CloseFind,
    InsertTab,
    ToggleMarkdownPreview,
    ToggleGoto,
    GotoLine(String),
    GotoLineSubmit,
    CloseGoto,
    ReloadActive,
    StatusExpired,
}

// ---------- Settings UI ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSection {
    Appearance,
    Layout,
    Editor,
    Git,
    Terminal,
    Notifications,
    Behaviour,
    Shortcuts,
    Accounts,
    Updates,
    About,
}

impl SettingsSection {
    pub const ALL: [SettingsSection; 11] = [
        SettingsSection::Appearance,
        SettingsSection::Layout,
        SettingsSection::Editor,
        SettingsSection::Git,
        SettingsSection::Terminal,
        SettingsSection::Notifications,
        SettingsSection::Behaviour,
        SettingsSection::Shortcuts,
        SettingsSection::Accounts,
        SettingsSection::Updates,
        SettingsSection::About,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "Appearance",
            SettingsSection::Layout => "Layout",
            SettingsSection::Editor => "Editor",
            SettingsSection::Git => "Git",
            SettingsSection::Terminal => "Terminal",
            SettingsSection::Notifications => "Notifications",
            SettingsSection::Behaviour => "Behaviour",
            SettingsSection::Shortcuts => "Shortcuts",
            SettingsSection::Accounts => "Accounts",
            SettingsSection::Updates => "Updates",
            SettingsSection::About => "About",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            SettingsSection::Appearance => "sun",
            SettingsSection::Layout => "panels",
            SettingsSection::Editor => "edit",
            SettingsSection::Git => "branch",
            SettingsSection::Terminal => "terminal",
            SettingsSection::Notifications => "bell",
            SettingsSection::Behaviour => "settings",
            SettingsSection::Shortcuts => "command",
            SettingsSection::Accounts => "user",
            SettingsSection::Updates => "refresh",
            SettingsSection::About => "info",
        }
    }
}

pub struct SettingsUiState {
    pub section: SettingsSection,
    /// Draft text for the GitHub folder field, so clearing the field never snaps back.
    pub clone_dir_input: String,
    pub cache_size: usize,
    pub capture_action: Option<String>,
    pub capture_error: Option<String>,
    pub account_error: Option<String>,
    pub checking_updates: bool,
}

impl Default for SettingsUiState {
    fn default() -> Self {
        SettingsUiState {
            section: SettingsSection::Appearance,
            clone_dir_input: String::new(),
            cache_size: 0,
            capture_action: None,
            capture_error: None,
            account_error: None,
            checking_updates: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum SettingsMsg {
    SetSection(SettingsSection),
    SetTheme(ThemeChoice),
    SetAccent(AccentChoice),
    SetSidebarVisible(bool),
    SetSidebarWidth(f32),
    SetEditorFontSize(f32),
    SetEditorTabSize(usize),
    SetEditorWordWrap(bool),
    SetEditorLineNumbers(bool),
    SetTerminalFontSize(f32),
    SetTerminalShell(String),
    SetCloneDir(String),
    CloneDirInput(String),
    BrowseCloneDir,
    SetDefaultBranch(String),
    SetPullStrategy(crate::config::PullStrategy),
    SetMergeMethod(MergeMethod),
    SetConfirmDiscard(bool),
    SetExternalEditor(String),
    SetGitIdentityName(String),
    SetGitIdentityEmail(String),
    SetNotificationsEnabled(bool),
    SetNotificationPoll(u64),
    SetAutoFetch(u64),
    SetRestoreWorkspace(bool),
    SetRestoreRoute(bool),
    SetOauthClientId(String),
    SetUpdateRepo(String),
    StartCapture(String),
    CancelCapture,
    ResetShortcut(String),
    ClearHttpCache,
    CacheCleared(Result<usize, String>),
    CheckUpdates,
    InstallUpdate,
    OpenReleasePage,
    Logout(i64),
    SwitchAccount(i64),
    DismissAccountError,
    ScopesRefreshed { id: i64, login: String, name: String, avatar_url: String, scopes: String },
    AccountError(String),
    CopyDiagnostics,
    OpenLicense,
    OpenDocs,
}

// ---------- Global commands ----------

#[derive(Clone, Debug)]
pub enum UpdateMsg {
    Checked(Result<Option<UpdateInfo>, String>),
    BackgroundChecked(Result<Option<UpdateInfo>, String>),
    Downloaded(Result<String, String>),
    InstallStarted(Result<String, String>),
    OpenRelease,
}

// ---------- Port manager ----------

#[derive(Clone, Debug)]
pub enum PortsMsg {
    RefreshListeners,
    ListenersLoaded(Result<Vec<crate::ports::Listener>, String>),
    CommandChanged(String),
    RunCommand,
    RunPreset(String),
    StopJob(u64),
    RemoveJob(u64),
    ToggleJob(u64),
    /// First click on Share: asks for confirmation before exposing a port publicly.
    AskShare(u16),
    CancelShare,
    ClearFinished,
    StartTunnel { port: u16, job_id: Option<u64> },
    StopTunnel(u64),
    RemoveTunnel(u64),
    ToggleTunnel(u64),
    TunnelPortChanged(String),
    TunnelPortStart,
    CloudflaredPathChanged(String),
    SaveCloudflaredPath,
    RefreshCloudflared,
    SetShowAllPorts(bool),
    ChooseDirectory,
    DirectoryPicked(Result<Option<String>, String>),
    ClearDirectory,
}

pub struct PortsUiState {
    pub command_input: String,
    pub tunnel_port: String,
    pub cloudflared_input: String,
    pub last_scan: Option<Instant>,
    pub scanning: bool,
    /// Job whose output panel is expanded.
    pub expanded_job: Option<u64>,
    pub expanded_tunnel: Option<u64>,
    /// When the output panel or tunnel log was expanded (drives the reveal fade).
    pub expanded_at: Instant,
    /// Port waiting for the user to confirm a public cloudflared share.
    pub share_confirm: Option<u16>,
    /// Show app and Windows service ports too (hidden by default).
    pub show_all_ports: bool,
    /// Folder chosen for new commands/presets; `None` uses the open repository or workspace.
    pub cwd_override: Option<PathBuf>,
}

impl Default for PortsUiState {
    fn default() -> Self {
        PortsUiState {
            command_input: String::new(),
            tunnel_port: String::new(),
            cloudflared_input: String::new(),
            last_scan: None,
            scanning: false,
            expanded_job: None,
            expanded_tunnel: None,
            expanded_at: Instant::now(),
            share_confirm: None,
            show_all_ports: false,
            cwd_override: None,
        }
    }
}

// ---------- Git command history ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GitHistoryFilter {
    #[default]
    All,
    Success,
    Failed,
}

impl GitHistoryFilter {
    pub const ALL: [GitHistoryFilter; 3] = [GitHistoryFilter::All, GitHistoryFilter::Success, GitHistoryFilter::Failed];
    pub fn label(self) -> &'static str {
        match self {
            GitHistoryFilter::All => "All",
            GitHistoryFilter::Success => "Succeeded",
            GitHistoryFilter::Failed => "Failed",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            GitHistoryFilter::All => "all",
            GitHistoryFilter::Success => "success",
            GitHistoryFilter::Failed => "failed",
        }
    }
}

#[derive(Default)]
pub struct GitHistoryState {
    pub entries: Load<Vec<GitCommandRow>>,
    pub query: String,
    pub filter: GitHistoryFilter,
    pub selected: Option<i64>,
    pub loaded: bool,
}

#[derive(Clone, Debug)]
pub enum GitHistoryMsg {
    Refresh,
    Query(String),
    Search,
    SetFilter(GitHistoryFilter),
    Select(i64),
    Clear,
    Cleared(Result<(), String>),
}

// ---------- Repository templates ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TemplateTab {
    GitHub,
    #[default]
    Local,
}

impl TemplateTab {
    pub const ALL: [TemplateTab; 2] = [TemplateTab::GitHub, TemplateTab::Local];
    pub fn label(self) -> &'static str {
        match self {
            TemplateTab::GitHub => "GitHub templates",
            TemplateTab::Local => "Local project templates",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TemplateGenerateForm {
    pub template_owner: String,
    pub template_repo: String,
    pub name: String,
    pub owner: String,
    pub description: String,
    pub private: bool,
    pub include_all_branches: bool,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct CustomTemplateForm {
    pub open: bool,
    pub id: Option<i64>,
    pub name: String,
    pub description: String,
    pub language: String,
    pub readme: String,
    pub gitignore: String,
    pub license: String,
    pub file_path: String,
    pub file_content: String,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct TemplatesState {
    pub tab: TemplateTab,
    pub github_query: String,
    pub github_results: Load<Vec<Repo>>,
    pub github_total: u64,
    pub github_page: u32,
    pub generate_open: bool,
    pub generate: TemplateGenerateForm,
    pub custom_templates: Vec<LocalTemplateRow>,
    pub selected_key: String,
    pub local_name: String,
    pub local_dest: String,
    pub include_readme: bool,
    pub include_gitignore: bool,
    pub license: String,
    pub license_author: String,
    pub creating: bool,
    pub error: Option<String>,
    pub custom: CustomTemplateForm,
    pub loaded: bool,
}

impl Default for TemplatesState {
    fn default() -> Self {
        TemplatesState {
            tab: TemplateTab::Local,
            github_query: "template:true stars:>50".into(),
            github_results: Load::Idle,
            github_total: 0,
            github_page: 1,
            generate_open: false,
            generate: TemplateGenerateForm::default(),
            custom_templates: Vec::new(),
            selected_key: "minimal".into(),
            local_name: String::new(),
            local_dest: String::new(),
            include_readme: true,
            include_gitignore: true,
            license: "MIT".into(),
            license_author: String::new(),
            creating: false,
            error: None,
            custom: CustomTemplateForm { license: "MIT".into(), ..CustomTemplateForm::default() },
            loaded: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum TemplatesMsg {
    SetTab(TemplateTab),
    Refresh,
    GithubQuery(String),
    GithubSearch,
    GithubLoadMore,
    GithubLoaded { append: bool, result: Result<(u64, Vec<Repo>), String> },
    UseGithubTemplate { owner: String, repo: String },
    GenerateName(String),
    GenerateOwner(String),
    GenerateDescription(String),
    GeneratePrivate(bool),
    GenerateIncludeAllBranches(bool),
    GenerateSubmit,
    Generated(Result<Repo, String>),
    CancelGenerate,
    SelectTemplate(String),
    LocalName(String),
    LocalDest(String),
    ChooseLocalDest,
    LocalDestPicked(Result<Option<String>, String>),
    IncludeReadme(bool),
    IncludeGitignore(bool),
    LicenseChoice(String),
    LicenseAuthor(String),
    CreateLocal,
    LocalCreated(Result<crate::templates::ProjectResult, String>),
    CustomNew,
    CustomEdit(i64),
    CustomCancel,
    CustomName(String),
    CustomDescription(String),
    CustomLanguage(String),
    CustomReadme(String),
    CustomGitignore(String),
    CustomLicense(String),
    CustomFilePath(String),
    CustomFileContent(String),
    CustomSave,
    CustomSaved(Result<i64, String>),
    CustomDelete(i64),
    CustomDeleted(Result<String, String>),
}

// ---------- Cloudflare manager ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CloudflareTab {
    #[default]
    Overview,
    Dns,
    Workers,
    Pages,
    Tunnels,
    Analytics,
    Accounts,
}

impl CloudflareTab {
    pub const ALL: [CloudflareTab; 7] = [
        CloudflareTab::Overview,
        CloudflareTab::Dns,
        CloudflareTab::Workers,
        CloudflareTab::Pages,
        CloudflareTab::Tunnels,
        CloudflareTab::Analytics,
        CloudflareTab::Accounts,
    ];
    pub fn label(self) -> &'static str {
        match self {
            CloudflareTab::Overview => "Overview",
            CloudflareTab::Dns => "Domains & DNS",
            CloudflareTab::Workers => "Workers",
            CloudflareTab::Pages => "Pages",
            CloudflareTab::Tunnels => "Tunnels",
            CloudflareTab::Analytics => "Analytics",
            CloudflareTab::Accounts => "Accounts & tokens",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            CloudflareTab::Overview => "cloud",
            CloudflareTab::Dns => "globe",
            CloudflareTab::Workers => "zap",
            CloudflareTab::Pages => "file",
            CloudflareTab::Tunnels => "link",
            CloudflareTab::Analytics => "chart",
            CloudflareTab::Accounts => "key",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DnsForm {
    pub open: bool,
    pub editing_id: Option<String>,
    pub zone_id: String,
    pub zone_name: String,
    pub name: String,
    pub rtype: String,
    pub content: String,
    pub ttl: String,
    pub proxied: bool,
    pub priority: String,
    pub comment: String,
    pub busy: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DnsExportForm {
    pub open: bool,
    pub text: String,
    pub file_name: String,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct DnsImportForm {
    pub open: bool,
    pub source_name: String,
    pub text: String,
    pub editor: text_editor::Content,
    pub preview: Vec<DnsRecordInput>,
    pub warnings: Vec<String>,
    pub busy: bool,
    pub error: Option<String>,
}

impl Default for DnsImportForm {
    fn default() -> Self {
        DnsImportForm {
            open: false,
            source_name: String::new(),
            text: String::new(),
            editor: text_editor::Content::new(),
            preview: Vec::new(),
            warnings: Vec::new(),
            busy: false,
            error: None,
        }
    }
}

impl DnsImportForm {
    pub fn set_text(&mut self, source_name: String, text: String) {
        self.source_name = source_name;
        self.text = text.clone();
        self.editor = text_editor::Content::with_text(&text);
        self.preview.clear();
        self.warnings.clear();
        self.error = None;
    }
}

#[derive(Clone, Debug, Default)]
pub struct CloudflareConnectForm {
    pub label: String,
    pub token: String,
    pub busy: bool,
    pub error: Option<String>,
}

pub struct CloudflareState {
    pub credentials: Load<Vec<CloudflareCredentialRow>>,
    pub active_id: Option<i64>,
    pub client: Option<CloudflareClient>,
    pub accounts: Load<Vec<CloudflareAccount>>,
    pub active_account: Option<String>,
    pub tab: CloudflareTab,
    pub zones: Load<Vec<CloudflareZone>>,
    pub zone_query: String,
    pub selected_zone: Option<String>,
    pub dns_records: Load<Vec<DnsRecord>>,
    pub dns_query: String,
    pub dns_type: String,
    pub dns_form: DnsForm,
    pub dns_selected: Vec<String>,
    pub dns_import: DnsImportForm,
    pub dns_export: DnsExportForm,
    pub workers: Load<Vec<WorkerScript>>,
    pub worker_query: String,
    pub selected_worker: Option<String>,
    pub worker_deployments: Load<Vec<WorkerDeployment>>,
    pub pages_projects: Load<Vec<PagesProject>>,
    pub pages_query: String,
    pub selected_pages: Option<String>,
    pub pages_deployments: Load<Vec<PagesDeployment>>,
    pub tunnels: Load<Vec<CloudflareTunnel>>,
    pub tunnel_query: String,
    pub selected_tunnel: Option<String>,
    pub tunnel_config: Load<serde_json::Value>,
    pub tunnel_routes: Load<Vec<TunnelRouteGroup>>,
    pub analytics: Load<AnalyticsRange>,
    pub analytics_days: u32,
    pub analytics_zone: Option<String>,
    pub connect: CloudflareConnectForm,
    pub busy: bool,
    pub action_error: Option<String>,
    pub loading_connection: bool,
    pub loaded_resources: bool,
    pub last_refreshed: Option<i64>,
}

impl Default for CloudflareState {
    fn default() -> Self {
        CloudflareState {
            credentials: Load::Idle,
            active_id: None,
            client: None,
            accounts: Load::Idle,
            active_account: None,
            tab: CloudflareTab::Overview,
            zones: Load::Idle,
            zone_query: String::new(),
            selected_zone: None,
            dns_records: Load::Idle,
            dns_query: String::new(),
            dns_type: "All".into(),
            dns_form: DnsForm { rtype: "A".into(), ttl: "1".into(), ..DnsForm::default() },
            dns_selected: Vec::new(),
            dns_import: DnsImportForm::default(),
            dns_export: DnsExportForm::default(),
            workers: Load::Idle,
            worker_query: String::new(),
            selected_worker: None,
            worker_deployments: Load::Idle,
            pages_projects: Load::Idle,
            pages_query: String::new(),
            selected_pages: None,
            pages_deployments: Load::Idle,
            tunnels: Load::Idle,
            tunnel_query: String::new(),
            selected_tunnel: None,
            tunnel_config: Load::Idle,
            tunnel_routes: Load::Idle,
            analytics: Load::Idle,
            analytics_days: 7,
            analytics_zone: None,
            connect: CloudflareConnectForm::default(),
            busy: false,
            action_error: None,
            loading_connection: false,
            loaded_resources: false,
            last_refreshed: None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum CloudflareMsg {
    Refresh,
    SetTab(CloudflareTab),
    CredentialsLoaded(Result<Vec<CloudflareCredentialRow>, String>),
    TokenLoaded { connection_id: i64, result: Result<Option<String>, String> },
    ConnectLabel(String),
    ConnectToken(String),
    ConnectSubmit,
    Connected(Result<i64, String>),
    SelectConnection(i64),
    Disconnect(i64),
    Disconnected(Result<(i64, String), String>),
    SelectAccount(String),
    AccountsLoaded(Result<Vec<CloudflareAccount>, String>),
    ZonesLoaded(Result<Vec<CloudflareZone>, String>),
    ZoneQuery(String),
    SelectZone(String),
    DnsLoaded(Result<Vec<DnsRecord>, String>),
    DnsQuery(String),
    DnsTypeFilter(String),
    DnsNew,
    DnsEdit(String),
    DnsCancel,
    DnsName(String),
    DnsRtype(String),
    DnsContent(String),
    DnsTtl(String),
    DnsProxied(bool),
    DnsPriority(String),
    DnsComment(String),
    DnsSubmit,
    DnsSaved(Result<String, String>),
    DeleteDnsRecord(String),
    ToggleDnsProxy { record: DnsRecord },
    DnsToggleSelect(String),
    DnsSelectAll(bool),
    DnsBulkProxy(bool),
    DnsBulkDelete,
    DnsExportOpen,
    DnsExportClose,
    DnsExportSave,
    DnsExportSaved(Result<String, String>),
    DnsImportOpen,
    DnsImportClose,
    DnsImportAction(text_editor::Action),
    DnsImportPickFile,
    DnsImportFilePicked(Result<Option<(String, String)>, String>),
    DnsImportSubmit,
    DnsImportDone(Result<String, String>),
    WorkersLoaded(Result<Vec<WorkerScript>, String>),
    WorkersQuery(String),
    SelectWorker(String),
    WorkerDeploymentsLoaded { worker: String, result: Result<Vec<WorkerDeployment>, String> },
    DeleteWorker(String),
    PagesLoaded(Result<Vec<PagesProject>, String>),
    PagesQuery(String),
    SelectPages(String),
    PagesDeploymentsLoaded { project: String, result: Result<Vec<PagesDeployment>, String> },
    RetryPagesDeployment { project: String, deployment_id: String },
    RollbackPagesDeployment { project: String, deployment_id: String },
    DeletePagesProject(String),
    TunnelsLoaded(Result<Vec<CloudflareTunnel>, String>),
    TunnelsQuery(String),
    SelectTunnel(String),
    TunnelConfigLoaded { tunnel_id: String, result: Result<serde_json::Value, String> },
    TunnelRoutesRefresh,
    TunnelRoutesLoaded(Result<Vec<TunnelRouteGroup>, String>),
    DeleteTunnel { id: String, name: String },
    AnalyticsLoaded { zone_id: String, result: Result<AnalyticsRange, String> },
    AnalyticsDays(u32),
    AnalyticsZone(String),
    ActionDone(Result<String, String>),
}

pub use crate::ui::style::BadgeKind;

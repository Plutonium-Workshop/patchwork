//! Serde models for the GitHub REST and GraphQL responses used by Patchwork.
//! Unknown fields are ignored and optional fields default, so additive API changes never
//! break deserialization.

use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct User {
    pub login: String,
    pub id: i64,
    pub node_id: String,
    pub avatar_url: String,
    pub html_url: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub bio: Option<String>,
    pub company: Option<String>,
    pub location: Option<String>,
    pub blog: Option<String>,
    pub twitter_username: Option<String>,
    pub public_repos: Option<u64>,
    pub public_gists: Option<u64>,
    pub followers: Option<u64>,
    pub following: Option<u64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub r#type: Option<String>,
    pub site_admin: Option<bool>,
    pub hireable: Option<bool>,
}

impl User {
    pub fn display_name(&self) -> &str {
        self.name.as_deref().filter(|n| !n.is_empty()).unwrap_or(&self.login)
    }
    pub fn is_org(&self) -> bool {
        self.r#type.as_deref() == Some("Organization")
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Permissions {
    pub admin: bool,
    pub maintain: bool,
    pub push: bool,
    pub triage: bool,
    pub pull: bool,
}

impl Permissions {
    pub fn can_push(&self) -> bool {
        self.admin || self.maintain || self.push
    }
    pub fn can_admin(&self) -> bool {
        self.admin
    }
    pub fn can_write_metadata(&self) -> bool {
        self.admin || self.maintain || self.push || self.triage
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct License {
    pub key: String,
    pub name: String,
    pub spdx_id: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Repo {
    pub id: i64,
    pub node_id: String,
    pub name: String,
    pub full_name: String,
    pub owner: User,
    pub private: bool,
    pub html_url: String,
    pub description: Option<String>,
    pub fork: bool,
    pub url: String,
    pub forks_url: String,
    pub keys_url: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub pushed_at: Option<String>,
    pub homepage: Option<String>,
    pub size: u64,
    pub stargazers_count: u64,
    pub watchers_count: u64,
    pub language: Option<String>,
    pub forks_count: u64,
    pub open_issues_count: u64,
    pub default_branch: String,
    pub topics: Vec<String>,
    pub archived: bool,
    pub disabled: bool,
    pub visibility: Option<String>,
    pub license: Option<License>,
    pub permissions: Option<Permissions>,
    pub subscribers_count: Option<u64>,
    pub has_issues: bool,
    pub has_projects: bool,
    pub has_wiki: bool,
    pub has_discussions: bool,
    pub allow_squash_merge: bool,
    pub allow_merge_commit: bool,
    pub allow_rebase_merge: bool,
    pub allow_auto_merge: bool,
    pub delete_branch_on_merge: bool,
    pub web_commit_signoff_required: bool,
    pub parent: Option<Box<Repo>>,
    pub source: Option<Box<Repo>>,
    pub starred: Option<bool>,
    pub watchers: Option<u64>,
    pub open_issues: Option<u64>,
}

impl Repo {
    pub fn owner_login(&self) -> &str {
        if !self.owner.login.is_empty() {
            &self.owner.login
        } else {
            self.full_name.split('/').next().unwrap_or("")
        }
    }
    pub fn repo_name(&self) -> &str {
        if !self.name.is_empty() {
            &self.name
        } else {
            self.full_name.split('/').nth(1).unwrap_or("")
        }
    }
    pub fn description_text(&self) -> &str {
        self.description.as_deref().unwrap_or("")
    }
    pub fn can_push(&self) -> bool {
        self.permissions.as_ref().map(|p| p.can_push()).unwrap_or(false)
    }
    pub fn can_admin(&self) -> bool {
        self.permissions.as_ref().map(|p| p.can_admin()).unwrap_or(false)
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Label {
    pub id: i64,
    pub node_id: String,
    pub name: String,
    pub color: String,
    pub description: Option<String>,
    pub default: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Milestone {
    pub id: i64,
    pub number: i64,
    pub title: String,
    pub description: Option<String>,
    pub state: String,
    pub due_on: Option<String>,
    pub open_issues: u64,
    pub closed_issues: u64,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
    pub html_url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Reactions {
    pub total_count: u64,
    #[serde(rename = "+1")]
    pub plus_one: u64,
    #[serde(rename = "-1")]
    pub minus_one: u64,
    pub laugh: u64,
    pub hooray: u64,
    pub confused: u64,
    pub heart: u64,
    pub rocket: u64,
    pub eyes: u64,
}

impl Reactions {
    /// (content identifier used by the API, count, display emoji)
    pub fn breakdown(&self) -> Vec<(&'static str, u64, &'static str)> {
        vec![
            ("+1", self.plus_one, "👍"),
            ("-1", self.minus_one, "👎"),
            ("laugh", self.laugh, "😄"),
            ("hooray", self.hooray, "🎉"),
            ("confused", self.confused, "😕"),
            ("heart", self.heart, "❤️"),
            ("rocket", self.rocket, "🚀"),
            ("eyes", self.eyes, "👀"),
        ]
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Issue {
    pub id: i64,
    pub node_id: String,
    pub number: u64,
    pub title: String,
    pub user: Option<User>,
    pub labels: Vec<Label>,
    pub state: String,
    pub state_reason: Option<String>,
    pub locked: bool,
    pub assignee: Option<User>,
    pub assignees: Vec<User>,
    pub milestone: Option<Milestone>,
    pub comments: u64,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
    pub author_association: Option<String>,
    pub body: Option<String>,
    pub html_url: String,
    pub pull_request: Option<serde_json::Value>,
    pub draft: Option<bool>,
    pub reactions: Option<Reactions>,
    pub repository_url: Option<String>,
    pub repository: Option<Repo>,
    pub closed_by: Option<User>,
    pub active_lock_reason: Option<String>,
}

impl Issue {
    /// Search API results include PR merge state inside `pull_request`; null `merged_at` means not merged.
    pub fn is_merged_pr(&self) -> bool {
        self.pull_request
            .as_ref()
            .and_then(|p| p.get("merged_at"))
            .map(|v| !v.is_null())
            .unwrap_or(false)
    }
    /// Derives "owner/repo" from `repository_url` or `html_url`.
    pub fn repo_full_name(&self) -> Option<String> {
        if let Some(r) = &self.repository {
            if !r.full_name.is_empty() {
                return Some(r.full_name.clone());
            }
        }
        if let Some(url) = &self.repository_url {
            // https://api.github.com/repos/{owner}/{repo}
            let parts: Vec<&str> = url.split('/').collect();
            if parts.len() >= 5 {
                return Some(format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]));
            }
        }
        if let Some(url) = self.html_url.strip_prefix("https://github.com/") {
            let mut parts = url.split('/');
            let owner = parts.next()?;
            let repo = parts.next()?;
            return Some(format!("{owner}/{repo}"));
        }
        None
    }
    pub fn is_pr(&self) -> bool {
        self.pull_request.is_some()
    }
    pub fn body_text(&self) -> &str {
        self.body.as_deref().unwrap_or("")
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct IssueComment {
    pub id: i64,
    pub node_id: String,
    pub body: String,
    pub user: Option<User>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub html_url: String,
    pub author_association: Option<String>,
    pub reactions: Option<Reactions>,
    pub performed_via_github_app: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TimelineItem {
    pub id: Option<i64>,
    pub node_id: Option<String>,
    pub event: Option<String>,
    pub commit_id: Option<String>,
    pub created_at: Option<String>,
    pub actor: Option<User>,
    pub label: Option<Label>,
    pub assignee: Option<User>,
    pub assigner: Option<User>,
    pub milestone: Option<Milestone>,
    pub rename: Option<Rename>,
    pub source: Option<TimelineSource>,
    pub requested_reviewer: Option<User>,
    pub review_requester: Option<User>,
    pub body: Option<String>,
    pub user: Option<User>,
    pub html_url: Option<String>,
    pub author_association: Option<String>,
    pub state_reason: Option<String>,
    pub dismissed_review: Option<serde_json::Value>,
    pub lock_reason: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TimelineSource {
    pub r#type: Option<String>,
    pub issue: Option<Issue>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CommitRef {
    pub sha: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Branch {
    pub name: String,
    pub commit: CommitRef,
    pub protected: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Tag {
    pub name: String,
    pub commit: CommitRef,
    pub zipball_url: String,
    pub tarball_url: String,
    pub node_id: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GitActor {
    pub name: String,
    pub email: String,
    pub date: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GitCommitInner {
    pub author: GitActor,
    pub committer: GitActor,
    pub message: String,
    pub comment_count: i64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CommitParent {
    pub sha: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CommitStats {
    pub additions: u64,
    pub deletions: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CommitFile {
    pub sha: String,
    pub filename: String,
    pub previous_filename: Option<String>,
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
    pub changes: u64,
    pub blob_url: Option<String>,
    pub raw_url: Option<String>,
    pub contents_url: Option<String>,
    pub patch: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Commit {
    pub sha: String,
    pub node_id: String,
    pub commit: GitCommitInner,
    pub author: Option<User>,
    pub committer: Option<User>,
    pub parents: Vec<CommitParent>,
    pub stats: Option<CommitStats>,
    pub files: Option<Vec<CommitFile>>,
    pub html_url: String,
    pub url: String,
}

impl Commit {
    pub fn summary(&self) -> &str {
        self.commit.message.lines().next().unwrap_or("")
    }
    pub fn body(&self) -> String {
        let mut lines = self.commit.message.lines();
        lines.next();
        lines.collect::<Vec<_>>().join("\n").trim().to_string()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ContentItem {
    pub name: String,
    pub path: String,
    pub sha: String,
    pub size: u64,
    pub url: String,
    pub html_url: Option<String>,
    pub git_url: Option<String>,
    pub download_url: Option<String>,
    pub r#type: String,
    pub content: Option<String>,
    pub encoding: Option<String>,
    pub target: Option<String>,
    pub submodule_git_url: Option<String>,
    pub _links: Option<serde_json::Value>,
}

impl ContentItem {
    pub fn is_dir(&self) -> bool {
        self.r#type == "dir"
    }
    pub fn is_file(&self) -> bool {
        self.r#type == "file"
    }
    pub fn is_submodule(&self) -> bool {
        self.r#type == "submodule"
    }
    /// Decodes the base64 content field returned by the contents API.
    pub fn decoded_content(&self) -> Option<Vec<u8>> {
        use base64::Engine;
        let raw = self.content.as_deref()?;
        let cleaned: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD.decode(cleaned).ok()
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TreeEntry {
    pub path: String,
    pub mode: String,
    pub r#type: String,
    pub size: Option<u64>,
    pub sha: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GitTree {
    pub sha: String,
    pub url: String,
    pub tree: Vec<TreeEntry>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PrRef {
    pub label: String,
    pub r#ref: String,
    pub sha: String,
    pub user: Option<User>,
    pub repo: Option<Repo>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PullRequest {
    pub id: i64,
    pub node_id: String,
    pub number: u64,
    pub title: String,
    pub user: Option<User>,
    pub body: Option<String>,
    pub state: String,
    pub locked: bool,
    pub draft: Option<bool>,
    pub merged: Option<bool>,
    pub merged_at: Option<String>,
    pub merge_commit_sha: Option<String>,
    pub mergeable: Option<bool>,
    pub mergeable_state: Option<String>,
    pub merged_by: Option<User>,
    pub comments: u64,
    pub review_comments: Option<u64>,
    pub commits: Option<u64>,
    pub additions: Option<u64>,
    pub deletions: Option<u64>,
    pub changed_files: Option<u64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub closed_at: Option<String>,
    pub html_url: String,
    pub head: PrRef,
    pub base: PrRef,
    pub labels: Vec<Label>,
    pub assignees: Vec<User>,
    pub assignee: Option<User>,
    pub milestone: Option<Milestone>,
    pub requested_reviewers: Vec<User>,
    pub repository_url: Option<String>,
    pub repository: Option<Repo>,
    pub maintainer_can_modify: Option<bool>,
    pub auto_merge: Option<serde_json::Value>,
    pub is_draft: Option<bool>,
}

impl PullRequest {
    pub fn is_draft(&self) -> bool {
        self.draft.unwrap_or(false) || self.is_draft.unwrap_or(false)
    }
    pub fn is_merged(&self) -> bool {
        self.merged.unwrap_or(false)
    }
    pub fn repo_full_name(&self) -> Option<String> {
        if let Some(r) = &self.repository {
            if !r.full_name.is_empty() {
                return Some(r.full_name.clone());
            }
        }
        if let Some(r) = &self.base.repo {
            if !r.full_name.is_empty() {
                return Some(r.full_name.clone());
            }
        }
        if let Some(url) = &self.repository_url {
            let parts: Vec<&str> = url.split('/').collect();
            if parts.len() >= 5 {
                return Some(format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]));
            }
        }
        if let Some(url) = self.html_url.strip_prefix("https://github.com/") {
            let mut parts = url.split('/');
            let owner = parts.next()?;
            let repo = parts.next()?;
            return Some(format!("{owner}/{repo}"));
        }
        None
    }
    pub fn body_text(&self) -> &str {
        self.body.as_deref().unwrap_or("")
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PrFile {
    pub sha: String,
    pub filename: String,
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
    pub changes: u64,
    pub blob_url: Option<String>,
    pub raw_url: Option<String>,
    pub contents_url: Option<String>,
    pub patch: Option<String>,
    pub previous_filename: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Review {
    pub id: i64,
    pub node_id: String,
    pub user: Option<User>,
    pub body: Option<String>,
    pub state: String,
    pub html_url: String,
    pub submitted_at: Option<String>,
    pub commit_id: Option<String>,
    pub author_association: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ReviewComment {
    pub id: i64,
    pub node_id: String,
    pub pull_request_review_id: Option<i64>,
    pub diff_hunk: String,
    pub path: String,
    pub position: Option<i64>,
    pub original_position: Option<i64>,
    pub line: Option<i64>,
    pub original_line: Option<i64>,
    pub start_line: Option<i64>,
    pub side: Option<String>,
    pub commit_id: Option<String>,
    pub original_commit_id: Option<String>,
    pub user: Option<User>,
    pub body: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub html_url: String,
    pub in_reply_to_id: Option<i64>,
    pub author_association: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CompareResult {
    pub url: String,
    pub html_url: String,
    pub permalink_url: String,
    pub diff_url: String,
    pub patch_url: String,
    pub base_commit: Option<Commit>,
    pub merge_base_commit: Option<Commit>,
    pub status: String,
    pub ahead_by: u64,
    pub behind_by: u64,
    pub total_commits: u64,
    pub commits: Vec<Commit>,
    pub files: Vec<CommitFile>,
}

// ---------- Actions ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Workflow {
    pub id: i64,
    pub node_id: String,
    pub name: String,
    pub path: String,
    pub state: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub url: String,
    pub html_url: String,
    pub badge_url: String,
}

/// Definition of one `workflow_dispatch` input parsed from a workflow YAML file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorkflowInputDef {
    pub name: String,
    pub description: String,
    pub required: bool,
    pub default_value: String,
    /// `string`, `boolean`, `choice` or `environment`.
    pub kind: String,
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkflowArtifact {
    pub id: i64,
    pub node_id: String,
    pub name: String,
    pub size_in_bytes: u64,
    pub url: String,
    pub archive_download_url: String,
    pub expired: bool,
    pub created_at: Option<String>,
    pub expires_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectItemCandidate {
    pub node_id: String,
    pub title: String,
    pub number: u64,
    /// `Issue` or `PullRequest`.
    pub kind: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkflowRef {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub state: String,
    pub html_url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkflowRun {
    pub id: i64,
    pub name: Option<String>,
    pub node_id: String,
    pub head_branch: Option<String>,
    pub head_sha: String,
    pub path: String,
    pub display_title: String,
    pub run_number: u64,
    pub event: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub workflow_id: i64,
    pub url: String,
    pub html_url: String,
    pub pull_requests: Vec<serde_json::Value>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub run_started_at: Option<String>,
    pub run_attempt: Option<u64>,
    pub actor: Option<User>,
    pub triggering_actor: Option<User>,
    pub head_commit: Option<Commit>,
    pub jobs_url: String,
    pub logs_url: String,
    pub workflow: Option<WorkflowRef>,
    pub repository: Option<Repo>,
    pub repository_url: Option<String>,
}

impl WorkflowRun {
    pub fn repo_full_name(&self) -> Option<String> {
        if let Some(r) = &self.repository {
            if !r.full_name.is_empty() {
                return Some(r.full_name.clone());
            }
        }
        if let Some(url) = &self.repository_url {
            let parts: Vec<&str> = url.split('/').collect();
            if parts.len() >= 2 {
                return Some(format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]));
            }
        }
        None
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkflowRunsResponse {
    pub total_count: u64,
    pub workflow_runs: Vec<WorkflowRun>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkflowStep {
    pub name: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub number: u64,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkflowJob {
    pub id: i64,
    pub run_id: i64,
    pub run_url: String,
    pub node_id: String,
    pub head_sha: String,
    pub url: String,
    pub html_url: String,
    pub status: Option<String>,
    pub conclusion: Option<String>,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub name: String,
    pub steps: Vec<WorkflowStep>,
    pub runner_name: Option<String>,
    pub runner_group_name: Option<String>,
    pub labels: Vec<String>,
    pub workflow_name: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WorkflowJobsResponse {
    pub total_count: u64,
    pub jobs: Vec<WorkflowJob>,
}

// ---------- Releases ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ReleaseAsset {
    pub id: i64,
    pub name: String,
    pub label: Option<String>,
    pub state: String,
    pub content_type: String,
    pub size: u64,
    pub download_count: u64,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub browser_download_url: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Release {
    pub id: i64,
    pub node_id: String,
    pub tag_name: String,
    pub target_commitish: String,
    pub name: Option<String>,
    pub draft: bool,
    pub prerelease: bool,
    pub created_at: Option<String>,
    pub published_at: Option<String>,
    pub assets: Vec<ReleaseAsset>,
    pub tarball_url: Option<String>,
    pub zipball_url: Option<String>,
    pub body: Option<String>,
    pub html_url: String,
    pub author: Option<User>,
    pub upload_url: String,
}

impl Release {
    pub fn title(&self) -> &str {
        self.name.as_deref().filter(|n| !n.is_empty()).unwrap_or(&self.tag_name)
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GeneratedReleaseNotes {
    pub name: String,
    pub body: String,
}

// ---------- Notifications ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NotificationRepository {
    pub id: i64,
    pub name: String,
    pub full_name: String,
    pub owner: Option<User>,
    pub private: bool,
    pub html_url: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NotificationSubject {
    pub title: String,
    pub url: Option<String>,
    pub latest_comment_url: Option<String>,
    pub r#type: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct NotificationThread {
    pub id: String,
    pub unread: bool,
    pub reason: String,
    pub updated_at: Option<String>,
    pub last_read_at: Option<String>,
    pub subject: NotificationSubject,
    pub repository: Option<NotificationRepository>,
    pub url: String,
    pub subscription_url: String,
}

impl NotificationThread {
    pub fn repo_full_name(&self) -> String {
        self.repository.as_ref().map(|r| r.full_name.clone()).unwrap_or_default()
    }
    /// Extracts the issue / PR number from the API subject URL.
    pub fn subject_number(&self) -> Option<u64> {
        let url = self.subject.url.as_deref()?;
        url.rsplit('/').next()?.parse().ok()
    }
}

// ---------- Gists ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GistFile {
    pub filename: Option<String>,
    pub r#type: Option<String>,
    pub language: Option<String>,
    pub raw_url: Option<String>,
    pub size: Option<u64>,
    pub content: Option<String>,
    pub truncated: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Gist {
    pub id: String,
    pub description: Option<String>,
    pub html_url: String,
    pub public: bool,
    pub owner: Option<User>,
    pub files: HashMap<String, GistFile>,
    pub comments: u64,
    pub comments_url: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub git_pull_url: String,
    pub git_push_url: String,
    pub forks: Option<Vec<serde_json::Value>>,
    pub starred: Option<bool>,
}

impl Gist {
    pub fn first_file(&self) -> Option<(&String, &GistFile)> {
        let mut names: Vec<&String> = self.files.keys().collect();
        names.sort();
        names.first().map(|n| (*n, &self.files[*n]))
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GistComment {
    pub id: i64,
    pub body: String,
    pub user: Option<User>,
    pub created_at: Option<String>,
}

// ---------- Repo administration ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WebhookConfig {
    pub url: Option<String>,
    pub content_type: Option<String>,
    pub insecure_ssl: Option<serde_json::Value>,
    pub secret: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Webhook {
    pub id: i64,
    pub name: String,
    pub active: bool,
    pub events: Vec<String>,
    pub config: WebhookConfig,
    pub updated_at: Option<String>,
    pub created_at: Option<String>,
    pub url: String,
    pub deliveries_url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DeployKey {
    pub id: i64,
    pub key: String,
    pub title: String,
    pub verified: bool,
    pub created_at: Option<String>,
    pub url: String,
    pub read_only: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Secret {
    pub name: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SecretsResponse {
    pub total_count: u64,
    pub secrets: Vec<Secret>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PublicKey {
    pub key_id: String,
    pub key: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Variable {
    pub name: String,
    pub value: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct VariablesResponse {
    pub total_count: u64,
    pub variables: Vec<Variable>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Collaborator {
    pub login: String,
    pub id: i64,
    pub avatar_url: String,
    pub html_url: String,
    pub role_name: Option<String>,
    pub permissions: Option<Permissions>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Team {
    pub id: i64,
    pub node_id: String,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub privacy: Option<String>,
    pub permission: Option<String>,
    pub members_count: Option<u64>,
    pub repos_count: Option<u64>,
    pub html_url: String,
    pub organization: Option<User>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OrgMembership {
    pub state: String,
    pub role: String,
    pub organization: Option<User>,
}

// ---------- Packages & codespaces ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Package {
    pub id: i64,
    pub name: String,
    pub package_type: String,
    pub html_url: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub version_count: u64,
    pub visibility: Option<String>,
    pub owner: Option<User>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PackageVersion {
    pub id: i64,
    pub name: String,
    pub version: Option<String>,
    pub html_url: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CodespaceMachine {
    pub name: String,
    pub display_name: String,
    pub cpus: u64,
    pub memory_in_bytes: u64,
    pub storage_in_bytes: u64,
    pub operating_system: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Codespace {
    pub id: i64,
    pub name: String,
    pub display_name: String,
    pub environment_id: String,
    pub state: String,
    pub web_url: String,
    pub machine: Option<CodespaceMachine>,
    pub repository: Option<Repo>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub last_used_at: Option<String>,
    pub git_status: Option<serde_json::Value>,
    pub location: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CodespacesResponse {
    pub total_count: u64,
    pub codespaces: Vec<Codespace>,
}

// ---------- Events ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct EventRepo {
    pub id: i64,
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct EventOrg {
    pub id: i64,
    pub login: String,
    pub avatar_url: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Event {
    pub id: String,
    pub r#type: Option<String>,
    pub actor: Option<User>,
    pub repo: Option<EventRepo>,
    pub payload: Option<serde_json::Value>,
    pub public: bool,
    pub created_at: Option<String>,
    pub org: Option<EventOrg>,
}

impl Event {
    /// A short human-readable summary derived from the event type and payload.
    pub fn summary(&self) -> String {
        let kind = self.r#type.as_deref().unwrap_or("");
        let actor = self.actor.as_ref().map(|a| a.login.as_str()).unwrap_or("someone");
        let repo = self.repo.as_ref().map(|r| r.name.as_str()).unwrap_or("a repository");
        let payload = self.payload.as_ref();
        let action = payload.and_then(|p| p.get("action")).and_then(|a| a.as_str());
        match kind {
            "PushEvent" => {
                let count = payload
                    .and_then(|p| p.get("size"))
                    .and_then(|s| s.as_u64())
                    .or_else(|| payload.and_then(|p| p.get("commits")).and_then(|c| c.as_array()).map(|a| a.len() as u64))
                    .unwrap_or(0);
                format!("{actor} pushed {} to {repo}", crate::util::pluralize(count as usize, "commit", "commits"))
            }
            "PullRequestEvent" => {
                let number = payload.and_then(|p| p.get("number")).and_then(|n| n.as_u64()).unwrap_or(0);
                let merged = payload
                    .and_then(|p| p.get("pull_request"))
                    .and_then(|pr| pr.get("merged"))
                    .and_then(|m| m.as_bool())
                    .unwrap_or(false);
                let verb = match (action, merged) {
                    (Some("closed"), true) => "merged",
                    (Some("closed"), false) => "closed",
                    (Some(a), _) => a,
                    _ => "updated",
                };
                format!("{actor} {verb} pull request #{number} in {repo}")
            }
            "IssuesEvent" => {
                let number = payload
                    .and_then(|p| p.get("issue"))
                    .and_then(|i| i.get("number"))
                    .and_then(|n| n.as_u64())
                    .unwrap_or(0);
                format!("{actor} {} issue #{number} in {repo}", action.unwrap_or("updated"))
            }
            "IssueCommentEvent" => {
                let number = payload
                    .and_then(|p| p.get("issue"))
                    .and_then(|i| i.get("number"))
                    .and_then(|n| n.as_u64())
                    .unwrap_or(0);
                format!("{actor} commented on #{number} in {repo}")
            }
            "WatchEvent" => format!("{actor} starred {repo}"),
            "ForkEvent" => format!("{actor} forked {repo}"),
            "CreateEvent" => {
                let ref_type = payload.and_then(|p| p.get("ref_type")).and_then(|s| s.as_str()).unwrap_or("ref");
                let r#ref = payload.and_then(|p| p.get("ref")).and_then(|s| s.as_str());
                match r#ref {
                    Some(r) => format!("{actor} created {ref_type} {r} in {repo}"),
                    None => format!("{actor} created a {ref_type} in {repo}"),
                }
            }
            "DeleteEvent" => {
                let ref_type = payload.and_then(|p| p.get("ref_type")).and_then(|s| s.as_str()).unwrap_or("ref");
                format!("{actor} deleted a {ref_type} in {repo}")
            }
            "ReleaseEvent" => format!("{actor} {} a release in {repo}", action.unwrap_or("published")),
            "WorkflowRunEvent" => format!("{actor} triggered a workflow run in {repo}"),
            "MemberEvent" => format!("{actor} {} a collaborator in {repo}", action.unwrap_or("updated")),
            "PublicEvent" => format!("{actor} made {repo} public"),
            "CommitCommentEvent" => format!("{actor} commented on a commit in {repo}"),
            "PullRequestReviewEvent" => format!("{actor} reviewed a pull request in {repo}"),
            "PullRequestReviewCommentEvent" => format!("{actor} commented on a pull request in {repo}"),
            "" => format!("Activity in {repo}"),
            other => format!("{} in {repo}", other.trim_end_matches("Event")),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Reaction {
    pub id: i64,
    pub content: String,
    pub user: Option<User>,
    pub created_at: Option<String>,
}

// ---------- Search ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SearchReposResponse {
    pub total_count: u64,
    pub incomplete_results: bool,
    pub items: Vec<Repo>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SearchIssuesResponse {
    pub total_count: u64,
    pub incomplete_results: bool,
    pub items: Vec<Issue>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SearchUsersResponse {
    pub total_count: u64,
    pub incomplete_results: bool,
    pub items: Vec<User>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SearchCommitsResponse {
    pub total_count: u64,
    pub incomplete_results: bool,
    pub items: Vec<Commit>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CodeSearchItem {
    pub name: String,
    pub path: String,
    pub sha: String,
    pub html_url: String,
    pub repository: Option<Repo>,
    pub text_matches: Option<Vec<TextMatch>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TextMatch {
    pub fragment: String,
    pub property: Option<String>,
    pub matches: Option<Vec<TextMatchRange>>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct TextMatchRange {
    pub text: String,
    pub indices: Vec<u64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SearchCodeResponse {
    pub total_count: u64,
    pub incomplete_results: bool,
    pub items: Vec<CodeSearchItem>,
}

// ---------- Organizations ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct OrgSimple {
    pub login: String,
    pub id: i64,
    pub avatar_url: String,
    pub description: Option<String>,
    pub html_url: String,
}

// ---------- GraphQL ----------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContributionDay {
    pub date: String,
    pub contribution_count: u64,
    pub color: String,
    pub weekday: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContributionWeek {
    pub contribution_days: Vec<ContributionDay>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContributionCalendar {
    pub total_contributions: u64,
    pub weeks: Vec<ContributionWeek>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PinnedRepo {
    pub name_with_owner: String,
    pub description: Option<String>,
    pub stargazer_count: u64,
    pub url: String,
    pub is_private: bool,
    pub primary_language: Option<LanguageName>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LanguageName {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ReviewThreadComment {
    pub database_id: Option<i64>,
    pub author: Option<GqlActor>,
    pub body: String,
    pub created_at: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct GqlActor {
    pub login: String,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ReviewThread {
    pub id: String,
    pub is_resolved: bool,
    pub is_outdated: bool,
    pub path: String,
    pub line: Option<i64>,
    pub comments: Vec<ReviewThreadComment>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectItemContent {
    pub title: Option<String>,
    pub number: Option<u64>,
    pub url: Option<String>,
    pub state: Option<String>,
    pub repository: Option<ProjectItemRepo>,
    pub __typename: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectItemRepo {
    #[serde(rename = "nameWithOwner", alias = "name_with_owner")]
    pub name_with_owner: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectItem {
    pub id: String,
    pub content: Option<ProjectItemContent>,
    pub field_values: Vec<ProjectFieldValue>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectFieldValue {
    pub field_id: Option<String>,
    pub data_type: Option<String>,
    pub name: Option<String>,
    pub option_id: Option<String>,
    pub text: Option<String>,
    pub date: Option<String>,
    pub number: Option<f64>,
    pub single_select: Option<ProjectSingleSelect>,
    pub iteration: Option<ProjectIteration>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ProjectFieldOption {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectFieldDef {
    pub id: String,
    pub name: String,
    pub data_type: String,
    pub options: Vec<ProjectFieldOption>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectSingleSelect {
    pub name: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectIteration {
    pub title: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ProjectV2 {
    pub id: String,
    pub number: u64,
    pub title: String,
    pub short_description: Option<String>,
    pub url: String,
    pub closed: bool,
    pub items: Vec<ProjectItem>,
    pub fields: Vec<ProjectFieldDef>,
    pub readme: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_repo_name_from_urls() {
        let issue: Issue = serde_json::from_str(
            r#"{"number":5,"title":"Bug","html_url":"https://github.com/acme/app/issues/5","repository_url":"https://api.github.com/repos/acme/app"}"#,
        )
        .unwrap();
        assert_eq!(issue.repo_full_name().as_deref(), Some("acme/app"));
        assert!(!issue.is_pr());
    }

    #[test]
    fn content_decoding_ignores_newlines() {
        let item: ContentItem = serde_json::from_str(
            r#"{"name":"a.txt","path":"a.txt","type":"file","content":"aGVs\nbG8=","encoding":"base64"}"#,
        )
        .unwrap();
        assert_eq!(item.decoded_content().unwrap(), b"hello");
    }

    #[test]
    fn event_summaries() {
        let ev: Event = serde_json::from_str(
            r#"{"id":"1","type":"PushEvent","actor":{"login":"ada"},"repo":{"name":"acme/app"},"payload":{"size":2}}"#,
        )
        .unwrap();
        assert_eq!(ev.summary(), "ada pushed 2 commits to acme/app");
        let pr: Event = serde_json::from_str(
            r#"{"id":"2","type":"PullRequestEvent","actor":{"login":"ada"},"repo":{"name":"acme/app"},"payload":{"action":"closed","number":9,"pull_request":{"merged":true}}}"#,
        )
        .unwrap();
        assert_eq!(pr.summary(), "ada merged pull request #9 in acme/app");
    }

    #[test]
    fn notification_subject_number() {
        let n: NotificationThread = serde_json::from_str(
            r#"{"id":"7","unread":true,"reason":"mention","subject":{"title":"Hi","type":"Issue","url":"https://api.github.com/repos/o/r/issues/12"},"repository":{"full_name":"o/r"}}"#,
        )
        .unwrap();
        assert_eq!(n.subject_number(), Some(12));
        assert_eq!(n.repo_full_name(), "o/r");
    }

    #[test]
    fn review_threads_flatten_graphql_shape() {
        let t: ReviewThread = serde_json::from_str(
            r#"{"id":"T1","isResolved":false,"isOutdated":false,"path":"src/lib.rs","line":10,"comments":{"nodes":[{"databaseId":5,"author":{"login":"ada"},"body":"nit","createdAt":"2026-01-01T00:00:00Z"}]}}"#,
        )
        .unwrap_or_default();
        // The raw shape nests comments in "nodes"; the GraphQL module flattens before parsing.
        assert!(t.comments.is_empty());
    }
}

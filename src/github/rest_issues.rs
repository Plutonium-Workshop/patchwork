//! Issue, comment, label, milestone, timeline and reaction REST endpoints.

use super::types::*;
use super::{repo_api, seg, ApiError, GitHub, Page};
use reqwest::Method;
use serde_json::{json, Value};

impl GitHub {
    #[allow(clippy::too_many_arguments)]
    pub async fn issues(&self, owner: &str, repo: &str, state: &str, labels: Option<&str>, assignee: Option<&str>, milestone: Option<&str>, sort: &str, page: u32) -> Result<Page<Issue>, ApiError> {
        let mut q: Vec<(&str, String)> = vec![
            ("state", state.to_string()),
            ("sort", sort.to_string()),
            ("per_page", "30".to_string()),
            ("page", page.to_string()),
        ];
        if let Some(l) = labels.filter(|s| !s.trim().is_empty()) {
            q.push(("labels", l.trim().to_string()));
        }
        if let Some(a) = assignee.filter(|s| !s.trim().is_empty()) {
            q.push(("assignee", a.trim().to_string()));
        }
        if let Some(m) = milestone.filter(|s| !s.trim().is_empty()) {
            q.push(("milestone", m.trim().to_string()));
        }
        let mut page_data: Page<Issue> = self.get_page(&format!("{}/issues", repo_api(owner, repo)), &q).await?;
        // The issues endpoint also returns pull requests; keep only real issues here.
        page_data.items.retain(|i| !i.is_pr());
        Ok(page_data)
    }

    pub async fn issue(&self, owner: &str, repo: &str, number: u64) -> Result<Issue, ApiError> {
        self.get_json(&format!("{}/issues/{}", repo_api(owner, repo), number), &[]).await
    }

    pub async fn create_issue(&self, owner: &str, repo: &str, title: &str, body: &str, labels: &[String], assignees: &[String], milestone: Option<i64>) -> Result<Issue, ApiError> {
        let mut payload = json!({ "title": title, "body": body });
        if !labels.is_empty() {
            payload["labels"] = json!(labels);
        }
        if !assignees.is_empty() {
            payload["assignees"] = json!(assignees);
        }
        if let Some(m) = milestone {
            payload["milestone"] = json!(m);
        }
        self.send_json(Method::POST, &format!("{}/issues", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn update_issue(&self, owner: &str, repo: &str, number: u64, patch: Value) -> Result<Issue, ApiError> {
        self.send_json(Method::PATCH, &format!("{}/issues/{}", repo_api(owner, repo), number), Some(&patch)).await
    }

    pub async fn issue_comments(&self, owner: &str, repo: &str, number: u64) -> Result<Vec<IssueComment>, ApiError> {
        self.get_all(&format!("{}/issues/{}/comments", repo_api(owner, repo), number), &[], 3).await
    }

    pub async fn create_issue_comment(&self, owner: &str, repo: &str, number: u64, body: &str) -> Result<IssueComment, ApiError> {
        self.send_json(Method::POST, &format!("{}/issues/{}/comments", repo_api(owner, repo), number), Some(&json!({ "body": body }))).await
    }

    pub async fn update_issue_comment(&self, owner: &str, repo: &str, comment_id: i64, body: &str) -> Result<IssueComment, ApiError> {
        self.send_json(Method::PATCH, &format!("{}/issues/comments/{}", repo_api(owner, repo), comment_id), Some(&json!({ "body": body }))).await
    }

    pub async fn delete_issue_comment(&self, owner: &str, repo: &str, comment_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/issues/comments/{}", repo_api(owner, repo), comment_id), None).await
    }

    /// Full issue timeline (events, cross-references, comments, reviews).
    pub async fn issue_timeline(&self, owner: &str, repo: &str, number: u64) -> Result<Vec<TimelineItem>, ApiError> {
        self.get_all(&format!("{}/issues/{}/timeline", repo_api(owner, repo), number), &[], 3).await
    }

    // ---------- Labels ----------

    pub async fn labels(&self, owner: &str, repo: &str) -> Result<Vec<Label>, ApiError> {
        self.get_all(&format!("{}/labels", repo_api(owner, repo)), &[], 3).await
    }

    pub async fn create_label(&self, owner: &str, repo: &str, name: &str, color: &str, description: &str) -> Result<Label, ApiError> {
        let color = color.trim().trim_start_matches('#');
        let mut payload = json!({ "name": name, "color": color });
        if !description.trim().is_empty() {
            payload["description"] = json!(description.trim());
        }
        self.send_json(Method::POST, &format!("{}/labels", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn delete_label(&self, owner: &str, repo: &str, name: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/labels/{}", repo_api(owner, repo), seg(name)), None).await
    }

    // ---------- Milestones ----------

    pub async fn milestones(&self, owner: &str, repo: &str) -> Result<Vec<Milestone>, ApiError> {
        self.get_all(&format!("{}/milestones", repo_api(owner, repo)), &[("state".into(), "all".into())], 3).await
    }

    pub async fn create_milestone(&self, owner: &str, repo: &str, title: &str, description: &str, due_on: Option<&str>) -> Result<Milestone, ApiError> {
        let mut payload = json!({ "title": title });
        if !description.trim().is_empty() {
            payload["description"] = json!(description.trim());
        }
        if let Some(d) = due_on.filter(|d| !d.trim().is_empty()) {
            payload["due_on"] = json!(d.trim());
        }
        self.send_json(Method::POST, &format!("{}/milestones", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn update_milestone(&self, owner: &str, repo: &str, number: i64, patch: Value) -> Result<Milestone, ApiError> {
        self.send_json(Method::PATCH, &format!("{}/milestones/{}", repo_api(owner, repo), number), Some(&patch)).await
    }

    pub async fn delete_milestone(&self, owner: &str, repo: &str, number: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/milestones/{}", repo_api(owner, repo), number), None).await
    }

    // ---------- Reactions ----------

    pub async fn issue_reactions(&self, owner: &str, repo: &str, issue_number: u64) -> Result<Vec<Reaction>, ApiError> {
        self.get_all(&format!("{}/issues/{}/reactions", repo_api(owner, repo), issue_number), &[], 3).await
    }

    pub async fn add_issue_reaction(&self, owner: &str, repo: &str, issue_number: u64, content: &str) -> Result<Reaction, ApiError> {
        self.send_json(Method::POST, &format!("{}/issues/{}/reactions", repo_api(owner, repo), issue_number), Some(&json!({ "content": content }))).await
    }

    pub async fn delete_issue_reaction(&self, owner: &str, repo: &str, issue_number: u64, reaction_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/issues/{}/reactions/{}", repo_api(owner, repo), issue_number, reaction_id), None).await
    }
}

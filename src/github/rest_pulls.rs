//! Pull request, review and review-comment REST endpoints.

use super::types::*;
use super::{repo_api, ApiError, GitHub, Page};
use reqwest::Method;
use serde_json::{json, Value};

impl GitHub {
    pub async fn pulls(&self, owner: &str, repo: &str, state: &str, head: Option<&str>, base: Option<&str>, page: u32) -> Result<Page<PullRequest>, ApiError> {
        let mut q: Vec<(&str, String)> = vec![
            ("state", state.to_string()),
            ("per_page", "30".to_string()),
            ("page", page.to_string()),
        ];
        if let Some(h) = head.filter(|s| !s.is_empty()) {
            q.push(("head", h.to_string()));
        }
        if let Some(b) = base.filter(|s| !s.is_empty()) {
            q.push(("base", b.to_string()));
        }
        self.get_page(&format!("{}/pulls", repo_api(owner, repo)), &q).await
    }

    pub async fn pull(&self, owner: &str, repo: &str, number: u64) -> Result<PullRequest, ApiError> {
        self.get_json(&format!("{}/pulls/{}", repo_api(owner, repo), number), &[]).await
    }

    pub async fn create_pull(&self, owner: &str, repo: &str, title: &str, head: &str, base: &str, body: &str, draft: bool) -> Result<PullRequest, ApiError> {
        let payload = json!({
            "title": title,
            "head": head,
            "base": base,
            "body": body,
            "draft": draft,
        });
        self.send_json(Method::POST, &format!("{}/pulls", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn update_pull(&self, owner: &str, repo: &str, number: u64, patch: Value) -> Result<PullRequest, ApiError> {
        self.send_json(Method::PATCH, &format!("{}/pulls/{}", repo_api(owner, repo), number), Some(&patch)).await
    }

    pub async fn pull_files(&self, owner: &str, repo: &str, number: u64) -> Result<Vec<PrFile>, ApiError> {
        self.get_all(&format!("{}/pulls/{}/files", repo_api(owner, repo), number), &[], 3).await
    }

    pub async fn pull_commits(&self, owner: &str, repo: &str, number: u64) -> Result<Vec<Commit>, ApiError> {
        self.get_all(&format!("{}/pulls/{}/commits", repo_api(owner, repo), number), &[], 2).await
    }

    pub async fn pull_reviews(&self, owner: &str, repo: &str, number: u64) -> Result<Vec<Review>, ApiError> {
        self.get_all(&format!("{}/pulls/{}/reviews", repo_api(owner, repo), number), &[], 2).await
    }

    /// Creates and submits a review. `event` is APPROVE, REQUEST_CHANGES or COMMENT.
    /// `comments` items: {path, line, side, body, start_line?}.
    pub async fn create_review(&self, owner: &str, repo: &str, number: u64, event: &str, body: &str, comments: Vec<Value>) -> Result<Review, ApiError> {
        let mut payload = json!({ "event": event, "body": body });
        if !comments.is_empty() {
            payload["comments"] = json!(comments);
        }
        self.send_json(Method::POST, &format!("{}/pulls/{}/reviews", repo_api(owner, repo), number), Some(&payload)).await
    }

    pub async fn dismiss_review(&self, owner: &str, repo: &str, number: u64, review_id: i64, message: &str) -> Result<Review, ApiError> {
        self.send_json(
            Method::PUT,
            &format!("{}/pulls/{}/reviews/{}/dismissals", repo_api(owner, repo), number, review_id),
            Some(&json!({ "message": message, "event": "DISMISS" })),
        )
        .await
    }

    pub async fn pull_review_comments(&self, owner: &str, repo: &str, number: u64) -> Result<Vec<ReviewComment>, ApiError> {
        self.get_all(&format!("{}/pulls/{}/comments", repo_api(owner, repo), number), &[], 3).await
    }

    /// Creates an inline review comment on a specific line of a file.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_review_comment(&self, owner: &str, repo: &str, number: u64, body: &str, commit_id: &str, path: &str, line: u64, side: &str, start_line: Option<u64>) -> Result<ReviewComment, ApiError> {
        let mut payload = json!({
            "body": body,
            "commit_id": commit_id,
            "path": path,
            "line": line,
            "side": side,
        });
        if let Some(s) = start_line {
            payload["start_line"] = json!(s);
            payload["start_side"] = json!(side);
        }
        self.send_json(Method::POST, &format!("{}/pulls/{}/comments", repo_api(owner, repo), number), Some(&payload)).await
    }

    pub async fn reply_review_comment(&self, owner: &str, repo: &str, number: u64, comment_id: i64, body: &str) -> Result<ReviewComment, ApiError> {
        let payload = json!({ "body": body, "in_reply_to": comment_id });
        self.send_json(Method::POST, &format!("{}/pulls/{}/comments", repo_api(owner, repo), number), Some(&payload)).await
    }

    pub async fn update_review_comment(&self, owner: &str, repo: &str, comment_id: i64, body: &str) -> Result<ReviewComment, ApiError> {
        self.send_json(Method::PATCH, &format!("{}/pulls/comments/{}", repo_api(owner, repo), comment_id), Some(&json!({ "body": body }))).await
    }

    pub async fn delete_review_comment(&self, owner: &str, repo: &str, comment_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/pulls/comments/{}", repo_api(owner, repo), comment_id), None).await
    }

    /// Merges a pull request. `method` is merge, squash or rebase.
    pub async fn merge_pull(&self, owner: &str, repo: &str, number: u64, method: &str, title: Option<&str>, message: Option<&str>, sha: Option<&str>) -> Result<Value, ApiError> {
        let mut payload = json!({ "merge_method": method });
        if let Some(t) = title.filter(|t| !t.is_empty()) {
            payload["commit_title"] = json!(t);
        }
        if let Some(m) = message.filter(|m| !m.is_empty()) {
            payload["commit_message"] = json!(m);
        }
        if let Some(s) = sha.filter(|s| !s.is_empty()) {
            payload["sha"] = json!(s);
        }
        self.send_json(Method::PUT, &format!("{}/pulls/{}/merge", repo_api(owner, repo), number), Some(&payload)).await
    }

    pub async fn update_pull_branch(&self, owner: &str, repo: &str, number: u64, expected_head_sha: Option<&str>) -> Result<Value, ApiError> {
        let mut payload = json!({});
        if let Some(s) = expected_head_sha.filter(|s| !s.is_empty()) {
            payload["expected_head_sha"] = json!(s);
        }
        self.send_json(Method::PUT, &format!("{}/pulls/{}/update-branch", repo_api(owner, repo), number), Some(&payload)).await
    }
}

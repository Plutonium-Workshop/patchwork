//! Repository, content, commit and user REST endpoints.

use super::types::*;
use super::{encode_path, repo_api, seg, ApiError, GitHub, Page, API_BASE};
use base64::Engine;
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashMap;

impl GitHub {
    // ---------- Users ----------

    pub async fn current_user(&self) -> Result<User, ApiError> {
        self.get_json("/user", &[]).await
    }

    pub async fn user(&self, login: &str) -> Result<User, ApiError> {
        self.get_json(&format!("/users/{}", seg(login)), &[]).await
    }

    pub async fn user_repos(&self, login: &str) -> Result<Vec<Repo>, ApiError> {
        self.get_all(&format!("/users/{}/repos", seg(login)), &[("sort".into(), "updated".into())], 5).await
    }

    pub async fn my_repos(&self) -> Result<Vec<Repo>, ApiError> {
        self.get_all(
            "/user/repos",
            &[
                ("affiliation".into(), "owner,collaborator,organization_member".into()),
                ("sort".into(), "updated".into()),
            ],
            5,
        )
        .await
    }

    pub async fn org_repos(&self, org: &str) -> Result<Vec<Repo>, ApiError> {
        self.get_all(&format!("/orgs/{}/repos", seg(org)), &[("sort".into(), "updated".into())], 5).await
    }

    pub async fn starred_repos(&self) -> Result<Vec<Repo>, ApiError> {
        self.get_all("/user/starred", &[("sort".into(), "updated".into())], 5).await
    }

    pub async fn received_events(&self, login: &str) -> Result<Vec<Event>, ApiError> {
        self.get_all(&format!("/users/{}/received_events", seg(login)), &[], 2).await
    }

    pub async fn followers(&self, login: &str) -> Result<Vec<User>, ApiError> {
        self.get_all(&format!("/users/{}/followers", seg(login)), &[], 3).await
    }

    pub async fn following(&self, login: &str) -> Result<Vec<User>, ApiError> {
        self.get_all(&format!("/users/{}/following", seg(login)), &[], 3).await
    }

    pub async fn is_following(&self, login: &str) -> Result<bool, ApiError> {
        let url = format!("{}/user/following/{}", super::API_BASE, seg(login));
        match self.get_bytes(&url, None).await {
            Ok(_) => Ok(true),
            Err(e) if e.is_not_found() => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub async fn follow(&self, login: &str) -> Result<(), ApiError> {
        self.send_empty(Method::PUT, &format!("/user/following/{}", seg(login)), None).await
    }

    pub async fn unfollow(&self, login: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("/user/following/{}", seg(login)), None).await
    }

    // ---------- Repositories ----------

    pub async fn repo(&self, owner: &str, repo: &str) -> Result<Repo, ApiError> {
        self.get_json(&repo_api(owner, repo), &[]).await
    }

    pub async fn create_repo(&self, name: &str, description: &str, private: bool, auto_init: bool, gitignore: Option<&str>, license: Option<&str>) -> Result<Repo, ApiError> {
        let mut body = json!({
            "name": name,
            "description": description,
            "private": private,
            "auto_init": auto_init,
        });
        if let Some(g) = gitignore.filter(|s| !s.trim().is_empty()) {
            body["gitignore_template"] = json!(g.trim());
        }
        if let Some(l) = license.filter(|s| !s.trim().is_empty()) {
            body["license_template"] = json!(l.trim());
        }
        self.send_json(Method::POST, "/user/repos", Some(&body)).await
    }

    /// PATCH a repository. Only the provided fields are changed.
    pub async fn update_repo(&self, owner: &str, repo: &str, patch: Value) -> Result<Repo, ApiError> {
        self.send_json(Method::PATCH, &repo_api(owner, repo), Some(&patch)).await
    }

    pub async fn delete_repo(&self, owner: &str, repo: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &repo_api(owner, repo), None).await
    }

    pub async fn fork_repo(&self, owner: &str, repo: &str) -> Result<Repo, ApiError> {
        self.send_json(Method::POST, &format!("{}/forks", repo_api(owner, repo)), Some(&json!({}))).await
    }

    pub async fn star_repo(&self, owner: &str, repo: &str) -> Result<(), ApiError> {
        self.send_empty(Method::PUT, &format!("/user/starred/{}/{}", seg(owner), seg(repo)), None).await
    }

    pub async fn unstar_repo(&self, owner: &str, repo: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("/user/starred/{}/{}", seg(owner), seg(repo)), None).await
    }

    pub async fn is_starred(&self, owner: &str, repo: &str) -> Result<bool, ApiError> {
        let url = format!("{}/user/starred/{}/{}", super::API_BASE, seg(owner), seg(repo));
        match self.get_bytes(&url, None).await {
            Ok(_) => Ok(true),
            Err(e) if e.is_not_found() => Ok(false),
            Err(e) => Err(e),
        }
    }

    /// Returns (subscribed, ignored).
    pub async fn subscription(&self, owner: &str, repo: &str) -> Result<(bool, bool), ApiError> {
        let v: Value = self.get_json(&format!("{}/subscription", repo_api(owner, repo)), &[]).await?;
        Ok((v.get("subscribed").and_then(|b| b.as_bool()).unwrap_or(false), v.get("ignored").and_then(|b| b.as_bool()).unwrap_or(false)))
    }

    pub async fn set_subscription(&self, owner: &str, repo: &str, subscribed: bool, ignored: bool) -> Result<(), ApiError> {
        let body = json!({"subscribed": subscribed, "ignored": ignored});
        self.send_empty(Method::PUT, &format!("{}/subscription", repo_api(owner, repo)), Some(&body)).await
    }

    pub async fn delete_subscription(&self, owner: &str, repo: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/subscription", repo_api(owner, repo)), None).await
    }

    pub async fn set_topics(&self, owner: &str, repo: &str, topics: &[String]) -> Result<Vec<String>, ApiError> {
        let v: Value = self.send_json(Method::PUT, &format!("{}/topics", repo_api(owner, repo)), Some(&json!({ "names": topics }))).await?;
        Ok(v.get("names").and_then(|n| n.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default())
    }

    pub async fn collaborators(&self, owner: &str, repo: &str) -> Result<Vec<Collaborator>, ApiError> {
        self.get_all(&format!("{}/collaborators", repo_api(owner, repo)), &[], 3).await
    }

    pub async fn add_collaborator(&self, owner: &str, repo: &str, username: &str, permission: &str) -> Result<(), ApiError> {
        let body = json!({ "permission": permission });
        self.send_empty(Method::PUT, &format!("{}/collaborators/{}", repo_api(owner, repo), seg(username)), Some(&body)).await
    }

    pub async fn remove_collaborator(&self, owner: &str, repo: &str, username: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/collaborators/{}", repo_api(owner, repo), seg(username)), None).await
    }

    pub async fn transfer_repo(&self, owner: &str, repo: &str, new_owner: &str, new_name: Option<&str>) -> Result<(), ApiError> {
        let mut body = json!({ "new_owner": new_owner });
        if let Some(n) = new_name.filter(|s| !s.trim().is_empty()) {
            body["new_name"] = json!(n.trim());
        }
        self.send_empty(Method::POST, &format!("{}/transfer", repo_api(owner, repo)), Some(&body)).await
    }

    pub async fn archive_repo(&self, owner: &str, repo: &str, archived: bool) -> Result<Repo, ApiError> {
        self.update_repo(owner, repo, json!({ "archived": archived })).await
    }

    // ---------- Branches & tags ----------

    pub async fn branches(&self, owner: &str, repo: &str) -> Result<Vec<Branch>, ApiError> {
        self.get_all(&format!("{}/branches", repo_api(owner, repo)), &[], 3).await
    }

    pub async fn branch(&self, owner: &str, repo: &str, name: &str) -> Result<Branch, ApiError> {
        self.get_json(&format!("{}/branches/{}", repo_api(owner, repo), encode_path(name)), &[]).await
    }

    pub async fn create_branch(&self, owner: &str, repo: &str, name: &str, sha: &str) -> Result<(), ApiError> {
        let body = json!({ "ref": format!("refs/heads/{name}"), "sha": sha });
        self.send_empty(Method::POST, &format!("{}/git/refs", repo_api(owner, repo)), Some(&body)).await
    }

    pub async fn delete_branch(&self, owner: &str, repo: &str, name: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/git/refs/heads/{}", repo_api(owner, repo), encode_path(name)), None).await
    }

    pub async fn rename_branch(&self, owner: &str, repo: &str, old: &str, new: &str) -> Result<Branch, ApiError> {
        let body = json!({ "new_name": new });
        self.send_json(Method::POST, &format!("{}/branches/{}/rename", repo_api(owner, repo), encode_path(old)), Some(&body)).await
    }

    pub async fn tags(&self, owner: &str, repo: &str) -> Result<Vec<Tag>, ApiError> {
        self.get_all(&format!("{}/tags", repo_api(owner, repo)), &[], 3).await
    }

    pub async fn create_tag_ref(&self, owner: &str, repo: &str, name: &str, sha: &str) -> Result<(), ApiError> {
        let body = json!({ "ref": format!("refs/tags/{name}"), "sha": sha });
        self.send_empty(Method::POST, &format!("{}/git/refs", repo_api(owner, repo)), Some(&body)).await
    }

    pub async fn delete_tag_ref(&self, owner: &str, repo: &str, name: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/git/refs/tags/{}", repo_api(owner, repo), encode_path(name)), None).await
    }

    // ---------- Contents ----------

    /// Lists a directory (or returns a single-element vec for a file). An empty repository
    /// (404 "empty") yields an empty list.
    pub async fn contents(&self, owner: &str, repo: &str, path: &str, r#ref: Option<&str>) -> Result<Vec<ContentItem>, ApiError> {
        let url = if path.is_empty() {
            format!("{}/contents", repo_api(owner, repo))
        } else {
            format!("{}/contents/{}", repo_api(owner, repo), encode_path(path))
        };
        let query: Vec<(&str, String)> = r#ref.filter(|r| !r.is_empty()).map(|r| vec![("ref", r.to_string())]).unwrap_or_default();
        let value: Value = match self.get_json(&url, &query).await {
            Ok(v) => v,
            Err(e) if e.is_not_found() => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        if value.is_array() {
            let mut items: Vec<ContentItem> = serde_json::from_value(value).map_err(|e| ApiError::other(format!("Unexpected contents response: {e}")))?;
            items.sort_by(|a, b| b.is_dir().cmp(&a.is_dir()).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
            Ok(items)
        } else if value.is_object() {
            let item: ContentItem = serde_json::from_value(value).map_err(|e| ApiError::other(format!("Unexpected contents response: {e}")))?;
            Ok(vec![item])
        } else {
            Ok(Vec::new())
        }
    }

    pub async fn content_file(&self, owner: &str, repo: &str, path: &str, r#ref: Option<&str>) -> Result<ContentItem, ApiError> {
        let url = format!("{}/contents/{}", repo_api(owner, repo), encode_path(path));
        let query: Vec<(&str, String)> = r#ref.filter(|r| !r.is_empty()).map(|r| vec![("ref", r.to_string())]).unwrap_or_default();
        self.get_json(&url, &query).await
    }

    pub async fn readme(&self, owner: &str, repo: &str, r#ref: Option<&str>) -> Result<Option<ContentItem>, ApiError> {
        let query: Vec<(&str, String)> = r#ref.filter(|r| !r.is_empty()).map(|r| vec![("ref", r.to_string())]).unwrap_or_default();
        self.get_optional_json(&format!("{}/readme", repo_api(owner, repo)), &query).await
    }

    /// Downloads a file's raw bytes through the contents API (works for private repos).
    pub async fn raw_content(&self, owner: &str, repo: &str, path: &str, r#ref: Option<&str>) -> Result<Vec<u8>, ApiError> {
        let base = format!("{}/contents/{}", repo_api(owner, repo), encode_path(path));
        let mut url = format!("{API_BASE}{base}");
        if let Some(r) = r#ref.filter(|r| !r.is_empty()) {
            url.push_str(&format!("?ref={}", seg(r)));
        }
        self.get_bytes(&url, Some("application/vnd.github.raw")).await
    }

    pub async fn put_file(&self, owner: &str, repo: &str, path: &str, message: &str, content: &[u8], sha: Option<&str>, branch: Option<&str>) -> Result<Value, ApiError> {
        let encoded = base64::engine::general_purpose::STANDARD.encode(content);
        let mut body = json!({ "message": message, "content": encoded });
        if let Some(s) = sha {
            body["sha"] = json!(s);
        }
        if let Some(b) = branch.filter(|b| !b.is_empty()) {
            body["branch"] = json!(b);
        }
        let url = format!("{}/contents/{}", repo_api(owner, repo), encode_path(path));
        self.send_json(Method::PUT, &url, Some(&body)).await
    }

    pub async fn delete_file(&self, owner: &str, repo: &str, path: &str, message: &str, sha: &str, branch: Option<&str>) -> Result<(), ApiError> {
        let mut body = json!({ "message": message, "sha": sha });
        if let Some(b) = branch.filter(|b| !b.is_empty()) {
            body["branch"] = json!(b);
        }
        let url = format!("{}/contents/{}", repo_api(owner, repo), encode_path(path));
        self.send_empty(Method::DELETE, &url, Some(&body)).await
    }

    pub async fn tree(&self, owner: &str, repo: &str, tree_ref: &str) -> Result<GitTree, ApiError> {
        self.get_json(&format!("{}/git/trees/{}?recursive=1", repo_api(owner, repo), seg(tree_ref)), &[]).await
    }

    // ---------- Commits & compare ----------

    pub async fn commits(&self, owner: &str, repo: &str, sha: Option<&str>, path: Option<&str>, per_page: u32) -> Result<Page<Commit>, ApiError> {
        let mut q: Vec<(&str, String)> = vec![("per_page", per_page.to_string())];
        if let Some(s) = sha.filter(|s| !s.is_empty()) {
            q.push(("sha", s.to_string()));
        }
        if let Some(p) = path.filter(|p| !p.is_empty()) {
            q.push(("path", p.to_string()));
        }
        self.get_page(&format!("{}/commits", repo_api(owner, repo)), &q).await
    }

    pub async fn commit(&self, owner: &str, repo: &str, sha: &str) -> Result<Commit, ApiError> {
        self.get_json(&format!("{}/commits/{}", repo_api(owner, repo), seg(sha)), &[]).await
    }

    pub async fn compare(&self, owner: &str, repo: &str, base: &str, head: &str) -> Result<CompareResult, ApiError> {
        self.get_json(&format!("{}/compare/{}...{}", repo_api(owner, repo), encode_path(base), encode_path(head)), &[]).await
    }

    pub async fn contributors(&self, owner: &str, repo: &str) -> Result<Vec<User>, ApiError> {
        let url = format!("{API_BASE}{}/contributors", repo_api(owner, repo));
        match self.get_page::<User>(&url, &[("per_page", "100".into())]).await {
            Ok(page) => Ok(page.items),
            // GitHub answers 204 No Content for repositories without contributors.
            Err(e) if e.is_not_found() || e.to_string().contains("204") => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    pub async fn languages(&self, owner: &str, repo: &str) -> Result<HashMap<String, u64>, ApiError> {
        self.get_json(&format!("{}/languages", repo_api(owner, repo)), &[]).await
    }

    /// Creates a repository from a GitHub template repository using the official
    /// `POST /repos/{template_owner}/{template_repo}/generate` endpoint.
    pub async fn generate_repo_from_template(
        &self,
        template_owner: &str,
        template_repo: &str,
        owner: Option<&str>,
        name: &str,
        description: &str,
        private: bool,
        include_all_branches: bool,
    ) -> Result<Repo, ApiError> {
        let template_owner = template_owner.trim();
        let template_repo = template_repo.trim();
        let name = name.trim();
        if template_owner.is_empty() || template_repo.is_empty() {
            return Err(ApiError::other("Choose a template repository first."));
        }
        if name.is_empty() {
            return Err(ApiError::other("Enter a name for the new repository."));
        }
        let body = template_generate_payload(owner, name, description, private, include_all_branches);
        self.send_json(
            Method::POST,
            &format!("{}/generate", repo_api(template_owner, template_repo)),
            Some(&body),
        )
        .await
    }
}

/// Builds the JSON body for GitHub's generate-from-template endpoint.
pub fn template_generate_payload(
    owner: Option<&str>,
    name: &str,
    description: &str,
    private: bool,
    include_all_branches: bool,
) -> Value {
    let mut body = json!({
        "name": name.trim(),
        "description": description.trim(),
        "private": private,
        "include_all_branches": include_all_branches,
    });
    if let Some(owner) = owner.map(str::trim).filter(|o| !o.is_empty()) {
        body["owner"] = json!(owner);
    }
    body
}

#[cfg(test)]
mod template_tests {
    use super::*;

    #[test]
    fn generate_payload_omits_empty_owner() {
        let body = template_generate_payload(None, "  new-repo ", " desc ", true, false);
        assert_eq!(body["name"], "new-repo");
        assert_eq!(body["description"], "desc");
        assert_eq!(body["private"], true);
        assert_eq!(body["include_all_branches"], false);
        assert!(body.get("owner").is_none());
        let body2 = template_generate_payload(Some(" acme "), "new-repo", "", false, true);
        assert_eq!(body2["owner"], "acme");
    }
}

//! Releases, notifications, search, gists, repository administration, organizations,
//! packages and codespaces REST endpoints.

use super::types::*;
use super::{repo_api, seg, ApiError, GitHub};
use reqwest::Method;
use serde_json::{json, Value};

const SEARCH_ACCEPT: &str = "application/vnd.github.text-match+json";

impl GitHub {
    // ---------- Releases ----------

    pub async fn releases(&self, owner: &str, repo: &str) -> Result<Vec<Release>, ApiError> {
        self.get_all(&format!("{}/releases", repo_api(owner, repo)), &[], 3).await
    }

    pub async fn create_release(&self, owner: &str, repo: &str, tag: &str, target: Option<&str>, name: &str, body: &str, draft: bool, prerelease: bool) -> Result<Release, ApiError> {
        let mut payload = json!({
            "tag_name": tag,
            "name": name,
            "body": body,
            "draft": draft,
            "prerelease": prerelease,
        });
        if let Some(t) = target.filter(|t| !t.trim().is_empty()) {
            payload["target_commitish"] = json!(t.trim());
        }
        self.send_json(Method::POST, &format!("{}/releases", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn update_release(&self, owner: &str, repo: &str, release_id: i64, patch: Value) -> Result<Release, ApiError> {
        self.send_json(Method::PATCH, &format!("{}/releases/{}", repo_api(owner, repo), release_id), Some(&patch)).await
    }

    pub async fn delete_release(&self, owner: &str, repo: &str, release_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/releases/{}", repo_api(owner, repo), release_id), None).await
    }

    /// Generates release notes from merged pull requests and commits since the previous tag.
    pub async fn generate_release_notes(&self, owner: &str, repo: &str, tag: &str, target: Option<&str>, previous_tag: Option<&str>) -> Result<GeneratedReleaseNotes, ApiError> {
        let mut payload = json!({ "tag_name": tag });
        if let Some(t) = target.filter(|t| !t.trim().is_empty()) {
            payload["target_commitish"] = json!(t.trim());
        }
        if let Some(p) = previous_tag.filter(|p| !p.trim().is_empty()) {
            payload["previous_tag_name"] = json!(p.trim());
        }
        self.send_json(Method::POST, &format!("{}/releases/generate-notes", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn upload_release_asset(&self, owner: &str, repo: &str, release_id: i64, name: &str, content_type: &str, data: Vec<u8>) -> Result<ReleaseAsset, ApiError> {
        let url = format!("{}/repos/{}/{}/releases/{}/assets?name={}", self.upload_base, seg(owner), seg(repo), release_id, seg(name));
        self.post_upload(&url, content_type, data).await
    }

    pub async fn delete_release_asset(&self, owner: &str, repo: &str, asset_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/releases/assets/{}", repo_api(owner, repo), asset_id), None).await
    }

    /// Downloads a release asset through the API (works for private repositories).
    pub async fn download_release_asset(&self, api_url: &str) -> Result<Vec<u8>, ApiError> {
        self.get_bytes(api_url, Some("application/octet-stream")).await
    }

    // ---------- Notifications ----------

    pub async fn notifications(&self, all: bool, participating: bool) -> Result<Vec<NotificationThread>, ApiError> {
        let mut q: Vec<(&str, String)> = vec![("per_page", "50".to_string())];
        if all {
            q.push(("all", "true".to_string()));
        }
        if participating {
            q.push(("participating", "true".to_string()));
        }
        let mut page = self.get_page(&format!("{}/notifications", ""), &q).await?;
        let mut items = std::mem::take(&mut page.items);
        // Notifications use per_page=50; fetch one more page when available.
        if let Some(next) = page.next_page {
            if next > 1 {
                let mut q2 = q.clone();
                q2.push(("page", next.to_string()));
                if let Ok(more) = self.get_page::<NotificationThread>("/notifications", &q2).await {
                    items.extend(more.items);
                }
            }
        }
        Ok(items)
    }

    pub async fn notification_thread(&self, thread_id: &str) -> Result<NotificationThread, ApiError> {
        self.get_json(&format!("/notifications/threads/{}", seg(thread_id)), &[]).await
    }

    pub async fn mark_thread_read(&self, thread_id: &str) -> Result<(), ApiError> {
        self.send_empty(Method::PATCH, &format!("/notifications/threads/{}", seg(thread_id)), None).await
    }

    pub async fn mark_thread_unread(&self, thread_id: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("/notifications/threads/{}/subscription", seg(thread_id)), None).await?;
        Ok(())
    }

    pub async fn mark_all_notifications_read(&self, last_read_at: Option<&str>) -> Result<(), ApiError> {
        let mut payload = json!({});
        if let Some(ts) = last_read_at {
            payload["last_read_at"] = json!(ts);
        }
        self.send_empty(Method::PUT, "/notifications", Some(&payload)).await
    }

    /// Returns the thread subscription state: (subscribed, ignored).
    pub async fn thread_subscription(&self, thread_id: &str) -> Result<(bool, bool), ApiError> {
        let v: Value = self.get_json(&format!("/notifications/threads/{}/subscription", seg(thread_id)), &[]).await?;
        Ok((v.get("subscribed").and_then(|b| b.as_bool()).unwrap_or(false), v.get("ignored").and_then(|b| b.as_bool()).unwrap_or(false)))
    }

    pub async fn set_thread_subscription(&self, thread_id: &str, ignored: bool) -> Result<(), ApiError> {
        self.send_empty(
            Method::PUT,
            &format!("/notifications/threads/{}/subscription", seg(thread_id)),
            Some(&json!({ "ignored": ignored })),
        )
        .await
    }

    // ---------- Search ----------

    pub async fn search_repos(&self, q: &str, sort: Option<&str>, page: u32) -> Result<(u64, Vec<Repo>), ApiError> {
        let mut query: Vec<(&str, String)> = vec![("q", q.to_string()), ("per_page", "30".to_string()), ("page", page.to_string())];
        if let Some(s) = sort.filter(|s| !s.is_empty()) {
            query.push(("sort", s.to_string()));
            query.push(("order", "desc".to_string()));
        }
        let r: SearchReposResponse = self.get_json("/search/repositories", &query).await?;
        Ok((r.total_count, r.items))
    }

    pub async fn search_issues(&self, q: &str, sort: Option<&str>, page: u32) -> Result<(u64, Vec<Issue>), ApiError> {
        let mut query: Vec<(&str, String)> = vec![("q", q.to_string()), ("per_page", "30".to_string()), ("page", page.to_string())];
        if let Some(s) = sort.filter(|s| !s.is_empty()) {
            query.push(("sort", s.to_string()));
            query.push(("order", "desc".to_string()));
        }
        let r: SearchIssuesResponse = self.get_json("/search/issues", &query).await?;
        Ok((r.total_count, r.items))
    }

    pub async fn search_users(&self, q: &str, page: u32) -> Result<(u64, Vec<User>), ApiError> {
        let query: Vec<(&str, String)> = vec![("q", q.to_string()), ("per_page", "30".to_string()), ("page", page.to_string())];
        let r: SearchUsersResponse = self.get_json("/search/users", &query).await?;
        Ok((r.total_count, r.items))
    }

    pub async fn search_commits(&self, q: &str, page: u32) -> Result<(u64, Vec<Commit>), ApiError> {
        let query: Vec<(&str, String)> = vec![("q", q.to_string()), ("per_page", "30".to_string()), ("page", page.to_string())];
        let r: SearchCommitsResponse = self.get_json("/search/commits", &query).await?;
        Ok((r.total_count, r.items))
    }

    pub async fn search_code(&self, q: &str, page: u32) -> Result<(u64, Vec<CodeSearchItem>), ApiError> {
        let query: Vec<(&str, String)> = vec![("q", q.to_string()), ("per_page", "30".to_string()), ("page", page.to_string())];
        let r: SearchCodeResponse = self.get_json_accept("/search/code", &query, SEARCH_ACCEPT).await?;
        Ok((r.total_count, r.items))
    }

    // ---------- Gists ----------

    pub async fn gists(&self) -> Result<Vec<Gist>, ApiError> {
        self.get_all("/gists", &[], 2).await
    }

    pub async fn gist(&self, id: &str) -> Result<Gist, ApiError> {
        self.get_json(&format!("/gists/{}", seg(id)), &[]).await
    }

    pub async fn create_gist(&self, description: &str, public: bool, files: &[(String, String)]) -> Result<Gist, ApiError> {
        let mut map = serde_json::Map::new();
        for (name, content) in files {
            map.insert(name.clone(), json!({ "content": content }));
        }
        let payload = json!({ "description": description, "public": public, "files": Value::Object(map) });
        self.send_json(Method::POST, "/gists", Some(&payload)).await
    }

    /// Updates a gist. A `None` content removes that file.
    pub async fn update_gist(&self, id: &str, description: Option<&str>, files: &[(String, Option<String>)]) -> Result<Gist, ApiError> {
        let mut map = serde_json::Map::new();
        for (name, content) in files {
            match content {
                Some(c) => {
                    map.insert(name.clone(), json!({ "content": c }));
                }
                None => {
                    map.insert(name.clone(), Value::Null);
                }
            }
        }
        let mut payload = json!({ "files": Value::Object(map) });
        if let Some(d) = description {
            payload["description"] = json!(d);
        }
        self.send_json(Method::PATCH, &format!("/gists/{}", seg(id)), Some(&payload)).await
    }

    pub async fn delete_gist(&self, id: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("/gists/{}", seg(id)), None).await
    }

    pub async fn star_gist(&self, id: &str) -> Result<(), ApiError> {
        self.send_empty(Method::PUT, &format!("/gists/{}/star", seg(id)), None).await
    }

    pub async fn unstar_gist(&self, id: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("/gists/{}/star", seg(id)), None).await
    }

    pub async fn is_gist_starred(&self, id: &str) -> Result<bool, ApiError> {
        let url = format!("{}/gists/{}/star", super::API_BASE, seg(id));
        match self.get_bytes(&url, None).await {
            Ok(_) => Ok(true),
            Err(e) if e.is_not_found() => Ok(false),
            Err(e) => Err(e),
        }
    }

    pub async fn gist_comments(&self, id: &str) -> Result<Vec<GistComment>, ApiError> {
        self.get_all(&format!("/gists/{}/comments", seg(id)), &[], 2).await
    }

    pub async fn create_gist_comment(&self, id: &str, body: &str) -> Result<GistComment, ApiError> {
        self.send_json(Method::POST, &format!("/gists/{}/comments", seg(id)), Some(&json!({ "body": body }))).await
    }

    // ---------- Webhooks ----------

    pub async fn webhooks(&self, owner: &str, repo: &str) -> Result<Vec<Webhook>, ApiError> {
        self.get_all(&format!("{}/hooks", repo_api(owner, repo)), &[], 2).await
    }

    pub async fn create_webhook(&self, owner: &str, repo: &str, url: &str, content_type: &str, secret: Option<&str>, events: &[String], active: bool) -> Result<Webhook, ApiError> {
        let mut config = json!({ "url": url, "content_type": content_type });
        if let Some(s) = secret.filter(|s| !s.is_empty()) {
            config["secret"] = json!(s);
        }
        let payload = json!({ "name": "web", "active": active, "events": events, "config": config });
        self.send_json(Method::POST, &format!("{}/hooks", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn update_webhook(&self, owner: &str, repo: &str, hook_id: i64, patch: Value) -> Result<Webhook, ApiError> {
        self.send_json(Method::PATCH, &format!("{}/hooks/{}", repo_api(owner, repo), hook_id), Some(&patch)).await
    }

    pub async fn delete_webhook(&self, owner: &str, repo: &str, hook_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/hooks/{}", repo_api(owner, repo), hook_id), None).await
    }

    pub async fn ping_webhook(&self, owner: &str, repo: &str, hook_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::POST, &format!("{}/hooks/{}/pings", repo_api(owner, repo), hook_id), None).await
    }

    // ---------- Deploy keys ----------

    pub async fn deploy_keys(&self, owner: &str, repo: &str) -> Result<Vec<DeployKey>, ApiError> {
        self.get_all(&format!("{}/keys", repo_api(owner, repo)), &[], 2).await
    }

    pub async fn add_deploy_key(&self, owner: &str, repo: &str, title: &str, key: &str, read_only: bool) -> Result<DeployKey, ApiError> {
        let payload = json!({ "title": title, "key": key, "read_only": read_only });
        self.send_json(Method::POST, &format!("{}/keys", repo_api(owner, repo)), Some(&payload)).await
    }

    pub async fn delete_deploy_key(&self, owner: &str, repo: &str, key_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/keys/{}", repo_api(owner, repo), key_id), None).await
    }

    // ---------- Actions secrets & variables ----------

    pub async fn actions_secrets(&self, owner: &str, repo: &str) -> Result<Vec<Secret>, ApiError> {
        let v: SecretsResponse = self
            .get_json(&format!("{}/actions/secrets", repo_api(owner, repo)), &[("per_page", "100".into())])
            .await?;
        Ok(v.secrets)
    }

    pub async fn put_actions_secret(&self, owner: &str, repo: &str, name: &str, value: &str) -> Result<(), ApiError> {
        let pk: PublicKey = self.get_json(&format!("{}/actions/secrets/public-key", repo_api(owner, repo)), &[]).await?;
        let encrypted = super::sealed_box::seal(&pk.key, value.as_bytes()).map_err(ApiError::other)?;
        let payload = json!({ "encrypted_value": encrypted, "key_id": pk.key_id });
        self.send_empty(Method::PUT, &format!("{}/actions/secrets/{}", repo_api(owner, repo), seg(name)), Some(&payload)).await
    }

    pub async fn delete_actions_secret(&self, owner: &str, repo: &str, name: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/actions/secrets/{}", repo_api(owner, repo), seg(name)), None).await
    }

    pub async fn actions_variables(&self, owner: &str, repo: &str) -> Result<Vec<Variable>, ApiError> {
        let v: VariablesResponse = self
            .get_json(&format!("{}/actions/variables", repo_api(owner, repo)), &[("per_page", "100".into())])
            .await?;
        Ok(v.variables)
    }

    pub async fn create_actions_variable(&self, owner: &str, repo: &str, name: &str, value: &str) -> Result<(), ApiError> {
        self.send_empty(Method::POST, &format!("{}/actions/variables", repo_api(owner, repo)), Some(&json!({ "name": name, "value": value }))).await
    }

    pub async fn update_actions_variable(&self, owner: &str, repo: &str, name: &str, value: &str) -> Result<(), ApiError> {
        self.send_empty(Method::PATCH, &format!("{}/actions/variables/{}", repo_api(owner, repo), seg(name)), Some(&json!({ "name": name, "value": value }))).await
    }

    pub async fn delete_actions_variable(&self, owner: &str, repo: &str, name: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("{}/actions/variables/{}", repo_api(owner, repo), seg(name)), None).await
    }

    // ---------- Organizations & teams ----------

    pub async fn user_orgs(&self) -> Result<Vec<OrgSimple>, ApiError> {
        self.get_all("/user/orgs", &[], 2).await
    }

    pub async fn org(&self, org: &str) -> Result<OrgSimple, ApiError> {
        self.get_json(&format!("/orgs/{}", seg(org)), &[]).await
    }

    pub async fn org_members(&self, org: &str) -> Result<Vec<User>, ApiError> {
        self.get_all(&format!("/orgs/{}/members", seg(org)), &[], 3).await
    }

    pub async fn org_teams(&self, org: &str) -> Result<Vec<Team>, ApiError> {
        self.get_all(&format!("/orgs/{}/teams", seg(org)), &[], 2).await
    }

    pub async fn create_team(&self, org: &str, name: &str, description: &str, privacy: &str) -> Result<Team, ApiError> {
        let payload = json!({ "name": name, "description": description, "privacy": privacy });
        self.send_json(Method::POST, &format!("/orgs/{}/teams", seg(org)), Some(&payload)).await
    }

    pub async fn delete_team(&self, org: &str, slug: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("/orgs/{}/teams/{}", seg(org), seg(slug)), None).await
    }

    // ---------- Packages ----------

    /// Lists packages across the package types supported by the authenticated user's namespace.
    pub async fn user_packages(&self) -> Result<Vec<Package>, ApiError> {
        let mut out = Vec::new();
        for kind in ["npm", "maven", "rubygems", "nuget", "docker", "container"] {
            let url = format!("{}/user/packages", super::API_BASE);
            match self.get_page::<Package>(&url, &[("package_type", kind.to_string()), ("per_page", "100".into())]).await {
                Ok(page) => out.extend(page.items),
                Err(e) if e.is_not_found() || matches!(e.kind, super::ApiErrorKind::Forbidden) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    pub async fn package_versions(&self, namespace_kind: &str, namespace: &str, package_type: &str, package_name: &str) -> Result<Vec<PackageVersion>, ApiError> {
        let url = format!("/{}/{}/packages/{}/{}/versions", seg(namespace_kind), seg(namespace), seg(package_type), seg(package_name));
        self.get_all(&url, &[], 2).await
    }

    pub async fn delete_package_version(&self, namespace_kind: &str, namespace: &str, package_type: &str, package_name: &str, version_id: i64) -> Result<(), ApiError> {
        let url = format!("/{}/{}/packages/{}/{}/versions/{}", seg(namespace_kind), seg(namespace), seg(package_type), seg(package_name), version_id);
        self.send_empty(Method::DELETE, &url, None).await
    }

    // ---------- Codespaces ----------

    pub async fn codespaces(&self) -> Result<Vec<Codespace>, ApiError> {
        let v: CodespacesResponse = self.get_json("/user/codespaces", &[("per_page", "100".into())]).await?;
        Ok(v.codespaces)
    }

    pub async fn start_codespace(&self, name: &str) -> Result<Codespace, ApiError> {
        self.send_json(Method::POST, &format!("/user/codespaces/{}/start", seg(name)), Some(&json!({}))).await
    }

    pub async fn stop_codespace(&self, name: &str) -> Result<Codespace, ApiError> {
        self.send_json(Method::POST, &format!("/user/codespaces/{}/stop", seg(name)), Some(&json!({}))).await
    }

    pub async fn delete_codespace(&self, name: &str) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &format!("/user/codespaces/{}", seg(name)), None).await
    }
}

//! Cloudflare API v4 HTTP client. Uses only official endpoints under
//! `https://api.cloudflare.com/client/v4` and never logs or returns the API token.

use super::error::{permission_guidance, CloudflareError};
use super::types::*;
use crate::auth::Secret;
use reqwest::header::{HeaderMap, ACCEPT, RETRY_AFTER, USER_AGENT};
use reqwest::{Client, Method, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::fmt;
use std::time::Duration;

pub const API_BASE: &str = "https://api.cloudflare.com/client/v4";
pub const USER_AGENT_VALUE: &str = concat!("Patchwork/", env!("CARGO_PKG_VERSION"));

const ANALYTICS_QUERY: &str = r#"query ZoneHttpAnalytics($zoneTag: string, $since: Date, $until: Date) {
  viewer {
    zones(filter: { zoneTag: $zoneTag }) {
      httpRequests1dGroups(
        limit: 100
        filter: { date_geq: $since, date_leq: $until }
        orderBy: [date_ASC]
      ) {
        dimensions { date }
        sum { requests bytes cachedBytes cachedRequests threats pageViews }
        uniq { uniques }
      }
    }
  }
}"#;

/// Re-exported least-privilege token guidance for setup screens.
pub fn required_permissions() -> Vec<(&'static str, &'static str)> {
    permission_guidance()
}

#[derive(Clone)]
pub struct CloudflareClient {
    http: Client,
    token: Option<Secret>,
    base: String,
}

impl fmt::Debug for CloudflareClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CloudflareClient")
            .field("base", &self.base)
            .field("has_token", &self.has_token())
            .finish()
    }
}

impl CloudflareClient {
    /// Creates a client for a Cloudflare API token. Pass `None` for an unauthenticated
    /// client; calling any endpoint then returns an actionable auth error.
    pub fn new(token: Option<String>) -> Self {
        Self::build(token.map(Secret::new), API_BASE)
    }

    pub fn from_secret(token: Option<Secret>) -> Self {
        Self::build(token, API_BASE)
    }

    /// Creates a client pointed at a different base URL (used by tests and mock servers).
    pub fn with_base(token: Option<String>, base: impl Into<String>) -> Self {
        Self::build(token.map(Secret::new), &base.into())
    }

    fn build(token: Option<Secret>, base: &str) -> Self {
        let http = Client::builder()
            .user_agent(USER_AGENT_VALUE)
            .timeout(Duration::from_secs(45))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| Client::new());
        CloudflareClient {
            http,
            token: token.filter(|t| !t.is_empty()),
            base: base.trim_end_matches('/').to_string(),
        }
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token.map(Secret::new).filter(|t| !t.is_empty());
    }

    pub fn has_token(&self) -> bool {
        self.token.as_ref().map(|t| !t.is_empty()).unwrap_or(false)
    }

    fn api_url(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else {
            format!("{}{}", self.base, if path.starts_with('/') { path.to_string() } else { format!("/{path}") })
        }
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder, CloudflareError> {
        let token = self
            .token
            .as_ref()
            .filter(|t| !t.is_empty())
            .ok_or_else(|| CloudflareError::unauthorized("No Cloudflare account is connected."))?;
        Ok(req
            .bearer_auth(token.expose())
            .header(ACCEPT, "application/json")
            .header(USER_AGENT, USER_AGENT_VALUE))
    }

    async fn send_raw(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<Response, CloudflareError> {
        let mut req = self.apply_auth(self.http.request(method, self.api_url(path)))?;
        if !query.is_empty() {
            req = req.query(query);
        }
        if let Some(body) = body {
            req = req.json(body);
        }
        req.send().await.map_err(map_transport_error)
    }

    async fn request_value(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<(Value, Option<ResultInfo>), CloudflareError> {
        let resp = self.send_raw(method, path, query, body).await?;
        let status = resp.status();
        let retry_after = parse_retry_after(resp.headers());
        let text = resp
            .text()
            .await
            .map_err(|_| CloudflareError::network("Cloudflare returned an unreadable response."))?;
        if !status.is_success() {
            return Err(error_from_body(status, retry_after, &text));
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| CloudflareError::other("Cloudflare returned an unexpected response (not JSON)."))?;
        let success = value.get("success").and_then(Value::as_bool);
        let has_errors = value
            .get("errors")
            .and_then(Value::as_array)
            .map(|errors| !errors.is_empty())
            .unwrap_or(false);
        if success == Some(false) || (success.is_none() && has_errors) {
            return Err(error_from_body(StatusCode::OK, retry_after, &text));
        }
        let result = value.get("result").cloned().unwrap_or(Value::Null);
        let info = value
            .get("result_info")
            .cloned()
            .and_then(|v| serde_json::from_value::<ResultInfo>(v).ok());
        Ok((result, info))
    }

    async fn request_typed<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        query: &[(String, String)],
        body: Option<&Value>,
    ) -> Result<(T, Option<ResultInfo>), CloudflareError> {
        let (value, info) = self.request_value(method, path, query, body).await?;
        let parsed = serde_json::from_value::<T>(value).map_err(|e| {
            CloudflareError::other(format!("Cloudflare returned unexpected data: {e}"))
        })?;
        Ok((parsed, info))
    }

    async fn request_empty(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(), CloudflareError> {
        let resp = self.send_raw(method, path, &[], body).await?;
        let status = resp.status();
        if status.is_success() {
            return Ok(());
        }
        let retry_after = parse_retry_after(resp.headers());
        let text = resp.text().await.unwrap_or_default();
        Err(error_from_body(status, retry_after, &text))
    }

    async fn get_pages<T: DeserializeOwned>(
        &self,
        path: &str,
        base_query: &[(String, String)],
        per_page: u32,
        max_pages: u32,
    ) -> Result<Vec<T>, CloudflareError> {
        let mut out = Vec::new();
        let mut page = 1u32;
        while page <= max_pages.max(1) {
            let mut query = base_query.to_vec();
            query.push(("per_page".to_string(), per_page.to_string()));
            query.push(("page".to_string(), page.to_string()));
            let (items, info): (Vec<T>, Option<ResultInfo>) =
                self.request_typed(Method::GET, path, &query, None).await?;
            let count = items.len();
            out.extend(items);
            if count == 0 {
                break;
            }
            match info {
                Some(info) if info.total_pages > page => page += 1,
                _ => break,
            }
        }
        Ok(out)
    }

    // ---------- Token / accounts ----------

    pub async fn verify_token(&self) -> Result<TokenVerify, CloudflareError> {
        let (verify, _) = self
            .request_typed::<TokenVerify>(Method::GET, "/user/tokens/verify", &[], None)
            .await?;
        Ok(verify)
    }

    pub async fn accounts(&self) -> Result<Vec<CloudflareAccount>, CloudflareError> {
        self.get_pages("/accounts", &[], 50, 5).await
    }

    // ---------- Zones / DNS ----------

    pub async fn zones(
        &self,
        account_id: &str,
        search: Option<&str>,
    ) -> Result<Vec<CloudflareZone>, CloudflareError> {
        let mut base_query = Vec::new();
        let account_id = account_id.trim();
        if !account_id.is_empty() {
            base_query.push(("account.id".to_string(), account_id.to_string()));
        }
        let zones: Vec<CloudflareZone> = self.get_pages("/zones", &base_query, 50, 10).await?;
        let needle = search
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        Ok(match needle {
            Some(needle) => zones
                .into_iter()
                .filter(|zone| {
                    zone.name.to_ascii_lowercase().contains(&needle)
                        || zone.status.to_ascii_lowercase().contains(&needle)
                        || zone.account_name.to_ascii_lowercase().contains(&needle)
                })
                .collect(),
            None => zones,
        })
    }

    pub async fn dns_records(
        &self,
        zone_id: &str,
        search: Option<&str>,
        record_type: Option<&str>,
    ) -> Result<Vec<DnsRecord>, CloudflareError> {
        if zone_id.trim().is_empty() {
            return Err(CloudflareError::validation("Zone ID is required."));
        }
        let path = format!("/zones/{}/dns_records", seg(zone_id));
        let records: Vec<DnsRecord> = self.get_pages(&path, &[], 100, 10).await?;
        let needle = search
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let want_type = record_type
            .map(normalize_record_type)
            .filter(|t| !t.is_empty());
        Ok(records
            .into_iter()
            .filter(|record| {
                let type_ok = want_type
                    .as_deref()
                    .map(|t| record.rtype.eq_ignore_ascii_case(t))
                    .unwrap_or(true);
                let search_ok = needle
                    .as_deref()
                    .map(|needle| {
                        record.name.to_ascii_lowercase().contains(needle)
                            || record.content.to_ascii_lowercase().contains(needle)
                            || record.rtype.to_ascii_lowercase().contains(needle)
                            || record
                                .comment
                                .as_deref()
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .contains(needle)
                    })
                    .unwrap_or(true);
                type_ok && search_ok
            })
            .collect())
    }

    pub async fn create_dns_record(
        &self,
        zone_id: &str,
        input: &DnsRecordInput,
    ) -> Result<DnsRecord, CloudflareError> {
        if zone_id.trim().is_empty() {
            return Err(CloudflareError::validation("Zone ID is required."));
        }
        input.validate().map_err(CloudflareError::validation)?;
        let payload = dns_record_payload(input);
        let path = format!("/zones/{}/dns_records", seg(zone_id));
        let (record, _) = self
            .request_typed::<DnsRecord>(Method::POST, &path, &[], Some(&payload))
            .await?;
        Ok(record)
    }

    pub async fn update_dns_record(
        &self,
        zone_id: &str,
        record_id: &str,
        patch: &DnsRecordPatch,
    ) -> Result<DnsRecord, CloudflareError> {
        if zone_id.trim().is_empty() || record_id.trim().is_empty() {
            return Err(CloudflareError::validation("Zone ID and record ID are required."));
        }
        patch.validate().map_err(CloudflareError::validation)?;
        let payload = dns_patch_payload(patch);
        let path = format!("/zones/{}/dns_records/{}", seg(zone_id), seg(record_id));
        let (record, _) = self
            .request_typed::<DnsRecord>(Method::PATCH, &path, &[], Some(&payload))
            .await?;
        Ok(record)
    }

    pub async fn delete_dns_record(
        &self,
        zone_id: &str,
        record_id: &str,
    ) -> Result<(), CloudflareError> {
        if zone_id.trim().is_empty() || record_id.trim().is_empty() {
            return Err(CloudflareError::validation("Zone ID and record ID are required."));
        }
        let path = format!("/zones/{}/dns_records/{}", seg(zone_id), seg(record_id));
        self.request_empty(Method::DELETE, &path, None).await
    }

    /// Applies DNS deletes, updates and creates in one Cloudflare batch request.
    pub async fn batch_dns_records(
        &self,
        zone_id: &str,
        deletes: &[String],
        patches: &[(String, DnsRecordPatch)],
        puts: &[DnsRecordInput],
    ) -> Result<(), CloudflareError> {
        if zone_id.trim().is_empty() {
            return Err(CloudflareError::validation("Zone ID is required."));
        }
        for (_, patch) in patches {
            patch.validate().map_err(CloudflareError::validation)?;
        }
        for input in puts {
            input.validate().map_err(CloudflareError::validation)?;
        }
        let payload = dns_batch_payload(deletes, patches, puts).map_err(CloudflareError::validation)?;
        let path = format!("/zones/{}/dns_records/batch", seg(zone_id));
        let _ = self.request_value(Method::POST, &path, &[], Some(&payload)).await?;
        Ok(())
    }

    // ---------- Workers ----------

    pub async fn workers(&self, account_id: &str) -> Result<Vec<WorkerScript>, CloudflareError> {
        if account_id.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID is required."));
        }
        let path = format!("/accounts/{}/workers/scripts", seg(account_id));
        self.get_pages(&path, &[], 50, 5).await
    }

    pub async fn worker_details(
        &self,
        account_id: &str,
        script_name: &str,
    ) -> Result<WorkerScript, CloudflareError> {
        let workers = self.workers(account_id).await?;
        workers
            .into_iter()
            .find(|w| w.name.eq_ignore_ascii_case(script_name) || w.id == script_name)
            .ok_or_else(|| {
                CloudflareError::not_found(format!(
                    "Worker \"{script_name}\" was not found in this account."
                ))
            })
    }

    pub async fn worker_deployments(
        &self,
        account_id: &str,
        script_name: &str,
    ) -> Result<Vec<WorkerDeployment>, CloudflareError> {
        if account_id.trim().is_empty() || script_name.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID and Worker name are required."));
        }
        let path = format!(
            "/accounts/{}/workers/scripts/{}/deployments",
            seg(account_id),
            seg(script_name)
        );
        let (value, _) = self.request_value(Method::GET, &path, &[], None).await?;
        parse_worker_deployments_value(value)
    }

    pub async fn delete_worker(&self, account_id: &str, script_name: &str) -> Result<(), CloudflareError> {
        if account_id.trim().is_empty() || script_name.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID and Worker name are required."));
        }
        let path = format!(
            "/accounts/{}/workers/scripts/{}",
            seg(account_id),
            seg(script_name)
        );
        self.request_empty(Method::DELETE, &path, None).await
    }

    pub async fn delete_worker_deployment(
        &self,
        account_id: &str,
        script_name: &str,
        deployment_id: &str,
    ) -> Result<(), CloudflareError> {
        if account_id.trim().is_empty() || script_name.trim().is_empty() || deployment_id.trim().is_empty() {
            return Err(CloudflareError::validation(
                "Account ID, Worker name, and deployment ID are required.",
            ));
        }
        let path = format!(
            "/accounts/{}/workers/scripts/{}/deployments/{}",
            seg(account_id),
            seg(script_name),
            seg(deployment_id)
        );
        self.request_empty(Method::DELETE, &path, None).await
    }

    // ---------- Pages ----------

    pub async fn pages_projects(&self, account_id: &str) -> Result<Vec<PagesProject>, CloudflareError> {
        if account_id.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID is required."));
        }
        let path = format!("/accounts/{}/pages/projects", seg(account_id));
        self.get_pages(&path, &[], 25, 5).await
    }

    pub async fn pages_project(&self, account_id: &str, name: &str) -> Result<PagesProject, CloudflareError> {
        if account_id.trim().is_empty() || name.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID and project name are required."));
        }
        let path = format!(
            "/accounts/{}/pages/projects/{}",
            seg(account_id),
            seg(name)
        );
        let (project, _) = self
            .request_typed::<PagesProject>(Method::GET, &path, &[], None)
            .await?;
        Ok(project)
    }

    pub async fn pages_deployments(
        &self,
        account_id: &str,
        project: &str,
    ) -> Result<Vec<PagesDeployment>, CloudflareError> {
        if account_id.trim().is_empty() || project.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID and project name are required."));
        }
        let path = format!(
            "/accounts/{}/pages/projects/{}/deployments",
            seg(account_id),
            seg(project)
        );
        self.get_pages(&path, &[], 25, 5).await
    }

    pub async fn delete_pages_project(&self, account_id: &str, name: &str) -> Result<(), CloudflareError> {
        if account_id.trim().is_empty() || name.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID and project name are required."));
        }
        let path = format!(
            "/accounts/{}/pages/projects/{}",
            seg(account_id),
            seg(name)
        );
        self.request_empty(Method::DELETE, &path, None).await
    }

    pub async fn retry_pages_deployment(
        &self,
        account_id: &str,
        project: &str,
        deployment_id: &str,
    ) -> Result<PagesDeployment, CloudflareError> {
        if account_id.trim().is_empty() || project.trim().is_empty() || deployment_id.trim().is_empty() {
            return Err(CloudflareError::validation(
                "Account ID, project name, and deployment ID are required.",
            ));
        }
        let path = format!(
            "/accounts/{}/pages/projects/{}/deployments/{}/retries",
            seg(account_id),
            seg(project),
            seg(deployment_id)
        );
        let (deployment, _) = self
            .request_typed::<PagesDeployment>(Method::POST, &path, &[], None)
            .await?;
        Ok(deployment)
    }

    /// Rolls the project's production deployment back to an earlier deployment.
    pub async fn rollback_pages_deployment(
        &self,
        account_id: &str,
        project: &str,
        deployment_id: &str,
    ) -> Result<(), CloudflareError> {
        if account_id.trim().is_empty() || project.trim().is_empty() || deployment_id.trim().is_empty() {
            return Err(CloudflareError::validation(
                "Account ID, project name, and deployment ID are required.",
            ));
        }
        let path = format!(
            "/accounts/{}/pages/projects/{}/deployments/{}/rollback",
            seg(account_id),
            seg(project),
            seg(deployment_id)
        );
        let _ = self.request_value(Method::POST, &path, &[], None).await?;
        Ok(())
    }

    // ---------- Tunnels ----------

    pub async fn tunnels(&self, account_id: &str) -> Result<Vec<CloudflareTunnel>, CloudflareError> {
        if account_id.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID is required."));
        }
        let path = format!("/accounts/{}/cfd_tunnel", seg(account_id));
        let query = vec![("is_deleted".to_string(), "false".to_string())];
        self.get_pages(&path, &query, 50, 5).await
    }

    /// Returns the remote configuration (`config` object with ingress rules) for a tunnel.
    pub async fn tunnel_config(&self, account_id: &str, tunnel_id: &str) -> Result<Value, CloudflareError> {
        if account_id.trim().is_empty() || tunnel_id.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID and tunnel ID are required."));
        }
        let path = format!(
            "/accounts/{}/cfd_tunnel/{}/configurations",
            seg(account_id),
            seg(tunnel_id)
        );
        let (value, _) = self.request_value(Method::GET, &path, &[], None).await?;
        Ok(parse_tunnel_config_value(value))
    }

    pub async fn delete_tunnel(&self, account_id: &str, tunnel_id: &str) -> Result<(), CloudflareError> {
        if account_id.trim().is_empty() || tunnel_id.trim().is_empty() {
            return Err(CloudflareError::validation("Account ID and tunnel ID are required."));
        }
        let path = format!(
            "/accounts/{}/cfd_tunnel/{}",
            seg(account_id),
            seg(tunnel_id)
        );
        self.request_empty(Method::DELETE, &path, None).await
    }

    // ---------- Analytics ----------

    pub async fn zone_http_analytics(
        &self,
        zone_id: &str,
        days: u32,
    ) -> Result<AnalyticsRange, CloudflareError> {
        if zone_id.trim().is_empty() {
            return Err(CloudflareError::validation("Zone ID is required for analytics."));
        }
        let days = days.clamp(1, 100);
        let until = chrono::Utc::now().date_naive();
        let since = until - chrono::Duration::days(days as i64 - 1);
        let variables = json!({
            "zoneTag": zone_id.trim(),
            "since": since.format("%Y-%m-%d").to_string(),
            "until": until.format("%Y-%m-%d").to_string(),
        });
        let body = json!({ "query": ANALYTICS_QUERY, "variables": variables });
        let resp = self.send_raw(Method::POST, "/graphql", &[], Some(&body)).await?;
        let status = resp.status();
        let retry_after = parse_retry_after(resp.headers());
        let text = resp
            .text()
            .await
            .map_err(|_| CloudflareError::network("Cloudflare returned an unreadable response."))?;
        if !status.is_success() {
            return Err(error_from_body(status, retry_after, &text));
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| CloudflareError::other("Cloudflare returned an unexpected analytics response."))?;
        if let Some(errors) = value.get("errors").and_then(Value::as_array) {
            if !errors.is_empty() {
                return Err(graphql_error(errors));
            }
        }
        parse_analytics_response(&value, days)
    }
}

// ---------- Pure helpers (also covered by unit tests) ----------

fn seg(value: &str) -> String {
    urlencoding::encode(value.trim()).into_owned()
}

fn map_transport_error(err: reqwest::Error) -> CloudflareError {
    if err.is_timeout() {
        CloudflareError::network("Cloudflare request timed out.")
    } else {
        CloudflareError::network("Could not reach Cloudflare.")
    }
}

fn parse_retry_after(headers: &HeaderMap) -> Option<u64> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(seconds);
    }
    chrono::DateTime::parse_from_rfc2822(value)
        .ok()
        .map(|dt| (dt.timestamp() - chrono::Utc::now().timestamp()).max(0) as u64)
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars).collect();
    out.push('…');
    out
}

fn default_error_detail(status: StatusCode) -> String {
    if status == StatusCode::OK {
        "Cloudflare reported an API error without details.".to_string()
    } else {
        format!("Cloudflare returned HTTP {}.", status.as_u16())
    }
}

fn error_from_body(status: StatusCode, retry_after: Option<u64>, body: &str) -> CloudflareError {
    let json = serde_json::from_str::<Value>(body).ok();
    let mut codes: Vec<u64> = Vec::new();
    let mut messages: Vec<String> = Vec::new();
    if let Some(errors) = json.as_ref().and_then(|v| v.get("errors")).and_then(Value::as_array) {
        for error in errors {
            let code = error
                .get("code")
                .and_then(|c| c.as_u64().or_else(|| c.as_str().and_then(|s| s.trim().parse().ok())));
            if let Some(code) = code {
                codes.push(code);
            }
            if let Some(message) = error
                .get("message")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|m| !m.is_empty())
            {
                messages.push(message.to_string());
            }
        }
    }
    if messages.is_empty() {
        if let Some(message) = json
            .as_ref()
            .and_then(|v| v.get("message").or_else(|| v.get("error")))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|m| !m.is_empty())
        {
            messages.push(message.to_string());
        }
    }
    if messages.is_empty() && !body.trim().is_empty() && !body.trim_start().starts_with('<') {
        messages.push(truncate(body.trim(), 300));
    }
    let code = codes.first().copied();
    let detail = if messages.is_empty() {
        default_error_detail(status)
    } else {
        messages.join("; ")
    };
    let lower = detail.to_ascii_lowercase();
    // 1000/9103/9106/9109 identify an invalid or missing token. Code 10000 is generic
    // "Authentication error"; Cloudflare also uses it with HTTP 403 when a valid token lacks
    // permission, so keep 403 responses as Forbidden unless the body names a bad token.
    let auth_code = matches!(code, Some(1000 | 9103 | 9106 | 9109))
        || (code == Some(10000) && status != StatusCode::FORBIDDEN);
    let auth_message = lower.contains("invalid api token")
        || lower.contains("invalid access token")
        || lower.contains("missing x-auth-key");
    let permission = lower.contains("permission")
        || lower.contains("not authorized")
        || lower.contains("forbidden")
        || lower.contains("access denied");
    if status == StatusCode::TOO_MANY_REQUESTS {
        return CloudflareError::rate_limited(retry_after, detail);
    }
    if status.is_server_error() {
        return CloudflareError::server(status.as_u16(), detail);
    }
    if status == StatusCode::UNAUTHORIZED || auth_code || auth_message {
        return CloudflareError::unauthorized(detail);
    }
    if status == StatusCode::FORBIDDEN {
        return CloudflareError::forbidden(detail);
    }
    if status == StatusCode::NOT_FOUND {
        return CloudflareError::not_found(detail);
    }
    if status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY {
        if permission {
            return CloudflareError::forbidden(detail);
        }
        return CloudflareError::validation(detail);
    }
    if permission {
        return CloudflareError::forbidden(detail);
    }
    if lower.contains("not found") {
        return CloudflareError::not_found(detail);
    }
    CloudflareError::api(code, detail)
}

fn graphql_error(errors: &[Value]) -> CloudflareError {
    let messages: Vec<String> = errors
        .iter()
        .filter_map(|e| e.get("message").and_then(Value::as_str).map(str::trim))
        .filter(|m| !m.is_empty())
        .map(|m| m.to_string())
        .collect();
    let detail = if messages.is_empty() {
        "Cloudflare GraphQL request failed.".to_string()
    } else {
        messages.join("; ")
    };
    let lower = detail.to_ascii_lowercase();
    if lower.contains("invalid api token")
        || lower.contains("invalid access token")
        || lower.contains("authentication")
    {
        CloudflareError::unauthorized(detail)
    } else if lower.contains("not authorized")
        || lower.contains("not have permission")
        || lower.contains("forbidden")
        || lower.contains("permission")
        || lower.contains("not entitled")
    {
        CloudflareError::forbidden(detail)
    } else if lower.contains("not found") {
        CloudflareError::not_found(detail)
    } else {
        CloudflareError::api(None, detail)
    }
}

fn dns_record_payload(input: &DnsRecordInput) -> Value {
    let rtype = normalize_record_type(&input.rtype);
    let mut payload = json!({
        "type": rtype,
        "name": input.name.trim(),
        "content": input.content.trim(),
        "ttl": input.ttl,
        "proxied": if proxiable_type(&rtype) { input.proxied } else { false },
    });
    if matches!(rtype.as_str(), "MX" | "SRV") {
        if let Some(priority) = input.priority {
            payload["priority"] = json!(priority);
        }
    }
    if let Some(comment) = input.comment.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        payload["comment"] = json!(comment);
    }
    payload
}

fn dns_batch_payload(
    deletes: &[String],
    patches: &[(String, DnsRecordPatch)],
    puts: &[DnsRecordInput],
) -> Result<Value, String> {
    let delete_values: Vec<Value> = deletes
        .iter()
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
        .map(|id| json!({ "id": id }))
        .collect();
    let mut patch_values = Vec::new();
    for (id, patch) in patches {
        if id.trim().is_empty() {
            return Err("DNS record ID is required for a batch update.".into());
        }
        let mut value = dns_patch_payload(patch);
        if let Some(map) = value.as_object_mut() {
            map.insert("id".into(), json!(id.trim()));
        }
        patch_values.push(value);
    }
    let put_values: Vec<Value> = puts.iter().map(dns_record_payload).collect();
    if delete_values.is_empty() && patch_values.is_empty() && put_values.is_empty() {
        return Err("No DNS record changes were provided.".into());
    }
    Ok(json!({
        "deletes": delete_values,
        "patches": patch_values,
        "puts": put_values,
    }))
}

fn dns_patch_payload(patch: &DnsRecordPatch) -> Value {
    let mut map = serde_json::Map::new();
    if let Some(name) = &patch.name {
        map.insert("name".into(), json!(name.trim()));
    }
    if let Some(rtype) = &patch.rtype {
        let normalized = normalize_record_type(rtype);
        map.insert("type".into(), json!(normalized));
        if !proxiable_type(&normalized) && patch.proxied.is_none() {
            map.insert("proxied".into(), json!(false));
        }
    }
    if let Some(content) = &patch.content {
        map.insert("content".into(), json!(content.trim()));
    }
    if let Some(ttl) = patch.ttl {
        map.insert("ttl".into(), json!(ttl));
    }
    if let Some(proxied) = patch.proxied {
        map.insert("proxied".into(), json!(proxied));
    }
    if let Some(priority) = patch.priority {
        map.insert("priority".into(), json!(priority));
    }
    if let Some(comment) = &patch.comment {
        map.insert("comment".into(), json!(comment.trim()));
    }
    Value::Object(map)
}

fn parse_worker_deployments_value(value: Value) -> Result<Vec<WorkerDeployment>, CloudflareError> {
    let deployments = match &value {
        Value::Array(_) => value,
        Value::Object(map) => map.get("deployments").cloned().unwrap_or_else(|| json!([])),
        _ => json!([]),
    };
    serde_json::from_value::<Vec<WorkerDeployment>>(deployments).map_err(|e| {
        CloudflareError::other(format!("Cloudflare returned unexpected deployment data: {e}"))
    })
}

fn parse_tunnel_config_value(value: Value) -> Value {
    match &value {
        Value::Object(map) => match map.get("config") {
            Some(config) if !config.is_null() => config.clone(),
            _ => value,
        },
        _ => value,
    }
}

fn json_u64(value: &Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64))
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
        .unwrap_or(0)
}

fn parse_analytics_response(value: &Value, days: u32) -> Result<AnalyticsRange, CloudflareError> {
    let zones = value
        .pointer("/data/viewer/zones")
        .and_then(Value::as_array)
        .ok_or_else(|| CloudflareError::other("Cloudflare returned analytics data in an unexpected format."))?;
    let zone = zones
        .first()
        .ok_or_else(|| CloudflareError::not_found("The zone was not found or is not accessible with this token."))?;
    let groups = match zone.get("httpRequests1dGroups") {
        Some(Value::Array(groups)) => groups,
        Some(Value::Null) | None => {
            return Err(CloudflareError::api(
                None,
                "Daily HTTP analytics are not available for this zone on its current Cloudflare plan.",
            ))
        }
        _ => {
            return Err(CloudflareError::other(
                "Cloudflare returned analytics data in an unexpected format.",
            ))
        }
    };
    let mut points = Vec::with_capacity(groups.len());
    for group in groups {
        let date = group
            .pointer("/dimensions/date")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if date.is_empty() {
            continue;
        }
        let sum = group.get("sum");
        let sum_u64 = |key: &str| sum.and_then(|s| s.get(key)).map(json_u64).unwrap_or(0);
        points.push(AnalyticsPoint {
            date,
            requests: sum_u64("requests"),
            bytes: sum_u64("bytes"),
            cached_requests: sum_u64("cachedRequests"),
            cached_bytes: sum_u64("cachedBytes"),
            threats: sum_u64("threats"),
            page_views: sum_u64("pageViews"),
            uniques: group.pointer("/uniq/uniques").map(json_u64).unwrap_or(0),
        });
    }
    Ok(AnalyticsRange::from_points(days, points))
}

#[cfg(test)]
mod tests {
    use super::super::error::CloudflareErrorKind;
    use super::*;
    use std::sync::{Arc, Mutex};

    async fn spawn_mock(responses: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock listener");
        let addr = listener.local_addr().expect("mock address");
        let captured = Arc::new(Mutex::new(Vec::new()));
        let cap = captured.clone();
        tokio::spawn(async move {
            for (status, body) in responses {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = vec![0u8; 8192];
                let mut read = Vec::new();
                loop {
                    match socket.read(&mut buf).await {
                        Ok(0) => break,
                        Ok(n) => {
                            read.extend_from_slice(&buf[..n]);
                            if read.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                let header_end = read
                    .windows(4)
                    .position(|w| w == b"\r\n\r\n")
                    .map(|p| p + 4)
                    .unwrap_or(read.len());
                let headers = String::from_utf8_lossy(&read[..header_end]).to_string();
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        if key.eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                while read.len() < header_end + content_length {
                    match socket.read(&mut buf).await {
                        Ok(0) => break,
                        Ok(n) => read.extend_from_slice(&buf[..n]),
                        Err(_) => break,
                    }
                }
                cap.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(String::from_utf8_lossy(&read).to_string());
                let reason = match status {
                    200 => "OK",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    403 => "Forbidden",
                    404 => "Not Found",
                    429 => "Too Many Requests",
                    _ => "Error",
                };
                let response = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        (format!("http://{addr}"), captured)
    }

    #[tokio::test]
    async fn verify_token_sends_bearer_and_parses_result() {
        let body = json!({
            "success": true,
            "errors": [],
            "messages": [],
            "result": { "id": "tok-1", "status": "active", "expires_on": null }
        })
        .to_string();
        let (base, captured) = spawn_mock(vec![(200, body)]).await;
        let client = CloudflareClient::with_base(Some("cf-secret-token".into()), base);
        let verify = client.verify_token().await.expect("verify token");
        assert_eq!(verify.id, "tok-1");
        assert!(verify.is_active());
        let captured = captured.lock().unwrap_or_else(|e| e.into_inner());
        assert!(captured[0].starts_with("GET /user/tokens/verify "), "{}", captured[0]);
        assert!(captured[0].to_ascii_lowercase().contains("authorization: bearer cf-secret-token"));
    }

    #[tokio::test]
    async fn dns_records_paginate_and_filter() {
        let page1 = json!({
            "success": true,
            "errors": [],
            "result": [{
                "id": "rec-1", "zone_id": "zone-1", "zone_name": "example.com",
                "name": "www.example.com", "type": "A", "content": "203.0.113.10",
                "ttl": 1, "proxied": true, "proxiable": true, "priority": null,
                "comment": "web", "tags": []
            }],
            "result_info": { "page": 1, "per_page": 100, "count": 1, "total_count": 2, "total_pages": 2 }
        })
        .to_string();
        let page2 = json!({
            "success": true,
            "errors": [],
            "result": [{
                "id": "rec-2", "zone_id": "zone-1", "zone_name": "example.com",
                "name": "mail.example.com", "type": "MX", "content": "mx.example.com",
                "ttl": 300, "proxied": false, "proxiable": false, "priority": 10
            }],
            "result_info": { "page": 2, "per_page": 100, "count": 1, "total_count": 2, "total_pages": 2 }
        })
        .to_string();
        let (base, captured) = spawn_mock(vec![(200, page1), (200, page2)]).await;
        let client = CloudflareClient::with_base(Some("token".into()), base);
        let records = client
            .dns_records("zone 1", Some("example"), Some("a"))
            .await
            .expect("dns records");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].name, "www.example.com");
        let captured = captured.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(captured.len(), 2);
        assert!(captured[0].starts_with("GET /zones/zone%201/dns_records?"), "{}", captured[0]);
        assert!(captured[0].contains("page=1"));
        assert!(captured[1].contains("page=2"));
    }

    #[tokio::test]
    async fn maps_forbidden_and_unauthorized_errors_without_leaking_token() {
        let invalid = json!({
            "success": false,
            "errors": [{ "code": 9109, "message": "Invalid access token" }]
        })
        .to_string();
        let (base, _captured) = spawn_mock(vec![(403, invalid)]).await;
        let client = CloudflareClient::with_base(Some("super-secret-token".into()), base);
        let err = client.accounts().await.expect_err("auth error");
        assert!(err.is_auth_error(), "{err:?}");
        assert!(!err.is_forbidden());
        assert!(!format!("{err:?} {err}").contains("super-secret-token"));
        assert!(err.permission_hint().is_some());

        let denied = json!({
            "success": false,
            "errors": [{ "code": 10000, "message": "Unauthorized to access requested resource" }]
        })
        .to_string();
        let (base, _captured) = spawn_mock(vec![(403, denied)]).await;
        let client = CloudflareClient::with_base(Some("token".into()), base);
        let err = client.tunnels("acc").await.expect_err("forbidden");
        assert!(err.is_forbidden(), "{err:?}");
        assert!(err.permission_hint().unwrap().contains("permission"));

        let client = CloudflareClient::with_base(Some("super-secret-token".into()), "http://127.0.0.1:1");
        let debug = format!("{client:?}");
        assert!(!debug.contains("super-secret-token"));
        assert!(debug.contains("has_token: true"));
    }

    #[tokio::test]
    async fn zone_analytics_posts_graphql_and_totals_points() {
        let body = json!({
            "data": { "viewer": { "zones": [{
                "httpRequests1dGroups": [
                    {
                        "dimensions": { "date": "2026-01-01" },
                        "sum": { "requests": 100, "bytes": 2048, "cachedRequests": 40, "cachedBytes": 512, "threats": 1, "pageViews": 10 },
                        "uniq": { "uniques": 5 }
                    },
                    {
                        "dimensions": { "date": "2026-01-02" },
                        "sum": { "requests": 50, "bytes": 1024, "cachedRequests": 25, "cachedBytes": 256, "threats": 0, "pageViews": 4 },
                        "uniq": { "uniques": 3 }
                    }
                ]
            }] } }
        })
        .to_string();
        let (base, captured) = spawn_mock(vec![(200, body)]).await;
        let client = CloudflareClient::with_base(Some("cf-token".into()), base);
        let analytics = client.zone_http_analytics("zone-1", 7).await.expect("analytics");
        assert_eq!(analytics.days, 7);
        assert_eq!(analytics.points.len(), 2);
        assert_eq!(analytics.total_requests, 150);
        assert_eq!(analytics.total_bytes, 3072);
        assert_eq!(analytics.cached_requests, 65);
        assert_eq!(analytics.total_threats, 1);
        assert!((analytics.cache_hit_percent() - 43.333).abs() < 0.01);
        let captured = captured.lock().unwrap_or_else(|e| e.into_inner());
        assert!(captured[0].starts_with("POST /graphql "), "{}", captured[0]);
        assert!(captured[0].contains("httpRequests1dGroups"));
        assert!(captured[0].contains("zone-1"));
        assert!(captured[0].to_ascii_lowercase().contains("authorization: bearer cf-token"));
        let body = captured[0].split("\r\n\r\n").nth(1).unwrap_or("");
        assert!(!body.contains("cf-token"), "token must never be placed in a request body");
    }

    #[test]
    fn error_mapping_classification() {
        let e = error_from_body(
            StatusCode::UNAUTHORIZED,
            None,
            r#"{"success":false,"errors":[{"code":1000,"message":"Invalid API Token"}]}"#,
        );
        assert_eq!(e.kind, CloudflareErrorKind::Unauthorized);
        assert!(e.is_auth_error());

        let e = error_from_body(
            StatusCode::FORBIDDEN,
            None,
            r#"{"success":false,"errors":[{"code":9109,"message":"Invalid access token"}]}"#,
        );
        assert_eq!(e.kind, CloudflareErrorKind::Unauthorized);

        let e = error_from_body(
            StatusCode::FORBIDDEN,
            None,
            r#"{"success":false,"errors":[{"code":10000,"message":"Authentication error"}]}"#,
        );
        assert_eq!(e.kind, CloudflareErrorKind::Forbidden);
        assert!(e.permission_hint().is_some());

        let e = error_from_body(
            StatusCode::FORBIDDEN,
            None,
            r#"{"success":false,"errors":[{"code":10000,"message":"Unauthorized to access requested resource"}]}"#,
        );
        assert_eq!(e.kind, CloudflareErrorKind::Forbidden);
        assert!(e.permission_hint().is_some());

        let e = error_from_body(
            StatusCode::TOO_MANY_REQUESTS,
            Some(30),
            r#"{"success":false,"errors":[{"code":10000,"message":"Rate limit"}]}"#,
        );
        assert!(e.is_rate_limited());
        assert!(e.user_message().contains("30 seconds"));

        let e = error_from_body(
            StatusCode::BAD_REQUEST,
            None,
            r#"{"success":false,"errors":[{"code":1004,"message":"DNS Validation Error"}]}"#,
        );
        assert!(e.is_validation());
        assert!(e.user_message().contains("DNS Validation Error"));

        let e = error_from_body(
            StatusCode::NOT_FOUND,
            None,
            r#"{"success":false,"errors":[{"code":7003,"message":"Could not route"}]}"#,
        );
        assert!(e.is_not_found());

        let e = error_from_body(StatusCode::INTERNAL_SERVER_ERROR, None, "<html>oops</html>");
        assert!(matches!(e.kind, CloudflareErrorKind::Server(500)));
        assert!(e.user_message().contains("500"));

        let e = error_from_body(
            StatusCode::OK,
            None,
            r#"{"success":false,"errors":[{"code":81044,"message":"Record already exists."}]}"#,
        );
        assert!(matches!(e.kind, CloudflareErrorKind::Api { code: Some(81044), .. }));
        assert!(e.user_message().contains("Record already exists."));
    }

    #[test]
    fn graphql_errors_are_clear() {
        let e = graphql_error(&[json!({"message": "invalid api token"})]);
        assert!(e.is_auth_error());
        let e = graphql_error(&[json!({"message": "not authorized for zone"})]);
        assert!(e.is_forbidden());
        let e = graphql_error(&[json!({"message": "dataset not found"})]);
        assert!(e.is_not_found());
        let e = graphql_error(&[json!({"message": "zone does not have access to this dataset"})]);
        assert!(matches!(e.kind, CloudflareErrorKind::Api { .. }));
        assert!(e.user_message().contains("dataset"));
    }

    #[test]
    fn analytics_parser_handles_missing_zone_and_dataset() {
        let missing = json!({ "data": { "viewer": { "zones": [] } } });
        assert!(parse_analytics_response(&missing, 7).unwrap_err().is_not_found());

        let no_dataset = json!({ "data": { "viewer": { "zones": [{ "httpRequests1dGroups": null }] } } });
        let err = parse_analytics_response(&no_dataset, 7).unwrap_err();
        assert!(matches!(err.kind, CloudflareErrorKind::Api { .. }));
        assert!(err.user_message().contains("not available"));

        let empty = json!({ "data": { "viewer": { "zones": [{ "httpRequests1dGroups": [] }] } } });
        let range = parse_analytics_response(&empty, 14).expect("empty range");
        assert_eq!(range.days, 14);
        assert_eq!(range.total_requests, 0);
        assert_eq!(range.cache_hit_percent(), 0.0);
    }

    #[test]
    fn dns_payloads_normalize_and_respect_proxy_rules() {
        let input = DnsRecordInput::new(" www ", "a", " 203.0.113.10 ")
            .with_ttl(300)
            .with_proxied(true)
            .with_comment(" hello ");
        let payload = dns_record_payload(&input);
        assert_eq!(payload["type"], "A");
        assert_eq!(payload["name"], "www");
        assert_eq!(payload["content"], "203.0.113.10");
        assert_eq!(payload["ttl"], 300);
        assert_eq!(payload["proxied"], true);
        assert_eq!(payload["comment"], "hello");

        let txt = DnsRecordInput::new("txt", "TXT", "hello").with_proxied(true);
        let payload = dns_record_payload(&txt);
        assert_eq!(payload["proxied"], false);

        let mx = DnsRecordInput::new("@", "MX", "mail.example.com").with_priority(10);
        let payload = dns_record_payload(&mx);
        assert_eq!(payload["priority"], 10);

        let patch = DnsRecordPatch {
            rtype: Some("TXT".into()),
            content: Some("new".into()),
            ..Default::default()
        };
        let payload = dns_patch_payload(&patch);
        assert_eq!(payload["type"], "TXT");
        assert_eq!(payload["proxied"], false);
        assert!(payload.get("ttl").is_none());
    }

    #[test]
    fn worker_deployments_and_tunnel_config_parsers() {
        let deployments = parse_worker_deployments_value(json!({
            "deployments": [{
                "id": "dep-1",
                "created_on": "2026-01-01T00:00:00Z",
                "source": "api",
                "strategy": "percentage",
                "author_email": "dev@example.com"
            }]
        }))
        .expect("deployments");
        assert_eq!(deployments.len(), 1);
        assert_eq!(deployments[0].strategy, "percentage");

        let array_form = parse_worker_deployments_value(json!([])).expect("array form");
        assert!(array_form.is_empty());

        let config = parse_tunnel_config_value(json!({
            "account_id": "acc",
            "config": { "ingress": [{ "hostname": "app.example.com", "service": "http://localhost:3000" }] }
        }));
        assert!(config.get("ingress").is_some());

        let missing_config = parse_tunnel_config_value(json!({ "account_id": "acc", "source": "local" }));
        assert_eq!(missing_config["source"], "local");
    }

    #[test]
    fn dns_batch_payload_builds_deletes_patches_and_puts() {
        let deletes = vec!["rec-del".to_string(), "rec-del-2".to_string()];
        let patches = vec![(
            "rec-patch".to_string(),
            DnsRecordPatch { proxied: Some(true), ttl: Some(1), ..DnsRecordPatch::default() },
        )];
        let puts = vec![DnsRecordInput::new("www", "CNAME", "example.com").with_ttl(300)];
        let payload = dns_batch_payload(&deletes, &patches, &puts).expect("batch payload");
        assert_eq!(payload["deletes"][0]["id"], "rec-del");
        assert_eq!(payload["deletes"][1]["id"], "rec-del-2");
        assert_eq!(payload["patches"][0]["id"], "rec-patch");
        assert_eq!(payload["patches"][0]["proxied"], true);
        assert_eq!(payload["patches"][0]["ttl"], 1);
        assert_eq!(payload["puts"][0]["name"], "www");
        assert_eq!(payload["puts"][0]["type"], "CNAME");
        assert_eq!(payload["puts"][0]["ttl"], 300);
        assert!(dns_batch_payload(&[], &[], &[]).unwrap_err().contains("No DNS record changes"));
        let bad_patch = vec![(" ".to_string(), DnsRecordPatch { ttl: Some(300), ..DnsRecordPatch::default() })];
        assert!(dns_batch_payload(&[], &bad_patch, &[]).unwrap_err().contains("record ID"));
    }

    #[test]
    fn token_permission_guidance_is_exposed() {
        let permissions = required_permissions();
        assert!(permissions.iter().any(|(name, _)| *name == "DNS: Edit"));
    }
}

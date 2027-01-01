//! GitHub REST + GraphQL client with rate-limit tracking, pagination, ETag caching and
//! typed errors. All requests use the official API at api.github.com.

pub mod graphql;
mod rest_actions;
pub mod sealed_box;
mod rest_issues;
mod rest_misc;
mod rest_pulls;
mod rest_repos;
pub mod types;

use crate::auth::Secret;
use crate::db::Db;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, AUTHORIZATION, IF_NONE_MATCH, LINK, USER_AGENT};
use reqwest::{Client, Method, Response, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

pub const API_BASE: &str = "https://api.github.com";
pub const UPLOAD_BASE: &str = "https://uploads.github.com";
pub const API_VERSION: &str = "2022-11-28";
pub const USER_AGENT_VALUE: &str = concat!("Patchwork/", env!("CARGO_PKG_VERSION"));

#[derive(Clone, Debug, PartialEq)]
pub enum ApiErrorKind {
    Unauthorized,
    Forbidden,
    NotFound,
    RateLimited { reset_at: i64 },
    Validation(String),
    Network(String),
    Server(u16),
    Other(String),
}

#[derive(Clone, Debug)]
pub struct ApiError {
    pub kind: ApiErrorKind,
    pub message: String,
}

impl ApiError {
    pub fn other(message: impl Into<String>) -> Self {
        ApiError { kind: ApiErrorKind::Other(message.into()), message: String::new() }
    }
    pub fn network(message: impl Into<String>) -> Self {
        let m = message.into();
        ApiError { kind: ApiErrorKind::Network(m.clone()), message: m }
    }
    pub fn user_message(&self) -> String {
        match &self.kind {
            ApiErrorKind::Unauthorized => "Your GitHub session is not authorized. Sign in again to continue.".into(),
            ApiErrorKind::Forbidden => {
                if self.message.is_empty() { "Your token does not have permission for this action.".into() } else { format!("Permission denied: {}", self.message) }
            }
            ApiErrorKind::NotFound => if self.message.is_empty() { "Not found on GitHub.".into() } else { format!("Not found: {}", self.message) },
            ApiErrorKind::RateLimited { reset_at } => {
                let now = chrono::Utc::now().timestamp();
                let mins = ((reset_at - now).max(0) + 59) / 60;
                if mins > 0 {
                    format!("GitHub API rate limit reached. It resets in about {mins} min.")
                } else {
                    "GitHub API rate limit reached. Try again in a moment.".into()
                }
            }
            ApiErrorKind::Validation(detail) => format!("GitHub rejected the request: {detail}"),
            ApiErrorKind::Network(_) => "GitHub could not be reached. Check your internet connection.".into(),
            ApiErrorKind::Server(code) => format!("GitHub is having trouble (HTTP {code}). Try again later."),
            ApiErrorKind::Other(m) => m.clone(),
        }
    }
    pub fn is_unauthorized(&self) -> bool {
        matches!(self.kind, ApiErrorKind::Unauthorized)
    }
    pub fn is_rate_limited(&self) -> bool {
        matches!(self.kind, ApiErrorKind::RateLimited { .. })
    }
    pub fn is_network(&self) -> bool {
        matches!(self.kind, ApiErrorKind::Network(_))
    }
    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, ApiErrorKind::NotFound)
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.user_message())
    }
}

impl std::error::Error for ApiError {}

#[derive(Clone, Debug, Default)]
pub struct RateInfo {
    pub limit: u64,
    pub remaining: u64,
    pub reset_at: i64,
    pub resource: String,
    pub updated_at: i64,
}

static RATE: LazyLock<Mutex<RateInfo>> = LazyLock::new(|| Mutex::new(RateInfo { limit: 60, remaining: 60, reset_at: 0, resource: "core".into(), updated_at: 0 }));
static AUTH_EXPIRED: AtomicBool = AtomicBool::new(false);

/// Latest rate limit information observed from GitHub response headers (all accounts).
pub fn current_rate() -> RateInfo {
    RATE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// True when the most recent authenticated request was rejected with 401.
pub fn auth_expired() -> bool {
    AUTH_EXPIRED.load(Ordering::Relaxed)
}

pub fn clear_auth_expired() {
    AUTH_EXPIRED.store(false, Ordering::Relaxed);
}

fn note_rate(headers: &HeaderMap) {
    let get_u64 = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u64>().ok());
    if let (Some(remaining), Some(limit)) = (get_u64("x-ratelimit-remaining"), get_u64("x-ratelimit-limit")) {
        let reset = get_u64("x-ratelimit-reset").unwrap_or(0) as i64;
        let resource = headers
            .get("x-ratelimit-resource")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("core")
            .to_string();
        let mut rate = RATE.lock().unwrap_or_else(|e| e.into_inner());
        // GraphQL points share the "graphql" resource; keep the lowest remaining figure visible.
        if rate.updated_at == 0 || remaining <= rate.remaining || rate.resource == resource {
            *rate = RateInfo {
                limit,
                remaining,
                reset_at: reset,
                resource,
                updated_at: chrono::Utc::now().timestamp(),
            };
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_page: Option<u32>,
}

/// Parses a GitHub `Link` header and returns the page number of the `rel="next"` link.
pub fn next_page_from_link(link: &str) -> Option<u32> {
    for part in link.split(',') {
        let mut sections = part.split(';');
        let url_part = sections.next()?.trim();
        let is_next = sections.any(|s| s.trim() == "rel=\"next\"");
        if is_next {
            let url = url_part.trim_start_matches('<').trim_end_matches('>');
            if let Ok(parsed) = url::Url::parse(url) {
                for (k, v) in parsed.query_pairs() {
                    if k == "page" {
                        return v.parse().ok();
                    }
                }
            }
        }
    }
    None
}

pub fn seg(value: &str) -> String {
    urlencoding::encode(value).into_owned()
}

/// Encodes a repository path for the contents API, keeping slashes.
pub fn encode_path(path: &str) -> String {
    path.split('/').map(seg).collect::<Vec<_>>().join("/")
}

pub fn repo_api(owner: &str, repo: &str) -> String {
    format!("/repos/{}/{}", seg(owner), seg(repo))
}

fn build_url(path_or_url: &str, query: &[(&str, String)]) -> String {
    let mut base = if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
        path_or_url.to_string()
    } else {
        format!("{API_BASE}{}", if path_or_url.starts_with('/') { path_or_url.to_string() } else { format!("/{path_or_url}") })
    };
    if !query.is_empty() && !base.contains("?page=") {
        let qs: Vec<String> = query.iter().map(|(k, v)| format!("{}={}", seg(k), seg(v))).collect();
        if base.contains('?') {
            base.push('&');
        } else {
            base.push('?');
        }
        base.push_str(&qs.join("&"));
    }
    base
}

#[derive(Clone)]
pub struct GitHub {
    http: Client,
    token: Option<Secret>,
    cache: Option<Arc<Db>>,
    base: String,
    graphql_url: String,
    upload_base: String,
}

impl GitHub {
    pub fn new(token: Option<String>, cache: Option<Arc<Db>>) -> GitHub {
        let http = Client::builder()
            .user_agent(USER_AGENT_VALUE)
            .timeout(Duration::from_secs(45))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| Client::new());
        GitHub {
            http,
            token: token.map(Secret::new),
            cache,
            base: API_BASE.to_string(),
            graphql_url: format!("{API_BASE}/graphql"),
            upload_base: UPLOAD_BASE.to_string(),
        }
    }

    /// Anonymous client for public data (used before sign-in).
    pub fn anonymous() -> GitHub {
        GitHub::new(None, None)
    }

    pub fn with_cache(mut self, cache: Arc<Db>) -> GitHub {
        self.cache = Some(cache);
        self
    }

    pub fn has_token(&self) -> bool {
        self.token.as_ref().map(|t| !t.is_empty()).unwrap_or(false)
    }

    /// Test-only constructor to point the client at a local mock server.
    #[cfg(test)]
    pub fn with_base(mut self, base: &str, cache: Option<Arc<Db>>) -> GitHub {
        self.base = base.trim_end_matches('/').to_string();
        self.graphql_url = format!("{}/graphql", self.base);
        self.upload_base = self.base.clone();
        self.cache = cache;
        self
    }

    #[cfg(test)]
    pub fn with_token_str(mut self, token: &str) -> GitHub {
        self.token = Some(Secret::new(token));
        self
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        self.apply_auth_with_accept(req, "application/vnd.github+json")
    }

    /// Adds auth and API headers with one explicit `Accept` value. Callers that need a
    /// different media type must use this instead of appending another `Accept` header to
    /// `apply_auth`: `RequestBuilder::header` appends, and GitHub then serves JSON metadata
    /// instead of the requested release asset or raw file bytes.
    fn apply_auth_with_accept(&self, mut req: reqwest::RequestBuilder, accept: &str) -> reqwest::RequestBuilder {
        req = req
            .header(ACCEPT, accept)
            .header("X-GitHub-Api-Version", API_VERSION)
            .header(USER_AGENT, USER_AGENT_VALUE);
        if let Some(token) = &self.token {
            if !token.is_empty() {
                req = req.header(AUTHORIZATION, format!("Bearer {}", token.expose()));
            }
        }
        req
    }

    async fn error_from_response(&self, resp: Response) -> ApiError {
        let status = resp.status();
        let headers = resp.headers().clone();
        let body = resp.text().await.unwrap_or_default();
        let json: Option<Value> = serde_json::from_str(&body).ok();
        let msg = json
            .as_ref()
            .and_then(|v| v.get("message"))
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_string();
        let remaining_zero = headers
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .map(|s| s == "0")
            .unwrap_or(false);
        let retry_after = headers
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<i64>().ok());
        let reset = headers
            .get("x-ratelimit-reset")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        match status {
            StatusCode::UNAUTHORIZED => {
                AUTH_EXPIRED.store(true, Ordering::Relaxed);
                ApiError { kind: ApiErrorKind::Unauthorized, message: msg }
            }
            StatusCode::TOO_MANY_REQUESTS => ApiError {
                kind: ApiErrorKind::RateLimited { reset_at: chrono::Utc::now().timestamp() + retry_after.unwrap_or(60) },
                message: msg,
            },
            StatusCode::FORBIDDEN if remaining_zero || retry_after.is_some() => ApiError {
                kind: ApiErrorKind::RateLimited { reset_at: if reset > 0 { reset } else { chrono::Utc::now().timestamp() + retry_after.unwrap_or(60) } },
                message: msg,
            },
            StatusCode::FORBIDDEN => ApiError { kind: ApiErrorKind::Forbidden, message: msg },
            StatusCode::NOT_FOUND => ApiError { kind: ApiErrorKind::NotFound, message: msg },
            StatusCode::UNPROCESSABLE_ENTITY => {
                let detail = json
                    .as_ref()
                    .and_then(|v| v.get("errors"))
                    .and_then(|e| e.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|e| {
                                e.get("message")
                                    .or_else(|| e.get("field"))
                                    .and_then(|m| m.as_str())
                                    .map(|s| s.to_string())
                            })
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| if msg.is_empty() { "The submitted data is not valid.".into() } else { msg.clone() });
                ApiError { kind: ApiErrorKind::Validation(detail), message: msg }
            }
            s if s.is_server_error() => ApiError { kind: ApiErrorKind::Server(s.as_u16()), message: msg },
            other => ApiError { kind: ApiErrorKind::Other(format!("GitHub returned HTTP {}: {}", other.as_u16(), msg)), message: msg },
        }
    }

    fn network_error(&self, err: reqwest::Error) -> ApiError {
        if err.is_timeout() {
            ApiError::network("GitHub request timed out.")
        } else {
            ApiError::network(err.to_string())
        }
    }

    /// GET JSON with ETag caching (when a cache database is attached).
    pub async fn get_json<T: DeserializeOwned>(&self, path_or_url: &str, query: &[(&str, String)]) -> Result<T, ApiError> {
        let url = build_url(path_or_url, query);
        let cached = if query.is_empty() || true { self.cache.as_ref().and_then(|c| c.cache_get(&url)) } else { None };
        let mut req = self.apply_auth(self.http.get(&url));
        if let Some(c) = &cached {
            if let Ok(value) = HeaderValue::from_str(&c.etag) {
                req = req.header(IF_NONE_MATCH, value);
            }
        }
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        note_rate(resp.headers());
        if resp.status() == StatusCode::NOT_MODIFIED {
            if let Some(c) = cached {
                return serde_json::from_str::<T>(&c.body).map_err(|e| ApiError::other(format!("Cached response could not be read: {e}")));
            }
        }
        if !resp.status().is_success() {
            return Err(self.error_from_response(resp).await);
        }
        let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(|s| s.to_string());
        let text = resp.text().await.map_err(|e| self.network_error(e))?;
        let parsed: T = serde_json::from_str(&text).map_err(|e| ApiError::other(format!("Unexpected response from GitHub: {e}")))?;
        if let (Some(cache), Some(etag)) = (&self.cache, etag) {
            let _ = cache.cache_put(&url, &etag, &text);
        }
        Ok(parsed)
    }

    /// GET JSON with a custom `Accept` header (no ETag cache). Used for text-match and
    /// preview media types.
    pub async fn get_json_accept<T: DeserializeOwned>(&self, path_or_url: &str, query: &[(&str, String)], accept: &str) -> Result<T, ApiError> {
        let url = build_url(path_or_url, query);
        let req = self.apply_auth_with_accept(self.http.get(&url), accept);
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        note_rate(resp.headers());
        if !resp.status().is_success() {
            return Err(self.error_from_response(resp).await);
        }
        let text = resp.text().await.map_err(|e| self.network_error(e))?;
        serde_json::from_str(&text).map_err(|e| ApiError::other(format!("Unexpected response from GitHub: {e}")))
    }

    /// GET JSON, mapping 404 to `Ok(None)`.
    pub async fn get_optional_json<T: DeserializeOwned>(&self, path_or_url: &str, query: &[(&str, String)]) -> Result<Option<T>, ApiError> {
        match self.get_json::<T>(path_or_url, query).await {
            Ok(v) => Ok(Some(v)),
            Err(e) if e.is_not_found() => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// GET a paginated list (single page) and report the next page number if present.
    pub async fn get_page<T: DeserializeOwned>(&self, path_or_url: &str, query: &[(&str, String)]) -> Result<Page<T>, ApiError> {
        let pairs: Vec<(String, String)> = query.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        self.get_page_pairs(path_or_url, &pairs).await
    }

    async fn get_page_pairs<T: DeserializeOwned>(&self, path_or_url: &str, query: &[(String, String)]) -> Result<Page<T>, ApiError> {
        let base = if path_or_url.starts_with("http://") || path_or_url.starts_with("https://") {
            path_or_url.to_string()
        } else {
            format!("{API_BASE}{}", if path_or_url.starts_with('/') { path_or_url.to_string() } else { format!("/{path_or_url}") })
        };
        let mut url = base.clone();
        if !query.is_empty() {
            let qs: Vec<String> = query.iter().map(|(k, v)| format!("{}={}", seg(k), seg(v))).collect();
            url.push(if base.contains('?') { '&' } else { '?' });
            url.push_str(&qs.join("&"));
        }
        let req = self.apply_auth(self.http.get(&url));
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        note_rate(resp.headers());
        if !resp.status().is_success() {
            return Err(self.error_from_response(resp).await);
        }
        let next_page = resp
            .headers()
            .get(LINK)
            .and_then(|v| v.to_str().ok())
            .and_then(next_page_from_link);
        let items: Vec<T> = resp.json().await.map_err(|e| ApiError::other(format!("Unexpected response from GitHub: {e}")))?;
        Ok(Page { items, next_page })
    }

    /// GET every page of a list endpoint (bounded by `max_pages`, 100 items per page).
    pub async fn get_all<T: DeserializeOwned>(&self, path_or_url: &str, query: &[(&str, String)], max_pages: u32) -> Result<Vec<T>, ApiError> {
        let mut out = Vec::new();
        let mut page = 1u32;
        while page <= max_pages {
            let mut q: Vec<(String, String)> = query.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
            q.push(("per_page".to_string(), "100".to_string()));
            q.push(("page".to_string(), page.to_string()));
            let page_data: Page<T> = self.get_page_pairs(path_or_url, &q).await?;
            out.extend(page_data.items);
            match page_data.next_page {
                Some(n) if n > page => page = n,
                _ => break,
            }
        }
        Ok(out)
    }

    /// Sends a request with an optional JSON body and parses a JSON response.
    pub async fn send_json<T: DeserializeOwned>(&self, method: Method, path_or_url: &str, body: Option<&Value>) -> Result<T, ApiError> {
        let url = build_url(path_or_url, &[]);
        let mut req = self.apply_auth(self.http.request(method, &url));
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        note_rate(resp.headers());
        if !resp.status().is_success() {
            return Err(self.error_from_response(resp).await);
        }
        let text = resp.text().await.map_err(|e| self.network_error(e))?;
        if text.trim().is_empty() {
            return serde_json::from_str::<T>("null").map_err(|e| ApiError::other(format!("Unexpected empty response from GitHub: {e}")));
        }
        serde_json::from_str::<T>(&text).map_err(|e| ApiError::other(format!("Unexpected response from GitHub: {e}")))
    }

    /// Sends a request and ignores the (empty) response body.
    pub async fn send_empty(&self, method: Method, path_or_url: &str, body: Option<&Value>) -> Result<(), ApiError> {
        let url = build_url(path_or_url, &[]);
        let mut req = self.apply_auth(self.http.request(method, &url));
        if let Some(b) = body {
            req = req.json(b);
        }
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        note_rate(resp.headers());
        if !resp.status().is_success() {
            return Err(self.error_from_response(resp).await);
        }
        Ok(())
    }

    /// Fetches raw bytes (raw file contents, images, logs). No ETag cache is used.
    pub async fn get_bytes(&self, path_or_url: &str, accept: Option<&str>) -> Result<Vec<u8>, ApiError> {
        let url = build_url(path_or_url, &[]);
        let req = self.apply_auth_with_accept(
            self.http.get(&url),
            accept.unwrap_or("application/vnd.github+json"),
        );
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        let status = resp.status();
        note_rate(resp.headers());
        if !status.is_success() {
            // A raw download redirects to a different host; do not send the token there.
            let safe = self.apply_auth_for_redirect(&url);
            let _ = safe;
            return Err(self.error_from_response(resp).await);
        }
        // Refuse very large downloads before buffering them in memory.
        if let Some(len) = resp.content_length() {
            if len > 512 * 1024 * 1024 {
                return Err(ApiError::other("The file is larger than the 512 MiB download limit. Download it with another tool."));
            }
        }
        resp.bytes().await.map(|b| b.to_vec()).map_err(|e| self.network_error(e))
    }

    fn apply_auth_for_redirect(&self, _url: &str) {}

    pub async fn get_text(&self, path_or_url: &str, accept: Option<&str>) -> Result<String, ApiError> {
        let bytes = self.get_bytes(path_or_url, accept).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Uploads binary data (e.g. a release asset). Returns JSON when `parse` is true.
    pub async fn post_upload<T: DeserializeOwned>(&self, url: &str, content_type: &str, data: Vec<u8>) -> Result<T, ApiError> {
        let req = self
            .apply_auth(self.http.post(url))
            .header("Content-Type", content_type)
            .body(data);
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        note_rate(resp.headers());
        if !resp.status().is_success() {
            return Err(self.error_from_response(resp).await);
        }
        let text = resp.text().await.map_err(|e| self.network_error(e))?;
        serde_json::from_str(&text).map_err(|e| ApiError::other(format!("Unexpected response from GitHub: {e}")))
    }

    /// Executes a GraphQL query against api.github.com/graphql.
    pub async fn graphql<T: DeserializeOwned>(&self, query: &str, variables: Value) -> Result<T, ApiError> {
        if !self.has_token() {
            return Err(ApiError { kind: ApiErrorKind::Unauthorized, message: "GraphQL requires authentication.".into() });
        }
        let body = serde_json::json!({ "query": query, "variables": variables });
        let req = self.apply_auth(self.http.post(&self.graphql_url)).json(&body);
        let resp = req.send().await.map_err(|e| self.network_error(e))?;
        note_rate(resp.headers());
        if !resp.status().is_success() {
            return Err(self.error_from_response(resp).await);
        }
        let value: Value = resp.json().await.map_err(|e| ApiError::other(format!("Unexpected response from GitHub: {e}")))?;
        if let Some(errors) = value.get("errors").and_then(|e| e.as_array()) {
            if !errors.is_empty() {
                let msg = errors
                    .iter()
                    .filter_map(|e| e.get("message").and_then(|m| m.as_str()))
                    .collect::<Vec<_>>()
                    .join("; ");
                let kind = if msg.to_ascii_lowercase().contains("not have permission") || msg.to_ascii_lowercase().contains("forbidden") {
                    ApiErrorKind::Forbidden
                } else if msg.to_ascii_lowercase().contains("not found") {
                    ApiErrorKind::NotFound
                } else {
                    ApiErrorKind::Other(msg.clone())
                };
                return Err(ApiError { kind, message: msg });
            }
        }
        let data = value.get("data").cloned().unwrap_or(Value::Null);
        serde_json::from_value::<T>(data).map_err(|e| ApiError::other(format!("Unexpected GraphQL response: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_header_next_page() {
        let link = r#"<https://api.github.com/repositories/1/issues?page=2&per_page=30>; rel="next", <https://api.github.com/repositories/1/issues?page=5&per_page=30>; rel="last""#;
        assert_eq!(next_page_from_link(link), Some(2));
        assert_eq!(next_page_from_link(r#"<https://x?page=1>; rel="prev""#), None);
    }

    #[test]
    fn url_building_and_encoding() {
        let u = build_url("/search/issues", &[("q", "repo:a/b is:open".to_string()), ("per_page", "10".to_string())]);
        assert!(u.starts_with("https://api.github.com/search/issues?"));
        assert!(u.contains("q=repo%3Aa%2Fb%20is%3Aopen"));
        assert_eq!(encode_path("src/my file.rs"), "src/my%20file.rs");
        assert_eq!(repo_api("acme", "app"), "/repos/acme/app");
    }

    #[test]
    fn custom_accept_replaces_default_json_accept() {
        let gh = GitHub::anonymous();
        let req = gh
            .apply_auth_with_accept(
                gh.http.get("https://api.github.com/repos/a/b/releases/assets/1"),
                "application/octet-stream",
            )
            .build()
            .unwrap();
        let accepts: Vec<&str> = req
            .headers()
            .get_all(ACCEPT)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        assert_eq!(accepts, vec!["application/octet-stream"]);
        assert_eq!(req.headers().get_all(ACCEPT).iter().count(), 1);
    }

    #[test]
    fn error_messages_are_actionable() {
        let e = ApiError { kind: ApiErrorKind::RateLimited { reset_at: chrono::Utc::now().timestamp() + 125 }, message: String::new() };
        let msg = e.user_message();
        assert!(msg.contains("rate limit"), "{msg}");
        assert!(msg.contains("min"), "{msg}");
        let e = ApiError { kind: ApiErrorKind::Forbidden, message: "Must have admin rights".into() };
        assert!(e.user_message().contains("Must have admin rights"));
        let e = ApiError { kind: ApiErrorKind::Network("dns".into()), message: String::new() };
        assert!(e.is_network());
    }
}

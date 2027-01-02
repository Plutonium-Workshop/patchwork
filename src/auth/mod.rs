//! GitHub authentication: OAuth device flow and personal access tokens.
//!
//! Tokens are stored in the Windows Credential Manager (via the `keyring` crate) and are
//! never written to the database, logs, settings or UI. The database only stores account
//! metadata plus a credential reference (`token_ref`).

use serde::Deserialize;
use std::fmt;

pub const KEYRING_SERVICE: &str = "Patchwork.GitHub";
pub const DEVICE_CODE_URL: &str = "https://github.com/login/device/code";
pub const ACCESS_TOKEN_URL: &str = "https://github.com/login/oauth/access_token";

/// OAuth scopes requested by Patchwork. `repo` covers private repositories, issues, pull
/// requests, actions, releases, webhooks, deploy keys and secrets. `read:org` lets the app
/// list organizations and teams. `gist` covers gists. `notifications` covers notifications.
/// `read:user` and `user:email` cover the full user profile. These are the same scopes the
/// login screen recommends for a classic personal access token.
pub const SCOPES: &str = "repo read:org gist notifications workflow read:user user:email";

/// Public client ID of Patchwork's own GitHub OAuth App (with Device Flow enabled).
///
/// A client ID is a public identifier, not a secret, and Device Flow needs no client secret.
/// Register the app once at <https://github.com/settings/developers>, enable **Device Flow**,
/// and put its client ID here (or set `PATCHWORK_GITHUB_CLIENT_ID` at build time) so every
/// user can sign in with the **Sign in with GitHub** button and no setup.
pub const BUILTIN_CLIENT_ID: &str = "Ov23li2qL3Lnkh7e9yVa";

/// Returns the built-in OAuth App client ID, or an empty string when none is configured.
/// Setting `PATCHWORK_GITHUB_CLIENT_ID` at build time replaces `BUILTIN_CLIENT_ID`.
pub fn builtin_client_id() -> &'static str {
    if let Some(value) = option_env!("PATCHWORK_GITHUB_CLIENT_ID") {
        let value = value.trim();
        if !value.is_empty() {
            return value;
        }
    }
    BUILTIN_CLIENT_ID.trim()
}

/// Picks the OAuth App client ID for Device Flow: a saved override in Settings first, then
/// the built-in Patchwork app, then a client ID typed on the login screen.
pub fn resolve_client_id<'a>(saved: &'a str, builtin: &'a str, typed: &'a str) -> Option<&'a str> {
    [saved, builtin, typed].into_iter().map(str::trim).find(|value| !value.is_empty())
}


/// A secret string that never prints its value through `Debug` or `Display`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Secret(value.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

#[derive(Clone, Debug)]
pub struct DeviceCode {
    pub device_code: Secret,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenPoll {
    Pending,
    SlowDown,
    Authorized { token: Secret, scopes: Vec<String> },
    Denied,
    Expired,
    Error(String),
}

#[derive(Deserialize)]
struct DeviceCodeResponse {
    device_code: Option<String>,
    user_code: Option<String>,
    verification_uri: Option<String>,
    expires_in: Option<u64>,
    interval: Option<u64>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    scope: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
    interval: Option<u64>,
}

fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(format!("Patchwork/{}", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Starts the OAuth device flow. Requires a public OAuth App client id.
pub async fn request_device_code(client_id: &str, scopes: &str) -> Result<DeviceCode, String> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err("No OAuth client ID configured. Enter your GitHub OAuth App client ID on the sign-in screen, or sign in with a personal access token.".into());
    }
    let resp = http()
        .post(DEVICE_CODE_URL)
        .header("Accept", "application/json")
        .form(&[("client_id", client_id), ("scope", scopes)])
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    let status = resp.status();
    let body: DeviceCodeResponse = resp
        .json()
        .await
        .map_err(|e| format!("Unexpected response from GitHub ({status}): {e}"))?;
    if let Some(err) = body.error {
        let desc = body.error_description.unwrap_or_default();
        return Err(match err.as_str() {
            "device_flow_disabled" => "Device flow is disabled for this OAuth app. Enable it in the OAuth App settings on GitHub.".to_string(),
            _ => format!("GitHub rejected the sign-in request: {err}. {desc}"),
        });
    }
    Ok(DeviceCode {
        device_code: Secret::new(body.device_code.unwrap_or_default()),
        user_code: body.user_code.unwrap_or_default(),
        verification_uri: body.verification_uri.unwrap_or_else(|| "https://github.com/login/device".into()),
        expires_in: body.expires_in.unwrap_or(900),
        interval: body.interval.unwrap_or(5).max(1),
    })
}

/// Polls the token endpoint once. Callers should repeat every `interval` seconds until the
/// result is no longer `Pending` / `SlowDown`.
pub async fn poll_device_token(client_id: &str, device_code: &Secret) -> Result<TokenPoll, String> {
    let resp = http()
        .post(ACCESS_TOKEN_URL)
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id.trim().to_string()),
            ("device_code", device_code.expose().to_string()),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code".to_string()),
        ])
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    let body: TokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("Unexpected response from GitHub: {e}"))?;
    match body.error.as_deref() {
        None => {
            let token = body.access_token.ok_or_else(|| "GitHub returned no access token".to_string())?;
            let scopes = body
                .scope
                .unwrap_or_default()
                .split(|c| c == ',' || c == ' ')
                .filter(|s| !s.trim().is_empty())
                .map(|s| s.trim().to_string())
                .collect();
            Ok(TokenPoll::Authorized { token: Secret::new(token), scopes })
        }
        Some("authorization_pending") => Ok(TokenPoll::Pending),
        Some("slow_down") => Ok(TokenPoll::SlowDown),
        Some("expired_token") => Ok(TokenPoll::Expired),
        Some("access_denied") => Ok(TokenPoll::Denied),
        Some(other) => Ok(TokenPoll::Error(
            body.error_description.unwrap_or_else(|| other.to_string()),
        )),
    }
}

// ---------- Credential storage ----------

fn entry(token_ref: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, token_ref).map_err(|e| format!("Credential store unavailable: {e}"))
}

/// Saves a token in Windows Credential Manager and returns the reference used to load it.
pub fn store_token(token_ref: &str, token: &Secret) -> Result<(), String> {
    entry(token_ref)?
        .set_password(token.expose())
        .map_err(|e| format!("Could not save credentials to Windows Credential Manager: {e}"))
}

pub fn load_token(token_ref: &str) -> Result<Secret, String> {
    let password = entry(token_ref)?
        .get_password()
        .map_err(|e| format!("Could not read credentials from Windows Credential Manager: {e}"))?;
    Ok(Secret::new(password))
}

pub fn delete_token(token_ref: &str) -> Result<(), String> {
    match entry(token_ref)?.delete_credential() {
        Ok(()) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("Could not remove credentials: {e}")),
    }
}

// ---------- Token validation ----------

#[derive(Clone, Debug, Deserialize)]
pub struct TokenUser {
    pub id: i64,
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub email: Option<String>,
}

/// Verifies a token against `GET /user` and returns the user plus granted scopes.
pub async fn validate_token(token: &Secret) -> Result<(TokenUser, Vec<String>), String> {
    let resp = http()
        .get("https://api.github.com/user")
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("Authorization", format!("Bearer {}", token.expose()))
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    let scopes = resp
        .headers()
        .get("x-oauth-scopes")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
        .unwrap_or_default();
    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err("GitHub rejected the token (401 Unauthorized). The token may be expired or revoked.".into());
    }
    if !status.is_success() {
        return Err(format!("GitHub returned {status} while validating the token."));
    }
    let user: TokenUser = resp.json().await.map_err(|e| format!("Unexpected response from GitHub: {e}"))?;
    Ok((user, scopes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_debug_is_redacted() {
        let s = Secret::new("ghp_supersecretvalue");
        assert_eq!(format!("{s:?}"), "Secret([redacted])");
        assert!(!format!("{s:?}").contains("supersecret"));
    }

    #[test]
    fn client_id_resolution_prefers_saved_then_builtin_then_typed() {
        assert_eq!(resolve_client_id("", "", ""), None);
        assert_eq!(resolve_client_id("  ", "  ", "  "), None);
        assert_eq!(resolve_client_id("", "builtin-id", "typed-id"), Some("builtin-id"));
        assert_eq!(resolve_client_id("", "", " typed-id "), Some("typed-id"));
        assert_eq!(resolve_client_id(" saved-id ", "builtin-id", "typed-id"), Some("saved-id"));
    }

    #[test]
    fn device_flow_scopes_match_the_recommended_token_scopes() {
        for scope in ["repo", "read:org", "gist", "notifications", "workflow", "read:user", "user:email"] {
            assert!(SCOPES.split(' ').any(|s| s == scope), "missing scope {scope}");
        }
    }

    #[test]
    fn token_response_error_mapping() {
        // Verify the pure mapping logic used by poll_device_token by parsing sample JSON.
        let pending: TokenResponse = serde_json::from_str(r#"{"error":"authorization_pending"}"#).unwrap();
        assert_eq!(pending.error.as_deref(), Some("authorization_pending"));
        let ok: TokenResponse =
            serde_json::from_str(r#"{"access_token":"tok","scope":"repo,gist","token_type":"bearer"}"#).unwrap();
        assert_eq!(ok.access_token.as_deref(), Some("tok"));
        assert_eq!(ok.scope.as_deref(), Some("repo,gist"));
    }
}

//! Typed Cloudflare errors with actionable, token-free messages.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CloudflareErrorKind {
    Unauthorized,
    Forbidden,
    NotFound,
    RateLimited { retry_after: Option<u64> },
    Validation(String),
    Network(String),
    Server(u16),
    Api { code: Option<u64>, message: String },
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudflareError {
    pub kind: CloudflareErrorKind,
    pub message: String,
}

impl CloudflareError {
    pub fn new(kind: CloudflareErrorKind, message: impl Into<String>) -> Self {
        CloudflareError {
            kind,
            message: message.into(),
        }
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(CloudflareErrorKind::Unauthorized, message)
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(CloudflareErrorKind::Forbidden, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(CloudflareErrorKind::NotFound, message)
    }

    pub fn rate_limited(retry_after: Option<u64>, message: impl Into<String>) -> Self {
        Self::new(CloudflareErrorKind::RateLimited { retry_after }, message)
    }

    pub fn validation(message: impl Into<String>) -> Self {
        let message = message.into();
        Self::new(CloudflareErrorKind::Validation(message.clone()), message)
    }

    pub fn network(message: impl Into<String>) -> Self {
        let message = message.into();
        Self::new(CloudflareErrorKind::Network(message.clone()), message)
    }

    pub fn server(status: u16, message: impl Into<String>) -> Self {
        Self::new(CloudflareErrorKind::Server(status), message)
    }

    pub fn api(code: Option<u64>, message: impl Into<String>) -> Self {
        let message = message.into();
        Self::new(
            CloudflareErrorKind::Api {
                code,
                message: message.clone(),
            },
            message,
        )
    }

    pub fn other(message: impl Into<String>) -> Self {
        let message = message.into();
        Self::new(CloudflareErrorKind::Other(message.clone()), message)
    }

    /// True when Cloudflare rejected the token itself (invalid, expired or revoked).
    pub fn is_auth_error(&self) -> bool {
        matches!(self.kind, CloudflareErrorKind::Unauthorized)
    }

    /// True when the token is valid but lacks a permission or resource access.
    pub fn is_forbidden(&self) -> bool {
        matches!(self.kind, CloudflareErrorKind::Forbidden)
    }

    pub fn is_rate_limited(&self) -> bool {
        matches!(self.kind, CloudflareErrorKind::RateLimited { .. })
    }

    pub fn is_not_found(&self) -> bool {
        matches!(self.kind, CloudflareErrorKind::NotFound)
    }

    pub fn is_validation(&self) -> bool {
        matches!(self.kind, CloudflareErrorKind::Validation(_))
    }

    /// Least-privilege guidance shown when authentication or permissions fail.
    pub fn permission_hint(&self) -> Option<&'static str> {
        match self.kind {
            CloudflareErrorKind::Unauthorized => Some(
                "The API token is invalid, expired, or revoked. Create a new Cloudflare API token and reconnect the account. Do not use your Global API Key.",
            ),
            CloudflareErrorKind::Forbidden => Some(
                "This token lacks a required permission. Edit the token in Cloudflare and add only the permissions you need: Account Settings: Read, Zone: Read, DNS: Edit, Workers Scripts: Read (Edit to delete), Cloudflare Pages: Read (Edit to manage), Cloudflare Tunnel: Read (Edit to delete), and Analytics: Read for zone analytics.",
            ),
            _ => None,
        }
    }

    pub fn user_message(&self) -> String {
        match &self.kind {
            CloudflareErrorKind::Unauthorized => {
                if self.message.is_empty() {
                    "Cloudflare rejected this API token. Check that it is valid and not expired, then reconnect the account.".into()
                } else {
                    format!(
                        "Cloudflare rejected this API token ({}). Check that it is valid and not expired, then reconnect the account.",
                        self.message
                    )
                }
            }
            CloudflareErrorKind::Forbidden => {
                if self.message.is_empty() {
                    "Cloudflare denied this request because the token is missing a required permission or access to this resource.".into()
                } else {
                    format!(
                        "Cloudflare denied this request for the current token: {}. The token is missing a required permission or access to this resource.",
                        self.message
                    )
                }
            }
            CloudflareErrorKind::NotFound => {
                if self.message.is_empty() {
                    "Cloudflare could not find this resource. It may have been deleted or is not accessible with this token.".into()
                } else {
                    format!("Cloudflare could not find this resource: {}", self.message)
                }
            }
            CloudflareErrorKind::RateLimited { retry_after } => {
                let seconds = retry_after.unwrap_or(60).max(1);
                format!("Cloudflare rate limit reached. Try again in {seconds} seconds.")
            }
            CloudflareErrorKind::Validation(detail) => {
                if detail.is_empty() {
                    "Cloudflare rejected the request because some fields are not valid.".into()
                } else {
                    format!("Cloudflare rejected the request: {detail}")
                }
            }
            CloudflareErrorKind::Network(detail) => {
                if detail.to_ascii_lowercase().contains("timed out") {
                    "The Cloudflare request timed out. Check your connection and try again.".into()
                } else {
                    "Could not reach Cloudflare. Check your internet connection and try again.".into()
                }
            }
            CloudflareErrorKind::Server(status) => {
                format!("Cloudflare is having trouble (HTTP {status}). Try again later.")
            }
            CloudflareErrorKind::Api { code, message } => {
                if message.is_empty() {
                    match code {
                        Some(code) => format!("Cloudflare returned API error {code}."),
                        None => "Cloudflare returned an error.".into(),
                    }
                } else {
                    match code {
                        Some(code) => format!("Cloudflare returned an error (code {code}): {message}"),
                        None => format!("Cloudflare returned an error: {message}"),
                    }
                }
            }
            CloudflareErrorKind::Other(message) => {
                if message.is_empty() {
                    "The Cloudflare request failed.".into()
                } else {
                    message.clone()
                }
            }
        }
    }
}

impl fmt::Display for CloudflareError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.user_message())
    }
}

impl std::error::Error for CloudflareError {}

/// Token permission guidance for the account setup UI.
pub fn permission_guidance() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "Account Settings: Read",
            "List Cloudflare accounts and display account information.",
        ),
        (
            "Zone: Read",
            "List domains (zones), domain status, and nameservers.",
        ),
        (
            "DNS: Edit",
            "View, create, edit, and delete DNS records. Use DNS: Read if you only need to view records.",
        ),
        (
            "Workers Scripts: Read",
            "View deployed Workers and deployment details. Add Workers Scripts: Edit to delete Workers or deployments.",
        ),
        (
            "Cloudflare Pages: Read",
            "View Pages projects, deployment status, and deployment history. Add Cloudflare Pages: Edit to retry deployments or delete projects.",
        ),
        (
            "Cloudflare Tunnel: Read",
            "View Tunnels, connection status, and configuration. Add Cloudflare Tunnel: Edit to delete Tunnels.",
        ),
        (
            "Analytics: Read",
            "View zone traffic analytics (requests, bandwidth, cached requests, threats).",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_and_hints() {
        let e = CloudflareError::unauthorized("Invalid API Token");
        assert!(e.is_auth_error());
        assert!(!e.is_forbidden());
        assert!(e.user_message().contains("reconnect"));
        assert!(e.permission_hint().unwrap().contains("invalid"));

        let e = CloudflareError::forbidden("Unauthorized to access requested resource");
        assert!(e.is_forbidden());
        assert!(!e.is_auth_error());
        assert!(e.user_message().contains("missing a required permission"));
        let hint = e.permission_hint().expect("hint");
        assert!(hint.contains("DNS: Edit"));
        assert!(hint.contains("Zone: Read"));

        let e = CloudflareError::rate_limited(Some(17), "");
        assert!(e.is_rate_limited());
        assert!(e.user_message().contains("17 seconds"));
        let e = CloudflareError::not_found("");
        assert!(e.is_not_found());
        assert!(e.user_message().contains("could not find"));
        let e = CloudflareError::validation("bad TTL");
        assert!(e.user_message().contains("bad TTL"));
        let e = CloudflareError::server(503, "");
        assert!(e.user_message().contains("503"));
        let e = CloudflareError::api(Some(81044), "Record already exists.");
        assert!(e.user_message().contains("81044"));
        assert!(e.user_message().contains("Record already exists."));
        assert!(CloudflareError::other("plain").permission_hint().is_none());
    }

    #[test]
    fn permission_guidance_is_least_privilege() {
        let guidance = permission_guidance();
        let names: Vec<&str> = guidance.iter().map(|(name, _)| *name).collect();
        assert!(names.contains(&"Account Settings: Read"));
        assert!(names.contains(&"Zone: Read"));
        assert!(names.contains(&"DNS: Edit"));
        assert!(names.contains(&"Workers Scripts: Read"));
        assert!(names.contains(&"Cloudflare Pages: Read"));
        assert!(names.contains(&"Cloudflare Tunnel: Read"));
        assert!(names.contains(&"Analytics: Read"));
        assert!(guidance.iter().all(|(_, desc)| !desc.is_empty()));
    }
}

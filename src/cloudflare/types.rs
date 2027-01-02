//! Typed models and validation for the Cloudflare API v4.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};

// ---------- Serde helpers tolerant of null / alternate scalar shapes ----------

fn de_string_or_default<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::String(s)) => s,
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    })
}

fn de_vec_string<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| match item {
                Value::String(s) => Some(s),
                Value::Null => None,
                other => Some(other.to_string()),
            })
            .collect(),
        _ => Vec::new(),
    })
}

fn de_u32_or_default<'de, D>(deserializer: D) -> Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Number(n)) => n.as_u64().and_then(|v| u32::try_from(v).ok()).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    })
}

fn de_bool_or_default<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Bool(b)) => b,
        _ => false,
    })
}

fn de_opt_u16<'de, D>(deserializer: D) -> Result<Option<u16>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Number(n)) => n.as_u64().and_then(|v| u16::try_from(v).ok()),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    })
}

fn de_vec_tunnel_connections<'de, D>(deserializer: D) -> Result<Vec<RawTunnelConnection>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter_map(|item| serde_json::from_value::<RawTunnelConnection>(item).ok())
            .collect(),
        _ => Vec::new(),
    })
}

fn parse_typed<T: DeserializeOwned>(value: Value) -> T
where
    T: Default,
{
    serde_json::from_value(value).unwrap_or_default()
}

// ---------- Envelopes ----------

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ApiErrorItem {
    #[serde(default)]
    pub code: Option<u64>,
    #[serde(default, deserialize_with = "de_string_or_default")]
    pub message: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ResultInfo {
    pub page: u32,
    pub per_page: u32,
    pub count: u32,
    pub total_count: u32,
    pub total_pages: u32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ApiEnvelope<T> {
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub errors: Vec<ApiErrorItem>,
    #[serde(default)]
    pub messages: Vec<ApiErrorItem>,
    #[serde(default)]
    pub result: Option<T>,
    #[serde(default)]
    pub result_info: Option<ResultInfo>,
}

// ---------- Account / token ----------

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct CloudflareAccount {
    #[serde(deserialize_with = "de_string_or_default")]
    pub id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TokenVerify {
    #[serde(deserialize_with = "de_string_or_default")]
    pub id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    pub status: String,
    #[serde(default)]
    pub expires_on: Option<String>,
}

impl TokenVerify {
    pub fn is_active(&self) -> bool {
        self.status.eq_ignore_ascii_case("active")
    }
}

// ---------- Zones ----------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CloudflareZone {
    pub id: String,
    pub name: String,
    pub status: String,
    pub paused: bool,
    pub kind: String,
    pub name_servers: Vec<String>,
    pub account_id: String,
    pub account_name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawAccountRef {
    #[serde(deserialize_with = "de_string_or_default")]
    id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawZone {
    #[serde(deserialize_with = "de_string_or_default")]
    id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    name: String,
    #[serde(deserialize_with = "de_string_or_default")]
    status: String,
    #[serde(deserialize_with = "de_bool_or_default")]
    paused: bool,
    #[serde(rename = "type", deserialize_with = "de_string_or_default")]
    kind: String,
    #[serde(deserialize_with = "de_vec_string")]
    name_servers: Vec<String>,
    #[serde(default)]
    account: Option<RawAccountRef>,
}

impl From<RawZone> for CloudflareZone {
    fn from(raw: RawZone) -> Self {
        let (account_id, account_name) = raw
            .account
            .map(|a| (a.id, a.name))
            .unwrap_or_default();
        CloudflareZone {
            id: raw.id,
            name: raw.name,
            status: raw.status,
            paused: raw.paused,
            kind: raw.kind,
            name_servers: raw.name_servers,
            account_id,
            account_name,
        }
    }
}

impl<'de> Deserialize<'de> for CloudflareZone {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        RawZone::deserialize(deserializer).map(CloudflareZone::from)
    }
}

// ---------- DNS ----------

pub const SUPPORTED_DNS_TYPES: &[&str] = &[
    "A", "AAAA", "CNAME", "TXT", "MX", "NS", "SRV", "CAA", "PTR", "SPF",
];

pub fn normalize_record_type(rtype: &str) -> String {
    rtype.trim().to_ascii_uppercase()
}

pub fn proxiable_type(rtype: &str) -> bool {
    matches!(normalize_record_type(rtype).as_str(), "A" | "AAAA" | "CNAME")
}

/// Human readable label for a Cloudflare TTL value.
pub fn ttl_label(ttl: u32) -> &'static str {
    match ttl {
        1 => "Auto",
        120 => "2 minutes",
        300 => "5 minutes",
        600 => "10 minutes",
        900 => "15 minutes",
        1800 => "30 minutes",
        3600 => "1 hour",
        7200 => "2 hours",
        18000 => "5 hours",
        43200 => "12 hours",
        86400 => "1 day",
        _ => "Custom",
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct DnsRecord {
    #[serde(deserialize_with = "de_string_or_default")]
    pub id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    pub zone_id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    pub zone_name: String,
    #[serde(deserialize_with = "de_string_or_default")]
    pub name: String,
    #[serde(rename = "type", deserialize_with = "de_string_or_default")]
    pub rtype: String,
    #[serde(deserialize_with = "de_string_or_default")]
    pub content: String,
    #[serde(deserialize_with = "de_u32_or_default")]
    pub ttl: u32,
    #[serde(deserialize_with = "de_bool_or_default")]
    pub proxied: bool,
    #[serde(deserialize_with = "de_bool_or_default")]
    pub proxiable: bool,
    #[serde(deserialize_with = "de_opt_u16")]
    pub priority: Option<u16>,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(deserialize_with = "de_vec_string")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_on: Option<String>,
    #[serde(default)]
    pub modified_on: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsRecordInput {
    pub name: String,
    pub rtype: String,
    pub content: String,
    pub ttl: u32,
    pub proxied: bool,
    pub priority: Option<u16>,
    pub comment: Option<String>,
}

impl DnsRecordInput {
    /// Creates a record with sensible defaults: TTL Auto and proxy disabled.
    pub fn new(name: impl Into<String>, rtype: impl Into<String>, content: impl Into<String>) -> Self {
        DnsRecordInput {
            name: name.into(),
            rtype: rtype.into(),
            content: content.into(),
            ttl: 1,
            proxied: false,
            priority: None,
            comment: None,
        }
    }

    pub fn with_ttl(mut self, ttl: u32) -> Self {
        self.ttl = ttl;
        self
    }

    pub fn with_proxied(mut self, proxied: bool) -> Self {
        self.proxied = proxied;
        self
    }

    pub fn with_priority(mut self, priority: u16) -> Self {
        self.priority = Some(priority);
        self
    }

    pub fn with_comment(mut self, comment: impl Into<String>) -> Self {
        self.comment = Some(comment.into());
        self
    }

    pub fn validate(&self) -> Result<(), String> {
        let rtype = normalize_record_type(&self.rtype);
        validate_record_type(&rtype)?;
        validate_record_name(&self.name)?;
        validate_ttl(self.ttl)?;
        validate_content(&rtype, &self.content)?;
        if self.proxied && !proxiable_type(&rtype) {
            return Err("Proxy is only supported for A, AAAA and CNAME records.".into());
        }
        if matches!(rtype.as_str(), "MX" | "SRV") && self.priority.is_none() {
            return Err(format!("{rtype} records require a priority."));
        }
        if let Some(comment) = &self.comment {
            validate_comment(comment)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsRecordPatch {
    pub name: Option<String>,
    pub rtype: Option<String>,
    pub content: Option<String>,
    pub ttl: Option<u32>,
    pub proxied: Option<bool>,
    pub priority: Option<u16>,
    pub comment: Option<String>,
}

impl DnsRecordPatch {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.rtype.is_none()
            && self.content.is_none()
            && self.ttl.is_none()
            && self.proxied.is_none()
            && self.priority.is_none()
            && self.comment.is_none()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.is_empty() {
            return Err("No DNS record changes were provided.".into());
        }
        if let Some(name) = &self.name {
            validate_record_name(name)?;
        }
        let rtype = if let Some(rtype) = &self.rtype {
            let normalized = normalize_record_type(rtype);
            validate_record_type(&normalized)?;
            Some(normalized)
        } else {
            None
        };
        if let Some(ttl) = self.ttl {
            validate_ttl(ttl)?;
        }
        if let Some(content) = &self.content {
            match &rtype {
                Some(rtype) => validate_content(rtype, content)?,
                None => {
                    if content.trim().is_empty() {
                        return Err("DNS record content is required.".into());
                    }
                }
            }
        }
        if self.proxied == Some(true) {
            if let Some(rtype) = &rtype {
                if !proxiable_type(rtype) {
                    return Err("Proxy is only supported for A, AAAA and CNAME records.".into());
                }
            }
        }
        if let Some(comment) = &self.comment {
            validate_comment(comment)?;
        }
        Ok(())
    }
}

fn validate_record_type(rtype: &str) -> Result<(), String> {
    if SUPPORTED_DNS_TYPES.contains(&rtype) {
        Ok(())
    } else {
        Err(format!(
            "Unsupported DNS record type \"{rtype}\". Supported types: {}.",
            SUPPORTED_DNS_TYPES.join(", ")
        ))
    }
}

fn validate_ttl(ttl: u32) -> Result<(), String> {
    if ttl == 1 || (120..=86400).contains(&ttl) {
        Ok(())
    } else {
        Err("TTL must be 1 (Auto) or between 120 and 86400 seconds.".into())
    }
}

fn validate_comment(comment: &str) -> Result<(), String> {
    if comment.chars().count() > 100 {
        Err("Comment must be 100 characters or fewer.".into())
    } else {
        Ok(())
    }
}

fn validate_record_name(name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Record name is required. Use @ for the zone apex.".into());
    }
    if name.chars().count() > 255 {
        return Err("Record name must be 255 characters or fewer.".into());
    }
    if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Record name cannot contain spaces or control characters.".into());
    }
    if name == "@" {
        return Ok(());
    }
    let effective = name.trim_end_matches('.');
    if effective.is_empty() || effective.contains("..") || effective.starts_with('.') {
        return Err("Record name contains an empty label.".into());
    }
    let labels: Vec<&str> = effective.split('.').collect();
    for (index, label) in labels.iter().enumerate() {
        if label.is_empty() {
            return Err("Record name contains an empty label.".into());
        }
        if label.len() > 63 {
            return Err("Each DNS label must be 63 characters or fewer.".into());
        }
        if *label == "*" {
            if index != 0 {
                return Err("Wildcard (*) is only allowed as the leftmost label.".into());
            }
            continue;
        }
        if !label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!(
                "Invalid DNS label \"{label}\". Use letters, numbers, hyphens or underscores."
            ));
        }
        if label.starts_with('-') || label.ends_with('-') {
            return Err(format!("DNS label \"{label}\" cannot start or end with a hyphen."));
        }
    }
    Ok(())
}

fn validate_content(rtype: &str, content: &str) -> Result<(), String> {
    let content = content.trim();
    if content.is_empty() {
        return Err("DNS record content is required.".into());
    }
    if content.chars().any(|c| c.is_control() && c != '\t') {
        return Err("DNS record content contains control characters.".into());
    }
    match rtype {
        "A" => content
            .parse::<Ipv4Addr>()
            .map(|_| ())
            .map_err(|_| "A record content must be a valid IPv4 address (for example 203.0.113.10).".into()),
        "AAAA" => content
            .parse::<Ipv6Addr>()
            .map(|_| ())
            .map_err(|_| "AAAA record content must be a valid IPv6 address (for example 2001:db8::1).".into()),
        "CNAME" | "NS" | "PTR" | "MX" => validate_target_host(content),
        _ => Ok(()),
    }
}

fn validate_target_host(content: &str) -> Result<(), String> {
    if content.chars().any(|c| c.is_whitespace()) {
        return Err("Target host cannot contain spaces. Enter a hostname, not a URL.".into());
    }
    if content.contains("://") || content.contains('/') {
        return Err("Target host must be a hostname, not a URL.".into());
    }
    Ok(())
}

// ---------- Workers ----------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerScript {
    pub id: String,
    pub name: String,
    pub created_on: String,
    pub modified_on: String,
    pub etag: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawWorkerScript {
    #[serde(deserialize_with = "de_string_or_default")]
    id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    name: String,
    #[serde(deserialize_with = "de_string_or_default")]
    created_on: String,
    #[serde(deserialize_with = "de_string_or_default")]
    modified_on: String,
    #[serde(deserialize_with = "de_string_or_default")]
    etag: String,
}

impl From<RawWorkerScript> for WorkerScript {
    fn from(raw: RawWorkerScript) -> Self {
        let id = if raw.id.is_empty() { raw.name.clone() } else { raw.id };
        let name = if raw.name.is_empty() { id.clone() } else { raw.name };
        WorkerScript {
            id,
            name,
            created_on: raw.created_on,
            modified_on: raw.modified_on,
            etag: raw.etag,
        }
    }
}

impl<'de> Deserialize<'de> for WorkerScript {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        RawWorkerScript::deserialize(deserializer).map(WorkerScript::from)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkerDeployment {
    pub id: String,
    pub created_on: String,
    pub source: String,
    pub strategy: String,
    pub author_email: Option<String>,
    pub author_name: Option<String>,
    /// The `workers/message` annotation when the deployment includes one.
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawWorkerDeployment {
    #[serde(deserialize_with = "de_string_or_default")]
    id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    created_on: String,
    #[serde(deserialize_with = "de_string_or_default")]
    source: String,
    #[serde(deserialize_with = "de_string_or_default")]
    strategy: String,
    #[serde(default)]
    author_email: Option<String>,
    #[serde(default)]
    author_name: Option<String>,
    #[serde(default)]
    annotations: Option<HashMap<String, Value>>,
}

impl From<RawWorkerDeployment> for WorkerDeployment {
    fn from(raw: RawWorkerDeployment) -> Self {
        let message = raw
            .annotations
            .as_ref()
            .and_then(|a| a.get("workers/message"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        WorkerDeployment {
            id: raw.id,
            created_on: raw.created_on,
            source: raw.source,
            strategy: raw.strategy,
            author_email: raw.author_email.filter(|s| !s.is_empty()),
            author_name: raw.author_name.filter(|s| !s.is_empty()),
            message,
        }
    }
}

impl<'de> Deserialize<'de> for WorkerDeployment {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        RawWorkerDeployment::deserialize(deserializer).map(WorkerDeployment::from)
    }
}

// ---------- Pages ----------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagesDeployment {
    pub id: String,
    pub short_id: String,
    pub project_name: String,
    pub url: String,
    pub environment: String,
    pub created_on: String,
    pub latest_stage_name: String,
    pub latest_stage_status: String,
    pub commit_message: Option<String>,
    pub commit_hash: Option<String>,
    pub branch: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawStage {
    #[serde(deserialize_with = "de_string_or_default")]
    name: String,
    #[serde(deserialize_with = "de_string_or_default")]
    status: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawDeploymentMeta {
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    commit_hash: Option<String>,
    #[serde(default)]
    commit_message: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawDeploymentTrigger {
    #[serde(default)]
    metadata: Option<RawDeploymentMeta>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawPagesDeployment {
    #[serde(deserialize_with = "de_string_or_default")]
    id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    short_id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    project_name: String,
    #[serde(deserialize_with = "de_string_or_default")]
    url: String,
    #[serde(deserialize_with = "de_string_or_default")]
    environment: String,
    #[serde(deserialize_with = "de_string_or_default")]
    created_on: String,
    #[serde(default)]
    latest_stage: Option<RawStage>,
    #[serde(default)]
    deployment_trigger: Option<RawDeploymentTrigger>,
}

impl From<RawPagesDeployment> for PagesDeployment {
    fn from(raw: RawPagesDeployment) -> Self {
        let latest_stage = raw.latest_stage.unwrap_or_default();
        let metadata = raw
            .deployment_trigger
            .and_then(|t| t.metadata)
            .unwrap_or_default();
        let status = if latest_stage.status.is_empty() {
            "unknown".to_string()
        } else {
            latest_stage.status
        };
        PagesDeployment {
            id: raw.id,
            short_id: raw.short_id,
            project_name: raw.project_name,
            url: raw.url,
            environment: raw.environment,
            created_on: raw.created_on,
            latest_stage_name: latest_stage.name,
            latest_stage_status: status,
            commit_message: metadata.commit_message.filter(|s| !s.is_empty()),
            commit_hash: metadata.commit_hash.filter(|s| !s.is_empty()),
            branch: metadata.branch.filter(|s| !s.is_empty()),
        }
    }
}

impl<'de> Deserialize<'de> for PagesDeployment {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        RawPagesDeployment::deserialize(deserializer).map(PagesDeployment::from)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagesProject {
    pub name: String,
    pub subdomain: String,
    pub domains: Vec<String>,
    pub production_branch: String,
    pub created_on: String,
    pub latest_deployment: Option<PagesDeployment>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawPagesProject {
    #[serde(deserialize_with = "de_string_or_default")]
    name: String,
    #[serde(deserialize_with = "de_string_or_default")]
    subdomain: String,
    #[serde(deserialize_with = "de_vec_string")]
    domains: Vec<String>,
    #[serde(deserialize_with = "de_string_or_default")]
    production_branch: String,
    #[serde(deserialize_with = "de_string_or_default")]
    created_on: String,
    #[serde(default)]
    latest_deployment: Option<RawPagesDeployment>,
    #[serde(default)]
    canonical_deployment: Option<RawPagesDeployment>,
}

impl From<RawPagesProject> for PagesProject {
    fn from(raw: RawPagesProject) -> Self {
        let name = raw.name;
        let latest_deployment = raw
            .latest_deployment
            .or(raw.canonical_deployment)
            .map(|d| {
                let mut deployment = PagesDeployment::from(d);
                if deployment.project_name.is_empty() {
                    deployment.project_name = name.clone();
                }
                deployment
            });
        PagesProject {
            name,
            subdomain: raw.subdomain,
            domains: raw.domains,
            production_branch: raw.production_branch,
            created_on: raw.created_on,
            latest_deployment,
        }
    }
}

impl<'de> Deserialize<'de> for PagesProject {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        RawPagesProject::deserialize(deserializer).map(PagesProject::from)
    }
}

// ---------- Tunnels ----------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TunnelConnection {
    pub id: String,
    pub client_id: String,
    pub client_version: String,
    pub opened_at: Option<String>,
    pub origin_ip: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawTunnelConnection {
    #[serde(deserialize_with = "de_string_or_default")]
    id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    client_id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    client_version: String,
    #[serde(default)]
    opened_at: Option<String>,
    #[serde(default)]
    origin_ip: Option<String>,
}

impl From<RawTunnelConnection> for TunnelConnection {
    fn from(raw: RawTunnelConnection) -> Self {
        TunnelConnection {
            id: raw.id,
            client_id: raw.client_id,
            client_version: raw.client_version,
            opened_at: raw.opened_at,
            origin_ip: raw.origin_ip,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CloudflareTunnel {
    pub id: String,
    pub name: String,
    pub status: String,
    pub created_at: Option<String>,
    pub deleted_at: Option<String>,
    pub connections: Vec<TunnelConnection>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawTunnel {
    #[serde(deserialize_with = "de_string_or_default")]
    id: String,
    #[serde(deserialize_with = "de_string_or_default")]
    name: String,
    #[serde(deserialize_with = "de_string_or_default")]
    status: String,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    deleted_at: Option<String>,
    #[serde(default, deserialize_with = "de_vec_tunnel_connections")]
    connections: Vec<RawTunnelConnection>,
}

impl From<RawTunnel> for CloudflareTunnel {
    fn from(raw: RawTunnel) -> Self {
        CloudflareTunnel {
            id: raw.id,
            name: raw.name,
            status: raw.status,
            created_at: raw.created_at,
            deleted_at: raw.deleted_at,
            connections: raw.connections.into_iter().map(TunnelConnection::from).collect(),
        }
    }
}

impl<'de> Deserialize<'de> for CloudflareTunnel {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        RawTunnel::deserialize(deserializer).map(CloudflareTunnel::from)
    }
}

/// One ingress rule from a tunnel's remote configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TunnelRoute {
    pub hostname: String,
    pub path: String,
    pub service: String,
    pub catch_all: bool,
}

/// Ingress routes for one tunnel, with a per-tunnel error when that config could not be read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TunnelRouteGroup {
    pub tunnel_id: String,
    pub tunnel_name: String,
    pub routes: Vec<TunnelRoute>,
    pub error: Option<String>,
}

/// Extracts ingress rules from a tunnel configuration response (either the full envelope or the
/// already-unwrapped config object).
pub fn parse_tunnel_routes(config: &Value) -> Vec<TunnelRoute> {
    let ingress = config
        .get("config")
        .and_then(|v| v.get("ingress"))
        .and_then(Value::as_array)
        .or_else(|| config.get("ingress").and_then(Value::as_array));
    let Some(rules) = ingress else {
        return Vec::new();
    };
    rules
        .iter()
        .filter_map(|rule| {
            if !rule.is_object() {
                return None;
            }
            let hostname = rule
                .get("hostname")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let path = rule.get("path").and_then(Value::as_str).unwrap_or("").trim().to_string();
            let service = rule.get("service").and_then(Value::as_str).unwrap_or("").trim().to_string();
            Some(TunnelRoute {
                catch_all: hostname.is_empty() && path.is_empty(),
                hostname,
                path,
                service,
            })
        })
        .collect()
}

// ---------- Analytics ----------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnalyticsPoint {
    pub date: String,
    pub requests: u64,
    pub bytes: u64,
    pub cached_requests: u64,
    pub cached_bytes: u64,
    pub threats: u64,
    pub page_views: u64,
    pub uniques: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnalyticsRange {
    pub days: u32,
    pub points: Vec<AnalyticsPoint>,
    pub total_requests: u64,
    pub total_bytes: u64,
    pub cached_requests: u64,
    pub total_threats: u64,
}

impl AnalyticsRange {
    pub fn from_points(days: u32, points: Vec<AnalyticsPoint>) -> Self {
        let mut range = AnalyticsRange {
            days,
            points,
            ..AnalyticsRange::default()
        };
        for point in &range.points {
            range.total_requests = range.total_requests.saturating_add(point.requests);
            range.total_bytes = range.total_bytes.saturating_add(point.bytes);
            range.cached_requests = range.cached_requests.saturating_add(point.cached_requests);
            range.total_threats = range.total_threats.saturating_add(point.threats);
        }
        range
    }

    /// Percentage of requests served from Cloudflare's cache (0-100).
    pub fn cache_hit_percent(&self) -> f64 {
        if self.total_requests == 0 {
            0.0
        } else {
            (self.cached_requests as f64 / self.total_requests as f64) * 100.0
        }
    }
}

// Re-exported for tests and parsing helpers.
#[allow(dead_code)]
pub(crate) fn parse_or_default<T: DeserializeOwned + Default>(value: Value) -> T {
    parse_typed(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_dns_record_with_null_fields_and_tags() {
        let value = json!({
            "id": "rec-1",
            "zone_id": "zone-1",
            "zone_name": "example.com",
            "name": "www.example.com",
            "type": "A",
            "content": "203.0.113.10",
            "ttl": 1,
            "proxied": true,
            "proxiable": true,
            "priority": null,
            "comment": null,
            "tags": null,
            "created_on": "2026-01-01T00:00:00Z",
            "modified_on": "2026-01-02T00:00:00Z"
        });
        let record: DnsRecord = serde_json::from_value(value).expect("dns record");
        assert_eq!(record.rtype, "A");
        assert_eq!(record.ttl, 1);
        assert!(record.proxied && record.proxiable);
        assert_eq!(record.priority, None);
        assert!(record.tags.is_empty());
    }

    #[test]
    fn parses_envelope_and_zone_account() {
        let value = json!({
            "success": true,
            "errors": [],
            "messages": [],
            "result": [{
                "id": "zone-1",
                "name": "example.com",
                "status": "active",
                "paused": false,
                "type": "full",
                "name_servers": ["ns1.example.net", "ns2.example.net"],
                "account": { "id": "acc-1", "name": "Example" }
            }],
            "result_info": { "page": 1, "per_page": 50, "count": 1, "total_count": 1, "total_pages": 1 }
        });
        let env: ApiEnvelope<Vec<CloudflareZone>> = serde_json::from_value(value).expect("envelope");
        assert!(env.success);
        let zones = env.result.expect("zones");
        assert_eq!(zones[0].id, "zone-1");
        assert_eq!(zones[0].account_id, "acc-1");
        assert_eq!(zones[0].account_name, "Example");
        assert_eq!(zones[0].kind, "full");
        assert_eq!(zones[0].name_servers.len(), 2);
        assert_eq!(env.result_info.expect("info").total_pages, 1);
    }

    #[test]
    fn parses_worker_script_and_deployments() {
        let script: WorkerScript = serde_json::from_value(json!({
            "id": "my-worker",
            "created_on": "2026-01-01T00:00:00Z",
            "modified_on": "2026-01-02T00:00:00Z",
            "etag": "abc"
        }))
        .expect("script");
        assert_eq!(script.name, "my-worker");
        assert_eq!(script.id, "my-worker");

        let deployment: WorkerDeployment = serde_json::from_value(json!({
            "id": "dep-1",
            "created_on": "2026-01-02T00:00:00Z",
            "source": "api",
            "strategy": "percentage",
            "author_email": "dev@example.com",
            "annotations": { "workers/message": "Deploy bug fix." }
        }))
        .expect("deployment");
        assert_eq!(deployment.source, "api");
        assert_eq!(deployment.strategy, "percentage");
        assert_eq!(deployment.author_email.as_deref(), Some("dev@example.com"));
        assert_eq!(deployment.author_name, None);
        assert_eq!(deployment.message.as_deref(), Some("Deploy bug fix."));
    }

    #[test]
    fn parses_pages_project_with_canonical_deployment_and_metadata() {
        let project: PagesProject = serde_json::from_value(json!({
            "name": "docs",
            "subdomain": "docs.pages.dev",
            "domains": ["docs.example.com", null],
            "production_branch": "main",
            "created_on": "2026-01-01T00:00:00Z",
            "canonical_deployment": {
                "id": "dep-1",
                "short_id": "abc123",
                "url": "https://abc123.docs.pages.dev",
                "environment": "production",
                "created_on": "2026-01-03T00:00:00Z",
                "latest_stage": { "name": "deploy", "status": "success" },
                "deployment_trigger": { "metadata": {
                    "branch": "main",
                    "commit_hash": "deadbeef",
                    "commit_message": "Update docs"
                }}
            }
        }))
        .expect("pages project");
        assert_eq!(project.name, "docs");
        assert_eq!(project.domains, vec!["docs.example.com".to_string()]);
        let deployment = project.latest_deployment.expect("deployment");
        assert_eq!(deployment.project_name, "docs");
        assert_eq!(deployment.latest_stage_name, "deploy");
        assert_eq!(deployment.latest_stage_status, "success");
        assert_eq!(deployment.branch.as_deref(), Some("main"));
        assert_eq!(deployment.commit_message.as_deref(), Some("Update docs"));
    }

    #[test]
    fn parses_tunnel_with_connections() {
        let tunnel: CloudflareTunnel = serde_json::from_value(json!({
            "id": "tun-1",
            "name": "home",
            "status": "healthy",
            "created_at": "2026-01-01T00:00:00Z",
            "deleted_at": null,
            "connections": [{
                "id": "conn-1",
                "client_id": "client-1",
                "client_version": "2026.1.0",
                "opened_at": "2026-01-02T00:00:00Z",
                "origin_ip": "203.0.113.5"
            }]
        }))
        .expect("tunnel");
        assert_eq!(tunnel.status, "healthy");
        assert_eq!(tunnel.connections.len(), 1);
        assert_eq!(tunnel.connections[0].client_version, "2026.1.0");
    }

    #[test]
    fn validates_dns_inputs() {
        let a = DnsRecordInput::new("www", "A", "203.0.113.10").with_proxied(true);
        assert!(a.validate().is_ok());

        assert!(DnsRecordInput::new("@", "A", "203.0.113.10").validate().is_ok());
        assert!(DnsRecordInput::new("*.dev", "AAAA", "2001:db8::1").validate().is_ok());
        assert!(DnsRecordInput::new("", "A", "203.0.113.10").validate().unwrap_err().contains("required"));
        assert!(DnsRecordInput::new("www", "A", "not-an-ip").validate().unwrap_err().contains("IPv4"));
        assert!(DnsRecordInput::new("www", "AAAA", "203.0.113.10").validate().unwrap_err().contains("IPv6"));
        assert!(DnsRecordInput::new("www", "CNAME", "https://example.com").validate().unwrap_err().contains("hostname"));
        assert!(DnsRecordInput::new("www", "TXT", "v=spf1 -all").validate().is_ok());
        assert!(DnsRecordInput::new("bad name", "TXT", "x").validate().unwrap_err().contains("spaces"));
        assert!(DnsRecordInput::new("foo..bar", "TXT", "x").validate().unwrap_err().contains("empty label"));
        assert!(DnsRecordInput::new("www", "TXT", "x").with_ttl(0).validate().unwrap_err().contains("TTL"));
        assert!(DnsRecordInput::new("www", "TXT", "x").with_ttl(60).validate().unwrap_err().contains("TTL"));
        assert!(DnsRecordInput::new("www", "TXT", "x").with_ttl(300).validate().is_ok());
        assert!(DnsRecordInput::new("www", "TXT", "x").with_proxied(true).validate().unwrap_err().contains("Proxy"));
        assert!(DnsRecordInput::new("example.com", "MX", "mail.example.com").validate().unwrap_err().contains("priority"));
        assert!(DnsRecordInput::new("example.com", "MX", "mail.example.com").with_priority(10).validate().is_ok());
        assert!(DnsRecordInput::new("www", "BOGUS", "x").validate().unwrap_err().contains("Unsupported"));
        assert!(DnsRecordInput::new("www", "TXT", "x").with_comment("a".repeat(101)).validate().unwrap_err().contains("100"));
    }

    #[test]
    fn validates_dns_patches() {
        let mut patch = DnsRecordPatch::default();
        assert!(patch.validate().is_err());
        patch.ttl = Some(3600);
        assert!(patch.validate().is_ok());
        patch.proxied = Some(true);
        assert!(patch.validate().is_ok());
        patch.rtype = Some("txt".into());
        patch.content = Some("hello".into());
        assert!(patch.validate().unwrap_err().contains("Proxy"));
        let patch = DnsRecordPatch { rtype: Some("A".into()), content: Some("bad".into()), ..Default::default() };
        assert!(patch.validate().unwrap_err().contains("IPv4"));
        let patch = DnsRecordPatch { name: Some("bad name".into()), ..Default::default() };
        assert!(patch.validate().is_err());
    }

    #[test]
    fn ttl_and_proxy_helpers() {
        assert_eq!(ttl_label(1), "Auto");
        assert_eq!(ttl_label(300), "5 minutes");
        assert_eq!(ttl_label(86400), "1 day");
        assert_eq!(ttl_label(1234), "Custom");
        assert!(proxiable_type("a"));
        assert!(proxiable_type("CNAME"));
        assert!(!proxiable_type("TXT"));
    }
}

#[cfg(test)]
mod tunnel_route_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_tunnel_routes_and_catch_all() {
        let value = json!({
            "config": {
                "ingress": [
                    { "hostname": "app.example.com", "path": "/api", "service": "http://localhost:3001" },
                    { "hostname": "app.example.com", "service": "http://localhost:3000" },
                    { "service": "http_status:404" }
                ]
            }
        });
        let routes = parse_tunnel_routes(&value);
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0].hostname, "app.example.com");
        assert_eq!(routes[0].path, "/api");
        assert_eq!(routes[0].service, "http://localhost:3001");
        assert!(!routes[0].catch_all);
        assert!(routes[2].catch_all);
        assert!(parse_tunnel_routes(&json!({})).is_empty());
    }
}

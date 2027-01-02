//! Cloudflare API v4 client, typed models, secure credential storage, and least-privilege
//! token guidance.
//!
//! Tokens are stored only in Windows Credential Manager through `cloudflare::credentials`;
//! the database stores metadata and a credential reference. API tokens are never logged,
//! printed, stored in repository files, or included in error messages.

pub mod client;
pub mod credentials;
pub mod dns_io;
pub mod error;
pub mod types;

pub use client::{required_permissions, CloudflareClient, API_BASE, USER_AGENT_VALUE};
pub use credentials::{delete_token, load_token, new_token_ref, store_token, KEYRING_SERVICE};
pub use error::{permission_guidance, CloudflareError, CloudflareErrorKind};
pub use dns_io::{export_bind, parse_dns_import};
pub use types::{
    normalize_record_type, parse_tunnel_routes, proxiable_type, ttl_label, AnalyticsPoint, AnalyticsRange,
    ApiEnvelope, CloudflareAccount, CloudflareTunnel, CloudflareZone, DnsRecord, DnsRecordInput,
    DnsRecordPatch, PagesDeployment, PagesProject, TokenVerify, TunnelConnection, TunnelRoute,
    TunnelRouteGroup, WorkerDeployment, WorkerScript, SUPPORTED_DNS_TYPES,
};

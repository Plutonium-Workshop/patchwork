//! Safe recording of Git operations performed through Patchwork.
//!
//! The history never stores raw command arguments. It stores the operation name,
//! a fixed safe invocation description, the repository, the timestamp and the
//! redacted command output. Tokens, URL credentials, authorization headers and
//! password-like query parameters are removed before anything reaches the database.

use crate::db::Db;
use crate::git::SyncOutcome;
use std::path::Path;

/// Maximum number of bytes of command output kept per history entry.
pub const MAX_OUTPUT_BYTES: usize = 24_000;

/// Removes credentials and sensitive values from Git output.
///
/// Redacts URL user info (`https://user:token@host`), GitHub token strings
/// (`ghp_…`, `github_pat_…` and friends), `Authorization:` headers, bearer
/// tokens, sensitive `key=value` assignments and `token <value>` pairs.
/// Ordinary text, commit messages and URLs without credentials are preserved.
pub fn redact_sensitive(input: &str) -> String {
    let without_url_creds = redact_url_userinfo(input);
    redact_credentials(&without_url_creds)
}

fn is_known_scheme(raw: &[u8]) -> bool {
    matches!(
        raw,
        b"http" | b"https" | b"ssh" | b"git" | b"ftp" | b"ftps" | b"ws" | b"wss" | b"file"
    )
}

/// Replaces the user-info part of URLs that contain `@` in their authority.
fn redact_url_userinfo(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' && i + 2 < bytes.len() && bytes[i + 1] == b'/' && bytes[i + 2] == b'/' {
            // Find the scheme immediately before "://".
            let mut s = i;
            let mut scheme_ok = true;
            while s > 0 && (bytes[s - 1].is_ascii_alphanumeric() || matches!(bytes[s - 1], b'+' | b'-' | b'.')) {
                s -= 1;
            }
            let scheme = &bytes[s..i];
            if scheme.is_empty() || !scheme[0].is_ascii_alphabetic() || !is_known_scheme(scheme) {
                scheme_ok = false;
            }
            if scheme_ok {
                let auth_start = i + 3;
                let mut auth_end = auth_start;
                while auth_end < bytes.len() {
                    let b = bytes[auth_end];
                    if b.is_ascii_whitespace()
                        || matches!(b, b'/' | b'?' | b'#' | b'"' | b'\'' | b'<' | b'>' | b'(' | b')' | b'[' | b']' | b'{' | b'}' | b',' | b';')
                        || b < 0x20
                    {
                        break;
                    }
                    auth_end += 1;
                }
                // auth_start/auth_end are ASCII byte offsets inside the URL authority,
                // so they are valid UTF-8 boundaries.
                let authority = &input[auth_start..auth_end];
                if let Some((_, host)) = authority.rsplit_once('@') {
                    out.push_str("://[redacted]@");
                    out.push_str(host);
                    i = auth_end;
                    continue;
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn starts_with_ci(bytes: &[u8], at: usize, needle: &str) -> bool {
    let n = needle.len();
    at + n <= bytes.len() && bytes[at..at + n].eq_ignore_ascii_case(needle.as_bytes())
}

fn boundary_before(bytes: &[u8], at: usize) -> bool {
    at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_')
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn skip_horizontal_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
        i += 1;
    }
    i
}

fn value_end(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace()
            || matches!(b, b'&' | b'\'' | b'"' | b')' | b',' | b';' | b']' | b'}' | b'>' | b'<' | b'\\')
        {
            break;
        }
        i += 1;
    }
    i
}

fn line_end(input: &str, from: usize) -> usize {
    input[from..].find('\n').map(|p| from + p).unwrap_or(input.len())
}

const ASSIGNMENT_KEYS: [&str; 16] = [
    "proxy-authorization",
    "authorization",
    "client_secret",
    "refresh_token",
    "access_token",
    "x-access-token",
    "private_token",
    "api_key",
    "api-key",
    "password",
    "passwd",
    "secret",
    "apikey",
    "token",
    "auth",
    "key",
];

const TOKEN_PREFIXES: [&str; 7] = [
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "glpat-",
];

fn match_authorization_header(input: &str, i: usize) -> Option<(usize, String)> {
    let bytes = input.as_bytes();
    // Match "Authorization" or "Proxy-Authorization" followed by ':'.
    let name_len = if starts_with_ci(bytes, i, "proxy-authorization") {
        "proxy-authorization".len()
    } else if starts_with_ci(bytes, i, "authorization") {
        "authorization".len()
    } else {
        return None;
    };
    let colon = skip_horizontal_ws(bytes, i + name_len);
    if colon >= bytes.len() || bytes[colon] != b':' {
        return None;
    }
    let end = line_end(input, colon + 1);
    let mut consumed_end = end;
    while consumed_end > colon + 1 && bytes[consumed_end - 1] == b'\r' {
        consumed_end -= 1;
    }
    let replacement = format!("{} [redacted]", &input[i..=colon]);
    Some((consumed_end - i, replacement))
}

fn match_bearer(input: &str, i: usize) -> Option<(usize, String)> {
    let bytes = input.as_bytes();
    if !starts_with_ci(bytes, i, "bearer") {
        return None;
    }
    let after_word = i + "bearer".len();
    if after_word >= bytes.len() || !matches!(bytes[after_word], b' ' | b'\t') {
        return None;
    }
    let value_start = skip_horizontal_ws(bytes, after_word);
    if value_start >= bytes.len() {
        return None;
    }
    let end = value_end(bytes, value_start);
    if end == value_start {
        return None;
    }
    Some((end - i, "Bearer [redacted]".to_string()))
}

fn match_token_keyword(input: &str, i: usize) -> Option<(usize, String)> {
    let bytes = input.as_bytes();
    if !starts_with_ci(bytes, i, "token") {
        return None;
    }
    let after_word = i + "token".len();
    if after_word >= bytes.len() || !matches!(bytes[after_word], b' ' | b'\t') {
        return None;
    }
    let value_start = skip_horizontal_ws(bytes, after_word);
    if value_start >= bytes.len() {
        return None;
    }
    let end = value_end(bytes, value_start);
    let value = &bytes[value_start..end];
    // Only redact token-looking values so normal prose ("token expired") survives.
    if value.len() < 8 || !value.iter().any(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((end - i, "token [redacted]".to_string()))
}

fn match_assignment(input: &str, i: usize) -> Option<(usize, String)> {
    let bytes = input.as_bytes();
    for key in ASSIGNMENT_KEYS {
        if !starts_with_ci(bytes, i, key) {
            continue;
        }
        let key_end = i + key.len();
        // Do not match inside a longer word (for example "max_token" or "tokens").
        if key_end < bytes.len() && is_word_byte(bytes[key_end]) {
            continue;
        }
        let sep = skip_horizontal_ws(bytes, key_end);
        if sep >= bytes.len() || !matches!(bytes[sep], b'=' | b':') {
            continue;
        }
        let value_start = skip_horizontal_ws(bytes, sep + 1);
        if value_start >= bytes.len() {
            return None;
        }
        let end = value_end(bytes, value_start);
        if end == value_start {
            return None;
        }
        // Leave already-redacted placeholder values untouched.
        if &input[value_start..end] == "[redacted]" {
            return Some((end - i, input[i..end].to_string()));
        }
        let replacement = format!("{}[redacted]", &input[i..value_start]);
        return Some((end - i, replacement));
    }
    None
}

fn match_token_prefix(input: &str, i: usize) -> Option<(usize, String)> {
    let bytes = input.as_bytes();
    for prefix in TOKEN_PREFIXES {
        if !starts_with_ci(bytes, i, prefix) {
            continue;
        }
        let mut end = i + prefix.len();
        while end < bytes.len() && (is_word_byte(bytes[end]) || bytes[end] == b'-') {
            end += 1;
        }
        if end == i + prefix.len() {
            return None;
        }
        return Some((end - i, "[redacted]".to_string()));
    }
    None
}

fn redact_credentials(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < bytes.len() {
        if boundary_before(bytes, i) {
            let matched = match_authorization_header(input, i)
                .or_else(|| match_bearer(input, i))
                .or_else(|| match_token_prefix(input, i))
                .or_else(|| match_assignment(input, i))
                .or_else(|| match_token_keyword(input, i));
            if let Some((consumed, replacement)) = matched {
                out.push_str(&replacement);
                i += consumed;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Truncates output to at most `max_bytes` bytes without splitting a UTF-8 character.
pub fn truncate_output(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_string();
    }
    let mut end = max_bytes.min(input.len());
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… [output truncated]", &input[..end])
}

/// Maps an operation name to a fixed, safe `git …` invocation description.
///
/// The returned text never contains user-supplied arguments, URLs or credentials.
pub fn safe_invocation(command: &str) -> String {
    let c = command.trim().to_ascii_lowercase();
    let mapped = if c.contains("stash pop") || c.contains("pop stash") {
        Some("git stash pop")
    } else if c.contains("stash apply") || c.contains("apply stash") {
        Some("git stash apply")
    } else if c.contains("stash drop") || c.contains("drop stash") {
        Some("git stash drop")
    } else if c.contains("stash diff") || c.contains("stash show") || c.contains("view stash") {
        Some("git stash show -p")
    } else if c.contains("stash") {
        Some("git stash push")
    } else if c.contains("push branch") {
        Some("git push origin <branch>")
    } else if c.contains("publish") {
        Some("git push -u origin <branch>")
    } else if c.contains("push") {
        Some("git push")
    } else if c.contains("pull branch") || c.contains("update branch") || c.contains("pull") {
        Some("git pull --no-edit")
    } else if c.contains("fetch") {
        Some("git fetch --prune")
    } else if c.contains("create branch") || c.contains("new branch") {
        Some("git switch -c <branch>")
    } else if c.contains("rename branch") || c.contains("rename") {
        Some("git branch -m <old> <new>")
    } else if c.contains("delete remote") || c.contains("remove remote branch") {
        Some("git branch -dr <remote>/<branch>")
    } else if c.contains("delete branch") || c.contains("delete") {
        Some("git branch -d <branch>")
    } else if c.contains("set upstream") || c.contains("track branch") || c.contains("track remote") {
        Some("git branch --set-upstream-to=<upstream> <branch>")
    } else if c.contains("switch remote") || c.contains("checkout remote") {
        Some("git switch --track <remote>/<branch>")
    } else if c.contains("switch") || c.contains("checkout") {
        Some("git switch <branch>")
    } else if c.contains("merge") {
        Some("git merge <branch>")
    } else if c.contains("amend") {
        Some("git commit --amend")
    } else if c.contains("commit") {
        Some("git commit")
    } else if c.contains("discard") || c.contains("restore") {
        Some("git restore")
    } else if c.contains("init") {
        Some("git init")
    } else if c.contains("clone") {
        Some("git clone")
    } else if c.contains("tag") {
        Some("git tag")
    } else if c.contains("abort") {
        Some("git merge --abort")
    } else if c.contains("continue") {
        Some("git rebase --continue")
    } else if c.contains("compare") || c.contains("diff") {
        Some("git diff")
    } else {
        None
    };
    if let Some(s) = mapped {
        return s.to_string();
    }
    // Unknown labels are redacted and then reduced to a few lowercase words. No
    // punctuation that could carry a URL, token or shell argument survives this filter.
    let safe = redact_sensitive(command).to_ascii_lowercase();
    let cleaned: String = safe
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || ch.is_ascii_whitespace() { ch } else { ' ' })
        .collect();
    let words: Vec<&str> = cleaned.split_whitespace().take(6).collect();
    let joined: String = words.join(" ");
    let joined = joined.strip_prefix("git ").unwrap_or(&joined);
    if joined.is_empty() {
        "git operation".to_string()
    } else {
        format!("git {}", &joined[..joined.len().min(64)])
    }
}

/// Converts a [`SyncOutcome`] into `(success, redacted-safe description)` for history.
pub fn describe_sync(outcome: &SyncOutcome) -> (bool, String) {
    match outcome {
        SyncOutcome::Success { output } => (true, if output.trim().is_empty() { "Done.".to_string() } else { output.trim().to_string() }),
        SyncOutcome::Conflicts { files, operation, output } => {
            let prefix = match operation {
                Some(op) => format!("{} — ", op.label()),
                None => String::new(),
            };
            let detail = if files.is_empty() {
                if output.trim().is_empty() { "Conflicts need to be resolved.".to_string() } else { output.trim().to_string() }
            } else {
                format!("conflicts in {} file(s): {}", files.len(), files.join(", "))
            };
            (false, format!("{prefix}{detail}"))
        }
        SyncOutcome::Failed { output } => (false, if output.trim().is_empty() { "Git reported an error.".to_string() } else { output.trim().to_string() }),
    }
}

fn strip_nul(input: &str) -> String {
    input.replace('\0', "")
}

/// Records one Git operation using redacted output and a safe invocation summary.
pub fn record_command(db: &Db, repo_path: &Path, command: &str, success: bool, output: &str) -> Result<i64, String> {
    let path_text = strip_nul(&repo_path.display().to_string());
    let repo_name = repo_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| path_text.clone());
    let command = strip_nul(command.trim());
    let invocation = strip_nul(&safe_invocation(&command));
    let clean_output = truncate_output(&redact_sensitive(&strip_nul(output)), MAX_OUTPUT_BYTES);
    db.git_history_add(&path_text, &strip_nul(&repo_name), &command, &invocation, success, &clean_output)
}

/// Records a sync-style Git operation (fetch, pull, push, merge, stash apply/pop).
pub fn record_sync(db: &Db, repo_path: &Path, command: &str, outcome: &SyncOutcome) -> Result<i64, String> {
    let (success, output) = describe_sync(outcome);
    record_command(db, repo_path, command, success, &output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_url_userinfo_and_tokens() {
        let input = "fatal: unable to access 'https://x-access-token:ghp_abcdefghijklmnopqrstuvwxyz0123456789@github.com/owner/repo.git/': 403";
        let out = redact_sensitive(input);
        assert!(!out.contains("ghp_"));
        assert!(!out.contains("x-access-token"));
        assert!(out.contains("https://[redacted]@github.com/owner/repo.git/"));
        assert!(out.contains("403"));

        let tokens = "ghp_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa gho_bbb ghu_ccc ghs_ddd ghr_eee github_pat_11ABCDEFG_xyz";
        let out = redact_sensitive(tokens);
        assert_eq!(out, "[redacted] [redacted] [redacted] [redacted] [redacted] [redacted]");

        let normal = "https://github.com/owner/repo.git and git@github.com:owner/repo.git";
        assert_eq!(redact_sensitive(normal), normal);
    }

    #[test]
    fn redacts_headers_bearers_and_assignments() {
        let header = "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.payload.sig\nnext line";
        let out = redact_sensitive(header);
        assert!(out.contains("Authorization: [redacted]"));
        assert!(!out.contains("eyJhbGciOiJIUzI1NiJ9"));
        assert!(out.contains("next line"));

        let proxy = "proxy-authorization: Basic dXNlcjpwYXNz";
        assert_eq!(redact_sensitive(proxy), "proxy-authorization: [redacted]");

        let bearer = "sent Bearer super-secret-value-1234 to server";
        let out = redact_sensitive(bearer);
        assert!(out.contains("Bearer [redacted]"));
        assert!(!out.contains("super-secret-value-1234"));
        assert!(out.contains("to server"));

        let query = "https://example.test/cb?access_token=abc123&state=ok&client_secret=xyz&api_key=k";
        let out = redact_sensitive(query);
        assert!(out.contains("access_token=[redacted]"));
        assert!(out.contains("state=ok"));
        assert!(out.contains("client_secret=[redacted]"));
        assert!(out.contains("api_key=[redacted]"));
        assert!(!out.contains("abc123") && !out.contains("xyz"));

        let assign = "password=hunter2 token: qwerty123";
        let out = redact_sensitive(assign);
        assert_eq!(out, "password=[redacted] token: [redacted]");

        let prose = "token expired for max_tokens=4096; authentication failed";
        let out = redact_sensitive(prose);
        assert!(out.contains("token expired"));
        assert!(out.contains("max_tokens=4096"));
        assert!(out.contains("authentication failed"));
    }

    #[test]
    fn truncation_is_utf8_safe() {
        let short = "hello";
        assert_eq!(truncate_output(short, 10), "hello");
        let text = "aé日b"; // 1 + 2 + 3 + 1 = 7 bytes
        let out = truncate_output(text, 4);
        assert!(out.starts_with('a'));
        assert!(out.contains("[output truncated]"));
        assert!(out.len() >= 4);
        let none = truncate_output("abc", 0);
        assert!(!none.starts_with('a'));
        assert!(none.contains("truncated"));
    }

    #[test]
    fn safe_invocations_never_contain_arguments() {
        assert_eq!(safe_invocation("Fetch"), "git fetch --prune");
        assert_eq!(safe_invocation("Push branch"), "git push origin <branch>");
        assert_eq!(safe_invocation("Publish branch"), "git push -u origin <branch>");
        assert_eq!(safe_invocation("Pop stash"), "git stash pop");
        assert_eq!(safe_invocation("Create branch"), "git switch -c <branch>");
        assert_eq!(safe_invocation("Set upstream"), "git branch --set-upstream-to=<upstream> <branch>");
        assert_eq!(safe_invocation("Commit"), "git commit");
        let unknown = safe_invocation("Custom https://user:ghp_secret123456@github.com/x?token=abc");
        assert!(!unknown.contains("ghp_"));
        assert!(!unknown.contains("secret123456"));
        assert!(!unknown.contains("://"));
        assert!(!unknown.contains('@'));
        assert!(!unknown.contains('='));
        assert!(unknown.starts_with("git "));
        assert_eq!(safe_invocation("***"), "git operation");
    }

    #[test]
    fn describe_sync_reports_conflicts_as_failure() {
        let ok = SyncOutcome::Success { output: "Already up to date.".into() };
        assert_eq!(describe_sync(&ok), (true, "Already up to date.".to_string()));
        let conflicts = SyncOutcome::Conflicts { files: vec!["a.rs".into(), "b.rs".into()], operation: None, output: String::new() };
        let (success, text) = describe_sync(&conflicts);
        assert!(!success);
        assert!(text.contains("2 file(s)"));
        assert!(text.contains("a.rs"));
        let failed = SyncOutcome::Failed { output: "fatal: denied".into() };
        assert_eq!(describe_sync(&failed), (false, "fatal: denied".to_string()));
    }

    #[test]
    fn record_command_redacts_and_roundtrips() {
        let db = Db::open_in_memory().unwrap();
        let path = Path::new("C:/src/project");
        let id = record_command(
            &db,
            path,
            "Fetch",
            false,
            "fatal: https://x-access-token:ghp_abcdefghijklmnopqrstuvwxyz0123456789@github.com/o/r.git\nAuthorization: Bearer abcdef123456",
        )
        .unwrap();
        let row = db.git_history_get(id).unwrap();
        assert_eq!(row.repo_name, "project");
        assert_eq!(row.repo_path, "C:/src/project");
        assert_eq!(row.command, "Fetch");
        assert_eq!(row.invocation, "git fetch --prune");
        assert!(!row.success);
        assert!(!row.output.contains("ghp_"));
        assert!(!row.output.contains("abcdef123456"));
        assert!(row.output.contains("https://[redacted]@github.com/o/r.git"));

        let sync = SyncOutcome::Conflicts { files: vec!["src/lib.rs".into()], operation: None, output: String::new() };
        let id2 = record_sync(&db, Path::new("D:/work/repo"), "Merge branch", &sync).unwrap();
        let row2 = db.git_history_get(id2).unwrap();
        assert!(!row2.success);
        assert!(row2.output.contains("src/lib.rs"));
        assert_eq!(row2.invocation, "git merge <branch>");

        let list = db.git_history_list(10, "project", "failed");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, id);
    }
}

//! Small shared helpers: paths, time formatting, text utilities and fuzzy matching.

use chrono::{DateTime, Local, TimeZone, Utc};
use std::path::PathBuf;

/// Returns the per-user data directory for Patchwork, creating it if necessary.
pub fn data_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("Patchwork");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn db_path() -> PathBuf {
    data_dir().join("patchwork.db")
}

pub fn deep_link_inbox() -> PathBuf {
    data_dir().join("deeplink.txt")
}

pub fn format_timestamp(ts: i64) -> String {
    match Utc.timestamp_opt(ts, 0).single() {
        Some(dt) => {
            let local: DateTime<Local> = dt.into();
            local.format("%b %d, %Y").to_string()
        }
        None => String::from("—"),
    }
}

pub fn format_timestamp_time(ts: i64) -> String {
    match Utc.timestamp_opt(ts, 0).single() {
        Some(dt) => {
            let local: DateTime<Local> = dt.into();
            local.format("%b %d, %Y %H:%M").to_string()
        }
        None => String::from("—"),
    }
}

pub fn relative_time(ts: i64, now: i64) -> String {
    let d = now - ts;
    if d < 0 {
        return "just now".into();
    }
    let minutes = d / 60;
    let hours = d / 3600;
    let days = d / 86400;
    if d < 60 {
        "just now".into()
    } else if minutes < 60 {
        format!("{minutes}m ago")
    } else if hours < 24 {
        format!("{hours}h ago")
    } else if days < 30 {
        format!("{days}d ago")
    } else if days < 365 {
        format!("{}mo ago", days / 30)
    } else {
        format!("{}y ago", days / 365)
    }
}

pub fn relative_time_now(ts: i64) -> String {
    relative_time(ts, Utc::now().timestamp())
}

pub fn parse_iso(date: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(date).ok().map(|d| d.with_timezone(&Utc))
}

pub fn format_number(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1000.0)
    } else {
        n.to_string()
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

pub fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

/// Case-insensitive subsequence fuzzy match. Returns a score (higher is better) when every
/// character of `needle` appears in order in `haystack`.
pub fn fuzzy_match(needle: &str, haystack: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let needle_l: Vec<char> = needle.to_lowercase().chars().collect();
    let hay: Vec<char> = haystack.chars().collect();
    let hay_l: Vec<char> = haystack.to_lowercase().chars().collect();
    if needle_l.len() > hay_l.len() {
        return None;
    }
    let mut score = 0i32;
    let mut ni = 0usize;
    let mut last_match: Option<usize> = None;
    for (hi, hc) in hay_l.iter().enumerate() {
        if ni >= needle_l.len() {
            break;
        }
        if *hc == needle_l[ni] {
            let consecutive = last_match.map(|l| l + 1 == hi).unwrap_or(false);
            score += if consecutive { 12 } else { 4 };
            let prev_sep = hi == 0 || matches!(hay.get(hi.saturating_sub(1)), Some(' ') | Some('/') | Some('-') | Some('_') | Some('.'));
            if prev_sep {
                score += 10;
            }
            last_match = Some(hi);
            ni += 1;
        }
    }
    if ni == needle_l.len() {
        // Prefer shorter haystacks and earlier matches.
        score -= (hay.len() as i32) / 6;
        score -= last_match.unwrap_or(0) as i32 / 4;
        Some(score)
    } else {
        None
    }
}

/// Filter a list of items by a fuzzy query, returning matches sorted by score.
pub fn fuzzy_filter<'a, T, F>(items: &'a [T], query: &str, mut key: F) -> Vec<&'a T>
where
    F: FnMut(&T) -> &str,
{
    if query.trim().is_empty() {
        return items.iter().collect();
    }
    let mut scored: Vec<(i32, &T)> = items
        .iter()
        .filter_map(|item| fuzzy_match(query.trim(), key(item)).map(|s| (s, item)))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));
    scored.into_iter().map(|(_, i)| i).collect()
}

pub fn pluralize(n: usize, singular: &str, plural: &str) -> String {
    if n == 1 {
        format!("{n} {singular}")
    } else {
        format!("{n} {plural}")
    }
}

/// Opens a URL in the default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    open::that(url).map_err(|e| format!("Could not open browser: {e}"))
}

/// Opens a local path with the Windows shell (file or folder).
pub fn open_path(path: &std::path::Path) -> Result<(), String> {
    open::that(path).map_err(|e| format!("Could not open path: {e}"))
}

/// Reveals a path in Windows File Explorer.
pub fn reveal_in_explorer(path: &std::path::Path) -> Result<(), String> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if path.is_dir() {
        std::process::Command::new("explorer.exe")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open File Explorer: {e}"))
    } else {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open File Explorer: {e}"))
    }
}

/// Resolves an executable on PATH or at an absolute location.
pub fn find_executable(name: &str) -> Option<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let p = PathBuf::from(name);
    if p.is_absolute() && p.exists() {
        return Some(p);
    }
    let candidates: Vec<String> = if cfg!(windows) {
        vec![name.to_string(), format!("{name}.exe"), format!("{name}.cmd"), format!("{name}.bat")]
    } else {
        vec![name.to_string()]
    };
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for cand in &candidates {
            let full = dir.join(cand);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_match_handles_subsequences_and_misses() {
        assert!(fuzzy_match("gh", "GitHub").is_some());
        assert!(fuzzy_match("xyz", "GitHub").is_none());
        assert!(fuzzy_match("", "anything").is_some());
        let a = fuzzy_match("repo", "repositories").unwrap();
        let b = fuzzy_match("repo", "my-repo-list").unwrap();
        assert!(a > 0 && b > 0);
    }

    #[test]
    fn relative_time_units() {
        assert_eq!(relative_time(1000, 1030), "just now");
        assert_eq!(relative_time(1000, 1120), "2m ago");
        assert_eq!(relative_time(0, 7200), "2h ago");
        assert_eq!(relative_time(0, 86400 * 3), "3d ago");
    }

    #[test]
    fn number_formatting() {
        assert_eq!(format_number(999), "999");
        assert_eq!(format_number(1500), "1.5k");
        assert_eq!(format_number(2_400_000), "2.4M");
        assert_eq!(format_bytes(1536), "1.5 KB");
    }
}

//! Pure pull-request review helpers: unified diff parsing with line anchors, pending review
//! comments and suggested-change formatting.

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLineKind {
    Hunk,
    Meta,
    Added,
    Removed,
    Context,
}

/// One line of a unified diff with its old/new file line numbers for review comment anchors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_line: Option<u64>,
    pub new_line: Option<u64>,
    /// Line text without the leading diff marker.
    pub content: String,
    /// Original diff line, used for display of meta/hunk lines.
    pub raw: String,
}

impl DiffLine {
    /// The GitHub `side` and line number for a comment on this diff line, if commentable.
    /// Added and context lines use the new file (RIGHT); removed lines use the old file (LEFT).
    pub fn anchor(&self) -> Option<(u64, &'static str)> {
        match self.kind {
            DiffLineKind::Added | DiffLineKind::Context => self.new_line.map(|n| (n, "RIGHT")),
            DiffLineKind::Removed => self.old_line.map(|n| (n, "LEFT")),
            DiffLineKind::Hunk | DiffLineKind::Meta => None,
        }
    }
}

/// Parses a GitHub unified diff patch into lines with old/new line numbers.
pub fn parse_patch(patch: &str) -> Vec<DiffLine> {
    let mut out = Vec::new();
    let mut old_line = 0u64;
    let mut new_line = 0u64;
    let mut in_hunk = false;
    for raw in patch.lines() {
        if raw.starts_with("@@") {
            if let Some((o, n)) = parse_hunk_header(raw) {
                old_line = o;
                new_line = n;
            }
            in_hunk = true;
            out.push(DiffLine {
                kind: DiffLineKind::Hunk,
                old_line: None,
                new_line: None,
                content: raw.to_string(),
                raw: raw.to_string(),
            });
            continue;
        }
        if raw.starts_with("diff --git")
            || raw.starts_with("index ")
            || raw.starts_with("--- ")
            || raw.starts_with("+++ ")
            || raw.starts_with("new file mode")
            || raw.starts_with("deleted file mode")
            || raw.starts_with("similarity index")
            || raw.starts_with("rename from")
            || raw.starts_with("rename to")
            || raw.starts_with("\\ No newline")
        {
            out.push(DiffLine {
                kind: DiffLineKind::Meta,
                old_line: None,
                new_line: None,
                content: raw.to_string(),
                raw: raw.to_string(),
            });
            continue;
        }
        if !in_hunk {
            out.push(DiffLine {
                kind: DiffLineKind::Meta,
                old_line: None,
                new_line: None,
                content: raw.to_string(),
                raw: raw.to_string(),
            });
            continue;
        }
        if let Some(rest) = raw.strip_prefix('+') {
            out.push(DiffLine {
                kind: DiffLineKind::Added,
                old_line: None,
                new_line: Some(new_line),
                content: rest.to_string(),
                raw: raw.to_string(),
            });
            new_line += 1;
        } else if let Some(rest) = raw.strip_prefix('-') {
            out.push(DiffLine {
                kind: DiffLineKind::Removed,
                old_line: Some(old_line),
                new_line: None,
                content: rest.to_string(),
                raw: raw.to_string(),
            });
            old_line += 1;
        } else {
            let content = raw.strip_prefix(' ').unwrap_or(raw).to_string();
            out.push(DiffLine {
                kind: DiffLineKind::Context,
                old_line: Some(old_line),
                new_line: Some(new_line),
                content,
                raw: raw.to_string(),
            });
            old_line += 1;
            new_line += 1;
        }
    }
    out
}

fn parse_hunk_header(line: &str) -> Option<(u64, u64)> {
    let mut parts = line.split_whitespace();
    let _at = parts.next()?;
    let old = parts.next()?;
    let new = parts.next()?;
    let old = old.strip_prefix('-')?;
    let new = new.strip_prefix('+')?;
    let old_start = old.split(',').next()?.parse::<u64>().ok()?;
    let new_start = new.split(',').next()?.parse::<u64>().ok()?;
    Some((old_start, new_start))
}

/// A draft inline comment kept in the pending review batch until the review is submitted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReviewComment {
    pub path: String,
    pub line: u64,
    pub start_line: Option<u64>,
    pub side: String,
    pub body: String,
    pub suggestion: bool,
}

impl PendingReviewComment {
    /// The final Markdown body sent to GitHub. Suggested changes are wrapped in a suggestion
    /// block unless the author already wrote one.
    pub fn rendered_body(&self) -> String {
        if self.suggestion {
            wrap_suggestion(&self.body)
        } else {
            self.body.trim().to_string()
        }
    }

    /// JSON item for the `comments` array of the GitHub create-review API.
    pub fn to_json(&self) -> Value {
        let start = normalize_start_line(self.start_line, self.line);
        let mut item = json!({
            "path": self.path,
            "line": self.line,
            "side": self.side,
            "body": self.rendered_body(),
        });
        if let Some(s) = start {
            item["start_line"] = json!(s);
            item["start_side"] = json!(self.side);
        }
        item
    }
}

/// Wraps replacement text in a Markdown suggested-change block.
pub fn wrap_suggestion(body: &str) -> String {
    let trimmed = body.trim_end_matches(['\r', '\n']);
    if trimmed.trim_start().starts_with("```suggestion") {
        return trimmed.to_string();
    }
    let fence = if trimmed.contains("```") { "~~~" } else { "```" };
    format!("{fence}suggestion\n{trimmed}\n{fence}")
}

/// A valid multi-line range start must be at least 1 and before the end line. If the author gave a
/// line at or after the end, ignore the range instead of sending an invalid payload.
pub fn normalize_start_line(start: Option<u64>, end: u64) -> Option<u64> {
    start.filter(|s| *s >= 1 && *s < end)
}

pub fn parse_start_line(input: &str, end: u64) -> Option<u64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    trimmed.parse::<u64>().ok().and_then(|v| normalize_start_line(Some(v), end))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "@@ -10,4 +10,5 @@ fn main() {\n context\n-old line\n+new line\n+another\n last\n";

    #[test]
    fn parse_patch_tracks_old_and_new_lines() {
        let lines = parse_patch(PATCH);
        assert_eq!(lines[0].kind, DiffLineKind::Hunk);
        let context = lines.iter().find(|l| l.content == "context").unwrap();
        assert_eq!(context.kind, DiffLineKind::Context);
        assert_eq!(context.old_line, Some(10));
        assert_eq!(context.new_line, Some(10));
        let removed = lines.iter().find(|l| l.content == "old line").unwrap();
        assert_eq!(removed.kind, DiffLineKind::Removed);
        assert_eq!(removed.old_line, Some(11));
        assert_eq!(removed.anchor(), Some((11, "LEFT")));
        let added = lines.iter().find(|l| l.content == "new line").unwrap();
        assert_eq!(added.kind, DiffLineKind::Added);
        assert_eq!(added.new_line, Some(11));
        assert_eq!(added.anchor(), Some((11, "RIGHT")));
        let another = lines.iter().find(|l| l.content == "another").unwrap();
        assert_eq!(another.new_line, Some(12));
        let last = lines.iter().find(|l| l.content == "last").unwrap();
        assert_eq!(last.old_line, Some(12));
        assert_eq!(last.new_line, Some(13));
    }

    #[test]
    fn parse_patch_keeps_meta_lines_out_of_anchors() {
        let lines = parse_patch("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-a\n+b\n");
        assert_eq!(lines[0].kind, DiffLineKind::Meta);
        assert_eq!(lines[0].anchor(), None);
        assert_eq!(lines.iter().filter(|l| l.kind == DiffLineKind::Added).count(), 1);
    }

    #[test]
    fn suggestion_is_wrapped_once() {
        let wrapped = wrap_suggestion("let x = 2;");
        assert_eq!(wrapped, "```suggestion\nlet x = 2;\n```");
        assert_eq!(wrap_suggestion(&wrapped), wrapped);
        let with_backticks = wrap_suggestion("```\ncode\n```");
        assert!(with_backticks.starts_with("~~~suggestion"));
    }

    #[test]
    fn pending_comment_json_includes_range_and_suggestion() {
        let comment = PendingReviewComment {
            path: "src/main.rs".into(),
            line: 12,
            start_line: Some(10),
            side: "RIGHT".into(),
            body: "let y = 3;".into(),
            suggestion: true,
        };
        let json = comment.to_json();
        assert_eq!(json["line"], 12);
        assert_eq!(json["start_line"], 10);
        assert_eq!(json["start_side"], "RIGHT");
        assert_eq!(json["body"], "```suggestion\nlet y = 3;\n```");
    }

    #[test]
    fn invalid_or_missing_start_line_is_ignored() {
        assert_eq!(normalize_start_line(Some(12), 12), None);
        assert_eq!(normalize_start_line(Some(0), 5), None);
        assert_eq!(normalize_start_line(Some(4), 5), Some(4));
        assert_eq!(parse_start_line("", 5), None);
        assert_eq!(parse_start_line("3", 5), Some(3));
        assert_eq!(parse_start_line("7", 5), None);
    }
}

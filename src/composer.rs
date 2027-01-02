//! Shared multi-line Markdown composer state and local attachment helpers.
//!
//! The text editor widget keeps its cursor and focus inside `text_editor::Content`, which is not
//! `Clone`. Modal forms stay `Clone` for the closing animation, so the live content lives on
//! `App` and is synced back to the form's Markdown string after every edit.

use iced::widget::text_editor;
use std::path::Path;

pub const MIN_HEIGHT: f32 = 110.0;
pub const MAX_HEIGHT: f32 = 320.0;
pub const DEFAULT_HEIGHT: f32 = 190.0;
const MAX_TEXT_ATTACHMENT_BYTES: u64 = 128 * 1024;

/// A file dropped or picked into the composer. The Markdown snippet is inserted into the body so
/// submitting sends it with the issue or pull request; the chip only tracks the local file for
/// display and removal.
#[derive(Clone, Debug)]
pub struct ComposerAttachment {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub insertion: String,
}

pub struct ComposerState {
    pub content: text_editor::Content,
    pub preview: bool,
    pub height: f32,
    pub attachments: Vec<ComposerAttachment>,
    pub drop_hover: bool,
}

impl Default for ComposerState {
    fn default() -> Self {
        ComposerState {
            content: text_editor::Content::new(),
            preview: false,
            height: DEFAULT_HEIGHT,
            attachments: Vec::new(),
            drop_hover: false,
        }
    }
}

impl ComposerState {
    /// Starts a fresh compose session for a modal form with existing body text.
    pub fn reset(&mut self, text: &str) {
        self.content = text_editor::Content::with_text(text);
        self.preview = false;
        self.height = DEFAULT_HEIGHT;
        self.attachments.clear();
        self.drop_hover = false;
    }

    pub fn set_text(&mut self, text: &str) {
        if self.content.text() != text {
            self.content = text_editor::Content::with_text(text);
        }
    }

    pub fn text(&self) -> String {
        self.content.text()
    }

    /// Appends an attachment's Markdown at the end of the current body.
    pub fn append_attachment(&mut self, attachment: ComposerAttachment) -> String {
        let mut text = self.content.text();
        let insertion = attachment.insertion.clone();
        if !text.trim().is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        if !text.trim().is_empty() {
            text.push('\n');
        }
        text.push_str(&insertion);
        self.content = text_editor::Content::with_text(&text);
        self.attachments.push(attachment);
        text
    }

    /// Removes a tracked attachment and its inserted Markdown from the body.
    pub fn remove_attachment(&mut self, index: usize) -> Option<String> {
        if index >= self.attachments.len() {
            return None;
        }
        let attachment = self.attachments.remove(index);
        let text = self.content.text();
        let updated = remove_snippet(&text, &attachment.insertion);
        self.content = text_editor::Content::with_text(&updated);
        Some(updated)
    }
}

fn remove_snippet(text: &str, insertion: &str) -> String {
    if insertion.is_empty() {
        return text.to_string();
    }
    let removed = text.replacen(insertion, "", 1);
    removed.trim_end().to_string()
}

/// True for file extensions whose contents can be inserted as a fenced code block.
pub fn is_text_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "txt"
            | "md"
            | "markdown"
            | "mdx"
            | "rs"
            | "py"
            | "js"
            | "jsx"
            | "ts"
            | "tsx"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "xml"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "sql"
            | "sh"
            | "bash"
            | "zsh"
            | "ps1"
            | "bat"
            | "cmd"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "java"
            | "kt"
            | "go"
            | "rb"
            | "php"
            | "cs"
            | "ini"
            | "cfg"
            | "conf"
            | "log"
            | "csv"
            | "tsv"
            | "lock"
            | "dockerfile"
            | "gitignore"
            | "env"
    )
}

fn fence_language(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "rs" => "rust",
        "py" => "python",
        "js" | "jsx" => "javascript",
        "ts" | "tsx" => "typescript",
        "md" | "markdown" | "mdx" => "markdown",
        "yml" => "yaml",
        "sh" | "bash" | "zsh" => "bash",
        "ps1" => "powershell",
        "bat" | "cmd" => "bat",
        "html" | "htm" => "html",
        "cpp" => "cpp",
        "cs" => "csharp",
        "rb" => "ruby",
        "kt" => "kotlin",
        _ => "",
    }
}

fn fence_for(content: &str) -> &'static str {
    if content.contains("```") {
        "~~~~"
    } else {
        "```"
    }
}

/// Builds Markdown for a dropped or picked file. Text files become a fenced code block with the
/// filename; other files become a Markdown link to their local path.
pub fn attachment_markdown(file_name: &str, display_path: &str, size: u64, text: Option<&str>) -> String {
    match text {
        Some(content) => {
            let ext = Path::new(file_name).extension().and_then(|e| e.to_str()).unwrap_or("");
            let fence = fence_for(content);
            let lang = fence_language(ext);
            let mut out = format!("**{file_name}**\n{fence}{lang}\n");
            out.push_str(content.trim_end_matches(['\r', '\n']));
            out.push('\n');
            out.push_str(fence);
            out
        }
        None => {
            let link_path = display_path.replace('\\', "/");
            let label = format!("{file_name} ({})", crate::util::format_bytes(size));
            format!("[{label}](<{link_path}>)")
        }
    }
}

/// Reads a local file into a [`ComposerAttachment`]. Text files are capped at 128 KiB; larger
/// text files and binary files fall back to a path link.
pub fn read_attachment(path: &Path) -> Result<ComposerAttachment, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    if meta.is_dir() {
        return Err("Folders cannot be attached. Drop a file instead.".into());
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "file".into());
    let size = meta.len();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let display_path = path.display().to_string();
    let text = if is_text_extension(ext) && size <= MAX_TEXT_ATTACHMENT_BYTES {
        std::fs::read_to_string(path).ok()
    } else {
        None
    };
    let insertion = attachment_markdown(&name, &display_path, size, text.as_deref());
    Ok(ComposerAttachment { name, path: display_path, size, insertion })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_attachment_builds_fenced_code_block() {
        let md = attachment_markdown("notes.md", "C:/tmp/notes.md", 12, Some("hello\nworld\n"));
        assert!(md.starts_with("**notes.md**\n```markdown\nhello\nworld\n```"));
        assert!(!md.contains("C:/tmp/notes.md"));
    }

    #[test]
    fn text_with_backticks_uses_longer_fence() {
        let md = attachment_markdown("snippet.txt", "x", 20, Some("```\ncode\n```"));
        assert!(md.contains("~~~~"));
        assert!(md.contains("```\ncode\n```"));
    }

    #[test]
    fn binary_attachment_becomes_link() {
        let md = attachment_markdown("logo.png", r"C:\tmp\logo.png", 2048, None);
        assert!(md.starts_with("[logo.png ("));
        assert!(md.contains("<C:/tmp/logo.png>"));
    }

    #[test]
    fn append_and_remove_attachment_round_trip() {
        let mut composer = ComposerState::default();
        composer.reset("Body");
        let attachment = ComposerAttachment {
            name: "a.txt".into(),
            path: "a.txt".into(),
            size: 2,
            insertion: "**a.txt**\n```\nhi\n```".into(),
        };
        let text = composer.append_attachment(attachment);
        assert!(text.starts_with("Body\n\n**a.txt**"));
        assert_eq!(composer.attachments.len(), 1);
        let text = composer.remove_attachment(0).unwrap();
        assert_eq!(text, "Body");
        assert!(composer.attachments.is_empty());
    }
}

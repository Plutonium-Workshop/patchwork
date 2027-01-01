//! Syntax highlighting built on `syntect` (pure Rust `fancy-regex` engine). Used for the
//! read-only code viewer, diff/compare views and the integrated editor's live highlighter.

use iced::advanced::text::highlighter::Format;
use iced::advanced::text::Highlighter;
use iced::{Color, Font};
use std::ops::Range;
use std::sync::LazyLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::{HighlightState, Theme, ThemeSet};
use syntect::parsing::{ParseState, SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static THEMES: LazyLock<ThemeSet> = LazyLock::new(ThemeSet::load_defaults);

pub fn syntax_set() -> &'static SyntaxSet {
    &SYNTAXES
}

pub fn theme(dark: bool) -> &'static Theme {
    let name = if dark { "base16-ocean.dark" } else { "InspiredGitHub" };
    THEMES
        .themes
        .get(name)
        .or_else(|| THEMES.themes.values().next())
        .expect("syntect ships default themes")
}

pub fn rgb_color(c: syntect::highlighting::Color) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

/// Finds the syntax definition for a path by file name or extension.
pub fn syntax_for_path(path: &str) -> &'static SyntaxReference {
    let ss = syntax_set();
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let lower = file.to_ascii_lowercase();
    match lower.as_str() {
        "dockerfile" => {
            if let Some(s) = ss.find_syntax_by_extension("Dockerfile") {
                return s;
            }
        }
        "makefile" | "gnumakefile" => {
            if let Some(s) = ss.find_syntax_by_extension("Makefile") {
                return s;
            }
        }
        "cmakelists.txt" => {
            if let Some(s) = ss.find_syntax_by_extension("CMake") {
                return s;
            }
        }
        _ => {}
    }
    if let Some((_, ext)) = file.rsplit_once('.') {
        if let Some(s) = ss.find_syntax_by_extension(ext) {
            return s;
        }
        let lower_ext = ext.to_ascii_lowercase();
        if let Some(s) = ss.find_syntax_by_extension(&lower_ext) {
            return s;
        }
    }
    ss.find_syntax_plain_text()
}

/// The display name of the syntax (e.g. "Rust") for a path.
pub fn language_name(path: &str) -> &'static str {
    syntax_for_path(path).name.as_str()
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyledSpan {
    pub text: String,
    pub color: Color,
}

/// Highlights a whole document. Returns one entry per line, each a list of colored spans.
pub fn highlight_document(code: &str, path_hint: &str, dark: bool) -> Vec<Vec<StyledSpan>> {
    let syntax = syntax_for_path(path_hint);
    let ss = syntax_set();
    let mut hl = HighlightLines::new(syntax, theme(dark));
    let mut lines = Vec::new();
    for line in LinesWithEndings::from(code) {
        let trimmed = line.trim_end_matches(['\r', '\n']);
        let ranges = hl.highlight_line(trimmed, ss).unwrap_or_default();
        let spans: Vec<StyledSpan> = ranges
            .into_iter()
            .map(|(style, text)| StyledSpan { text: text.to_string(), color: rgb_color(style.foreground) })
            .collect();
        lines.push(spans);
    }
    if lines.is_empty() {
        lines.push(Vec::new());
    }
    lines
}

/// The color used for a given character offset inside one highlighted line of `highlight_document`.
pub fn color_at_offset(spans: &[StyledSpan], offset: usize) -> Option<Color> {
    let mut pos = 0;
    for span in spans {
        let next = pos + span.text.len();
        if offset >= pos && offset < next {
            return Some(span.color);
        }
        pos = next;
    }
    None
}

// ---------- iced TextEditor highlighter ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HighlightSettings {
    pub path_hint: String,
    pub dark: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TokenColor(pub Color);

/// Stateful, line-by-line highlighter for `iced::widget::text_editor`. It keeps a snapshot
/// of the syntect state after each line so edits in the middle of a file keep multi-line
/// constructs (block comments, strings) highlighted correctly from the edited line onward.
pub struct SyntaxHighlighter {
    syntax: &'static SyntaxReference,
    theme: &'static Theme,
    settings: HighlightSettings,
    states: Vec<(HighlightState, ParseState)>,
    line: usize,
}

impl SyntaxHighlighter {
    fn rebuild(&mut self) {
        self.syntax = syntax_for_path(&self.settings.path_hint);
        self.theme = theme(self.settings.dark);
        self.states.clear();
        self.line = 0;
    }
}

impl Highlighter for SyntaxHighlighter {
    type Settings = HighlightSettings;
    type Highlight = TokenColor;
    type Iterator<'a>
        = Box<dyn Iterator<Item = (Range<usize>, TokenColor)> + 'a>
    where
        Self: 'a;

    fn new(settings: &Self::Settings) -> Self {
        let mut h = SyntaxHighlighter {
            syntax: syntax_for_path(&settings.path_hint),
            theme: theme(settings.dark),
            settings: settings.clone(),
            states: Vec::new(),
            line: 0,
        };
        h.rebuild();
        h
    }

    fn update(&mut self, new_settings: &Self::Settings) {
        if &self.settings != new_settings {
            self.settings = new_settings.clone();
            self.rebuild();
        }
    }

    fn change_line(&mut self, line: usize) {
        self.states.truncate(line);
        self.line = line;
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let ss = syntax_set();
        let mut hl = match self.line.checked_sub(1).and_then(|i| self.states.get(i)) {
            Some((hs, ps)) => HighlightLines::from_state(self.theme, hs.clone(), ps.clone()),
            None => HighlightLines::new(self.syntax, self.theme),
        };
        let ranges = hl.highlight_line(line, ss).unwrap_or_default();
        let state = hl.state();
        if self.line < self.states.len() {
            self.states[self.line] = state;
        } else {
            self.states.push(state);
        }
        self.line += 1;

        let mut out: Vec<(Range<usize>, TokenColor)> = Vec::with_capacity(ranges.len());
        let mut offset = 0usize;
        for (style, text) in ranges {
            let len = text.len();
            if len > 0 {
                out.push((offset..offset + len, TokenColor(rgb_color(style.foreground))));
            }
            offset += len;
        }
        Box::new(out.into_iter())
    }

    fn current_line(&self) -> usize {
        self.line
    }
}

/// Converts a highlighter token into the format iced renders with.
pub fn token_format(highlight: &TokenColor, _theme: &iced::Theme) -> Format<Font> {
    Format {
        color: Some(highlight.0),
        font: Some(Font::with_name(crate::theme::FONT_MONO)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_code_is_highlighted_with_multiple_colors() {
        let code = "fn main() {\n    // comment\n    let x = \"hello\";\n    println!(\"{x}\");\n}\n";
        let lines = highlight_document(code, "src/main.rs", true);
        assert_eq!(lines.len(), 5);
        let all_colors: std::collections::HashSet<u32> = lines
            .iter()
            .flat_map(|l| l.iter())
            .map(|s| crate::theme::color_to_u32(s.color))
            .collect();
        assert!(all_colors.len() >= 3, "expected several token colors, got {all_colors:?}");
        let reconstructed: String = lines.iter().map(|l| l.iter().map(|s| s.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n");
        assert!(reconstructed.contains("let x = \"hello\";"));
    }

    #[test]
    fn unknown_extension_falls_back_to_plain_text() {
        let syntax = syntax_for_path("file.unknownext");
        assert!(syntax.name.to_lowercase().contains("plain"));
        let lines = highlight_document("hello\nworld", "notes.xyz", true);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn highlighter_tracks_multiline_state() {
        use syntect::util::LinesWithEndings;
        let code = "/* start\nstill comment\n*/\nfn after() {}\n";
        let syntax = syntax_for_path("a.rs");
        let mut hl = HighlightLines::new(syntax, theme(true));
        let mut per_line = Vec::new();
        for line in LinesWithEndings::from(code) {
            let ranges = hl.highlight_line(line.trim_end(), syntax_set()).unwrap();
            per_line.push(ranges.iter().map(|(s, _)| crate::theme::color_to_u32(rgb_color(s.foreground))).collect::<Vec<_>>());
        }
        // "still comment" is inside the block comment: same first color as "/* start".
        assert_eq!(per_line[0][0], per_line[1][0]);
        // "fn after" differs from the comment color.
        assert_ne!(per_line[3][0], per_line[1][0]);
    }
}

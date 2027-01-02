//! Application settings: persisted as JSON in the local database.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    PatchworkDark,
    Midnight,
    Graphite,
    PatchworkLight,
    System,
}

impl ThemeChoice {
    pub const ALL: [ThemeChoice; 5] = [
        ThemeChoice::PatchworkDark,
        ThemeChoice::Midnight,
        ThemeChoice::Graphite,
        ThemeChoice::PatchworkLight,
        ThemeChoice::System,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::PatchworkDark => "Patchwork Dark",
            ThemeChoice::Midnight => "Midnight",
            ThemeChoice::Graphite => "Graphite",
            ThemeChoice::PatchworkLight => "Patchwork Light",
            ThemeChoice::System => "Follow Windows",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ThemeChoice::PatchworkDark => "patchwork_dark",
            ThemeChoice::Midnight => "midnight",
            ThemeChoice::Graphite => "graphite",
            ThemeChoice::PatchworkLight => "patchwork_light",
            ThemeChoice::System => "system",
        }
    }

    pub fn from_key(key: &str) -> Option<ThemeChoice> {
        ThemeChoice::ALL.into_iter().find(|t| t.key() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentChoice {
    Mint,
    Sky,
    Violet,
    Amber,
    Rose,
}

impl AccentChoice {
    pub const ALL: [AccentChoice; 5] = [
        AccentChoice::Mint,
        AccentChoice::Sky,
        AccentChoice::Violet,
        AccentChoice::Amber,
        AccentChoice::Rose,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccentChoice::Mint => "Mint",
            AccentChoice::Sky => "Sky",
            AccentChoice::Violet => "Violet",
            AccentChoice::Amber => "Amber",
            AccentChoice::Rose => "Rose",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            AccentChoice::Mint => "mint",
            AccentChoice::Sky => "sky",
            AccentChoice::Violet => "violet",
            AccentChoice::Amber => "amber",
            AccentChoice::Rose => "rose",
        }
    }

    pub fn from_key(key: &str) -> Option<AccentChoice> {
        AccentChoice::ALL.into_iter().find(|a| a.key() == key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeMethod {
    Merge,
    Squash,
    Rebase,
}

impl MergeMethod {
    pub const ALL: [MergeMethod; 3] = [MergeMethod::Merge, MergeMethod::Squash, MergeMethod::Rebase];

    pub fn label(self) -> &'static str {
        match self {
            MergeMethod::Merge => "Create a merge commit",
            MergeMethod::Squash => "Squash and merge",
            MergeMethod::Rebase => "Rebase and merge",
        }
    }

    pub fn api_value(self) -> &'static str {
        match self {
            MergeMethod::Merge => "merge",
            MergeMethod::Squash => "squash",
            MergeMethod::Rebase => "rebase",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullStrategy {
    Merge,
    Rebase,
    FastForwardOnly,
}

impl PullStrategy {
    pub const ALL: [PullStrategy; 3] = [
        PullStrategy::Merge,
        PullStrategy::Rebase,
        PullStrategy::FastForwardOnly,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PullStrategy::Merge => "Merge (default)",
            PullStrategy::Rebase => "Rebase",
            PullStrategy::FastForwardOnly => "Fast-forward only",
        }
    }
}

/// Every user-configurable setting of Patchwork.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    // Appearance
    pub theme: ThemeChoice,
    pub accent: AccentChoice,
    // Layout
    pub sidebar_visible: bool,
    pub sidebar_width: f32,
    // Editor
    pub editor_font_size: f32,
    pub editor_tab_size: usize,
    pub editor_word_wrap: bool,
    pub editor_show_line_numbers: bool,
    // Terminal
    pub terminal_shell: String,
    pub terminal_font_size: f32,
    // Files & Git
    pub clone_dir: String,
    pub default_branch: String,
    pub pull_strategy: PullStrategy,
    pub merge_method: MergeMethod,
    pub confirm_discard: bool,
    pub external_editor: String,
    pub git_identity_name: String,
    pub git_identity_email: String,
    // Notifications & sync
    pub notifications_enabled: bool,
    pub notification_poll_secs: u64,
    pub auto_fetch_minutes: u64,
    // Behaviour
    pub restore_workspace: bool,
    pub restore_route: bool,
    // GitHub OAuth app client id (public identifier, required for device flow)
    pub oauth_client_id: String,
    // Updates
    pub update_repo: String,
    // Port manager
    pub cloudflared_path: String,
    // Keyboard shortcuts (action id -> binding, e.g. "open_palette" -> "Ctrl+K")
    pub shortcuts: BTreeMap<String, String>,
    // Session
    pub active_account: Option<i64>,
    pub active_workspace: Option<i64>,
    pub last_route: String,
    /// True after the first-run tour is finished or skipped, so it is not shown again.
    pub tutorial_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut shortcuts = BTreeMap::new();
        for (action, binding) in DEFAULT_SHORTCUTS {
            shortcuts.insert(action.to_string(), binding.to_string());
        }
        Settings {
            theme: ThemeChoice::PatchworkDark,
            accent: AccentChoice::Mint,
            sidebar_visible: true,
            sidebar_width: 256.0,
            editor_font_size: 14.0,
            editor_tab_size: 4,
            editor_word_wrap: false,
            editor_show_line_numbers: true,
            terminal_shell: String::new(),
            terminal_font_size: 14.0,
            clone_dir: default_clone_dir(),
            default_branch: "main".into(),
            pull_strategy: PullStrategy::Merge,
            merge_method: MergeMethod::Merge,
            confirm_discard: true,
            external_editor: String::new(),
            git_identity_name: String::new(),
            git_identity_email: String::new(),
            notifications_enabled: true,
            notification_poll_secs: 60,
            auto_fetch_minutes: 10,
            restore_workspace: true,
            restore_route: true,
            oauth_client_id: String::new(),
            update_repo: DEFAULT_UPDATE_REPO.into(),
            cloudflared_path: String::new(),
            shortcuts,
            active_account: None,
            active_workspace: None,
            last_route: String::new(),
            tutorial_done: false,
        }
    }
}

/// Default GitHub repository used for release and background update checks.
pub const DEFAULT_UPDATE_REPO: &str = "Plutonium-Workshop/patchwork";

/// Built-in, remappable shortcuts. Action ids are stable and stored in settings.
pub const DEFAULT_SHORTCUTS: &[(&str, &str)] = &[
    ("open_palette", "Ctrl+K"),
    ("quick_open", "Ctrl+P"),
    ("show_shortcuts", "Ctrl+/"),
    ("toggle_sidebar", "Ctrl+B"),
    ("open_settings", "Ctrl+,"),
    ("refresh", "F5"),
    ("refresh_repo", "Ctrl+R"),
    ("open_repository", "Ctrl+O"),
    ("new_terminal", "Ctrl+Shift+T"),
    ("go_dashboard", "Ctrl+1"),
    ("go_local", "Ctrl+2"),
    ("go_history", "Ctrl+3"),
    ("go_repositories", "Ctrl+4"),
    ("go_issues", "Ctrl+5"),
    ("go_pulls", "Ctrl+6"),
    ("go_notifications", "Ctrl+7"),
    ("go_branches", "Ctrl+Shift+2"),
    ("go_stashes", "Ctrl+Shift+3"),
    ("go_templates", "Ctrl+Shift+4"),
    ("go_cloudflare", "Ctrl+Shift+9"),
    ("local_commit", "Ctrl+Shift+M"),
    ("local_fetch", "Ctrl+Shift+F"),
    ("local_pull", "Ctrl+Shift+L"),
    ("local_push", "Ctrl+Shift+U"),
    ("new_branch", "Ctrl+Shift+B"),
    ("save_file", "Ctrl+S"),
    ("save_all_files", "Ctrl+Shift+S"),
    ("find_in_file", "Ctrl+F"),
    ("goto_line", "Ctrl+G"),
    ("command_line", "Ctrl+`"),
];

pub fn shortcut_description(action: &str) -> &'static str {
    match action {
        "open_palette" => "Open command palette",
        "quick_open" => "Quick open repositories, branches and settings",
        "show_shortcuts" => "Show keyboard shortcuts",
        "toggle_sidebar" => "Show or hide the sidebar",
        "open_settings" => "Open settings",
        "refresh" => "Refresh the current view",
        "refresh_repo" => "Refresh local repository data",
        "open_repository" => "Open a local repository folder",
        "new_terminal" => "New terminal session",
        "go_dashboard" => "Go to Dashboard",
        "go_local" => "Go to Local Changes",
        "go_history" => "Go to Commit History",
        "go_repositories" => "Go to Repositories",
        "go_issues" => "Go to Issues",
        "go_pulls" => "Go to Pull Requests",
        "go_notifications" => "Go to Notifications",
        "go_branches" => "Go to Branch Manager",
        "go_stashes" => "Go to Stash Manager",
        "go_templates" => "Go to Repository Templates",
        "go_cloudflare" => "Go to Cloudflare",
        "local_commit" => "Create a commit",
        "local_fetch" => "Fetch from the remote",
        "local_pull" => "Pull the current branch",
        "local_push" => "Push the current branch",
        "new_branch" => "Create a new branch",
        "save_file" => "Save the current editor file",
        "save_all_files" => "Save all editor files",
        "find_in_file" => "Find in the current editor file",
        "goto_line" => "Go to a line in the current editor file",
        "command_line" => "New terminal in the current repository",
        _ => "Shortcut",
    }
}

/// Default GitHub folder: `<USERPROFILE>\Documents\GitHub`. Users can change the folder in
/// Settings → Git; this value is only the default and the fallback for an empty setting.
pub fn default_clone_dir() -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    if home.is_empty() {
        "C:\\Patchwork".into()
    } else {
        format!("{home}\\Documents\\GitHub")
    }
}

/// Normalizes a typed or pasted folder path: trims whitespace and surrounding quotes (for
/// example from Explorer's "Copy as path") and returns `None` for an empty value.
pub fn normalize_folder_path(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Parse a shortcut string such as "Ctrl+Shift+K" into a normalized binding.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Binding {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: String,
}

impl Binding {
    pub fn parse(text: &str) -> Option<Binding> {
        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key = None;
        for raw in text.split('+') {
            let part = raw.trim();
            if part.is_empty() {
                continue;
            }
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                other => key = Some(other.to_string()),
            }
        }
        key.map(|key| Binding { ctrl, shift, alt, key })
    }

    pub fn matches(&self, key: &str, ctrl: bool, shift: bool, alt: bool) -> bool {
        self.ctrl == ctrl && self.shift == shift && self.alt == alt && self.key == key
    }
}

impl Settings {
    pub fn binding(&self, action: &str) -> Option<Binding> {
        self.shortcuts
            .get(action)
            .and_then(|b| Binding::parse(b))
            .or_else(|| {
                DEFAULT_SHORTCUTS
                    .iter()
                    .find(|(a, _)| *a == action)
                    .and_then(|(_, b)| Binding::parse(b))
            })
    }

    pub fn validate_and_clamp(&mut self) {
        self.sidebar_width = self.sidebar_width.clamp(180.0, 420.0);
        self.editor_font_size = self.editor_font_size.clamp(10.0, 28.0);
        self.terminal_font_size = self.terminal_font_size.clamp(9.0, 26.0);
        self.editor_tab_size = self.editor_tab_size.clamp(1, 8);
        self.notification_poll_secs = self.notification_poll_secs.clamp(30, 3600);
        self.auto_fetch_minutes = self.auto_fetch_minutes.min(240);
        if self.default_branch.trim().is_empty() {
            self.default_branch = "main".into();
        }
        if self.clone_dir.trim().is_empty() {
            self.clone_dir = default_clone_dir();
        }
        for (action, _) in DEFAULT_SHORTCUTS {
            self.shortcuts
                .entry(action.to_string())
                .or_insert_with(|| {
                    DEFAULT_SHORTCUTS
                        .iter()
                        .find(|(a, _)| a == action)
                        .map(|(_, b)| b.to_string())
                        .unwrap_or_default()
                });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binding_parses_modifiers_and_key() {
        let b = Binding::parse("Ctrl+Shift+T").unwrap();
        assert!(b.ctrl && b.shift && !b.alt);
        assert_eq!(b.key, "t");
        assert!(b.matches("t", true, true, false));
        assert!(!b.matches("t", true, false, false));
    }

    #[test]
    fn default_shortcuts_are_unique_and_parseable() {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for (action, text) in DEFAULT_SHORTCUTS {
            let binding = Binding::parse(text).unwrap_or_else(|| panic!("invalid default binding for {action}: {text}"));
            let function_key = binding.key.len() >= 2
                && binding.key.starts_with('f')
                && binding.key[1..].parse::<u8>().map(|n| (1..=12).contains(&n)).unwrap_or(false);
            assert!(binding.ctrl || binding.alt || function_key, "{action} must use Ctrl, Alt or a function key");
            assert!(seen.insert(binding.clone()), "duplicate shortcut for {action}: {text}");
            assert_ne!(shortcut_description(action), "Shortcut", "missing description for {action}");
        }
    }

    #[test]
    fn settings_roundtrip_preserves_shortcuts() {
        let mut s = Settings::default();
        s.shortcuts.insert("open_palette".into(), "Ctrl+P".into());
        s.sidebar_width = 9999.0;
        let json = serde_json::to_string(&s).unwrap();
        let mut back: Settings = serde_json::from_str(&json).unwrap();
        back.validate_and_clamp();
        assert_eq!(back.binding("open_palette").unwrap().key, "p");
        assert_eq!(back.sidebar_width, 420.0);
        assert!(back.binding("refresh").unwrap().matches("f5", false, false, false));
    }

    #[test]
    fn github_folder_defaults_and_custom_values_survive() {
        let default = default_clone_dir();
        assert!(default == "C:\\Patchwork" || default.ends_with("\\Documents\\GitHub"), "unexpected default: {default}");
        let mut s = Settings::default();
        assert_eq!(s.clone_dir, default);
        s.clone_dir = r"D:\Code\GitHub".into();
        s.validate_and_clamp();
        assert_eq!(s.clone_dir, r"D:\Code\GitHub");
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.clone_dir, r"D:\Code\GitHub");
        s.clone_dir = "   ".into();
        s.validate_and_clamp();
        assert_eq!(s.clone_dir, default);
        assert_eq!(normalize_folder_path("  \"D:\\Code\\GitHub\"  "), Some(r"D:\Code\GitHub".to_string()));
        assert_eq!(normalize_folder_path("  "), None);
        assert_eq!(normalize_folder_path("\"\""), None);
    }

    #[test]
    fn tutorial_done_defaults_false_and_roundtrips() {
        let mut s = Settings::default();
        assert!(!s.tutorial_done);
        s.tutorial_done = true;
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert!(back.tutorial_done);
        // Older settings files without the field still load and show the tour once.
        let legacy = r#"{"theme":"midnight"}"#;
        let old: Settings = serde_json::from_str(legacy).unwrap();
        assert!(!old.tutorial_done);
    }
}

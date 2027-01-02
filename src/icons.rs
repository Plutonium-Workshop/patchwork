//! Vector icon set. Icons are small SVGs rendered in the current palette color and cached so
//! iced rasterizes each (icon, color) pair only once.
//!
//! Names starting with `fa-` use Font Awesome Free 6.7.2 Solid SVG files from
//! `assets/icons/fontawesome/solid/`. Font Awesome Free is by Fonticons, Inc.; icons are
//! licensed CC BY 4.0 and the bundled `assets/icons/fontawesome/LICENSE.txt` has the full terms.
//! Other names use the original Patchwork stroke set.

use crate::theme::{hex_string, Colors};
use iced::widget::svg;
use iced::Color;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

static CACHE: LazyLock<Mutex<HashMap<String, svg::Handle>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

const BRANDMARK_BODY: &str = r##"<rect x="2" y="2" width="20" height="20" rx="5.5" fill="{c}" fill-opacity="0.16" stroke="none"/><path d="M5 9.2 12 5v4.3L5 13.6zM5 15.6 12 11.4V19l-7-3.4zM12 5h4.5A2.5 2.5 0 0 1 19 7.5V11l-7 4.2zM12 19v-4.3l7-4.2v4A4.5 4.5 0 0 1 14.5 19z" fill="{c}" stroke="none"/>"##;

fn body(name: &str) -> &'static str {
    match name {
        "logo" => BRANDMARK_BODY,
        "home" => r#"<path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"/>"#,
        "repo" => r#"<path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20V3H6.5A2.5 2.5 0 0 0 4 5.5z"/><path d="M4 19.5A2.5 2.5 0 0 0 6.5 22H20v-5"/>"#,
        "branch" => r#"<path d="M6 3v12"/><circle cx="6" cy="18" r="3"/><circle cx="6" cy="6" r="3"/><circle cx="18" cy="6" r="3"/><path d="M18 9a9 9 0 0 1-9 9"/>"#,
        "issue" => r#"<circle cx="12" cy="12" r="10"/><circle cx="12" cy="12" r="2.6"/>"#,
        "pr" => r#"<circle cx="6" cy="6" r="3"/><circle cx="6" cy="18" r="3"/><path d="M6 9v6"/><circle cx="18" cy="18" r="3"/><path d="M18 15V9a3 3 0 0 0-3-3h-3"/><path d="m14 3-3 3 3 3"/>"#,
        "actions" => r#"<circle cx="12" cy="12" r="10"/><path d="m10 8 6 4-6 4z"/>"#,
        "tag" => r#"<path d="M20.6 13.4 12 22 2 12V2h10l8.6 8.6a2 2 0 0 1 0 2.8z"/><circle cx="7" cy="7" r="1.2" fill="{c}" stroke="none"/>"#,
        "bell" => r#"<path d="M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.7 21a2 2 0 0 1-3.4 0"/>"#,
        "search" => r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#,
        "settings" => r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.2a1.7 1.7 0 0 0-1-1.5 1.7 1.7 0 0 0-1.9.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.2a1.7 1.7 0 0 0 1.5-1 1.7 1.7 0 0 0-.3-1.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.9.3 1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.2a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.9-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.2a1.7 1.7 0 0 0-1.4 1z"/>"#,
        "terminal" => r#"<path d="m4 17 6-5-6-5"/><path d="M12 19h8"/>"#,
        "folder" => r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#,
        "folder-open" => r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v1"/><path d="M3 7v11a2 2 0 0 0 2 2h13.5a2 2 0 0 0 1.9-1.4L22 11H7.5a2 2 0 0 0-1.9 1.4L3.5 20"/>"#,
        "activity" => r#"<path d="M3 12h4l3-8 4 16 3-8h4"/>"#,
        "edit" => r#"<path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/>"#,
        "refresh" => r#"<path d="M21 12a9 9 0 1 1-2.6-6.4"/><path d="M21 3v6h-6"/>"#,
        "plus" => r#"<path d="M12 5v14M5 12h14"/>"#,
        "x" => r#"<path d="M18 6 6 18M6 6l12 12"/>"#,
        "check" => r#"<path d="M20 6 9 17l-5-5"/>"#,
        "star" => r#"<path d="m12 2 3.1 6.3 6.9 1-5 4.9 1.2 6.8L12 17.8 5.8 21 7 14.2 2 9.3l6.9-1z"/>"#,
        "fork" => r#"<circle cx="12" cy="18" r="3"/><circle cx="6" cy="5" r="2.5"/><circle cx="18" cy="5" r="2.5"/><path d="M12 15V9a4 4 0 0 0-4-4M12 9a4 4 0 0 1 4-4"/>"#,
        "trash" => r#"<path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6M10 11v6M14 11v6"/>"#,
        "external" => r#"<path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/><path d="M15 3h6v6M10 14 21 3"/>"#,
        "chevron-down" => r#"<path d="m6 9 6 6 6-6"/>"#,
        "chevron-right" => r#"<path d="m9 6 6 6-6 6"/>"#,
        "chevron-left" => r#"<path d="m15 6-6 6 6 6"/>"#,
        "chevron-up" => r#"<path d="m6 15 6-6 6 6"/>"#,
        "user" => r#"<path d="M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2"/><circle cx="12" cy="7" r="4"/>"#,
        "lock" => r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/>"#,
        "unlock" => r#"<rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 7.5-2"/>"#,
        "globe" => r#"<circle cx="12" cy="12" r="10"/><path d="M2 12h20"/><path d="M12 2a15 15 0 0 1 0 20 15 15 0 0 1 0-20z"/>"#,
        "download" => r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5M12 15V3"/>"#,
        "upload" => r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m17 8-5-5-5 5M12 3v12"/>"#,
        "copy" => r#"<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1h10a1 1 0 0 1 1 1v1"/>"#,
        "command" => r#"<path d="M9 6a3 3 0 1 0-3 3h12a3 3 0 1 0-3-3v12a3 3 0 1 0 3-3H6a3 3 0 1 0 3 3z"/>"#,
        "panels" => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/>"#,
        "filter" => r#"<path d="M22 3H2l8 9.5V19l4 2v-8.5z"/>"#,
        "message" => r#"<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>"#,
        "commit" => r#"<circle cx="12" cy="12" r="3"/><path d="M1.5 12H9M15 12h7.5"/>"#,
        "merge" => r#"<circle cx="6" cy="18" r="3"/><circle cx="18" cy="6" r="3"/><path d="M6 15V6h9"/><path d="M6 9a9 9 0 0 0 9 9h0"/>"#,
        "archive" => r#"<rect x="3" y="4" width="18" height="4" rx="1"/><path d="M5 8v11a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8M10 12h4"/>"#,
        "clock" => r#"<circle cx="12" cy="12" r="10"/><path d="M12 6v6l4 2"/>"#,
        "eye" => r#"<path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/>"#,
        "eye-off" => r#"<path d="M9.9 4.2A10.9 10.9 0 0 1 12 4c7 0 11 8 11 8a18 18 0 0 1-2.2 3.2M6.6 6.6A18 18 0 0 0 1 12s4 8 11 8a10.7 10.7 0 0 0 5.4-1.4"/><path d="M9.9 9.9a3 3 0 0 0 4.2 4.2M1 1l22 22"/>"#,
        "more" => r#"<circle cx="5" cy="12" r="1.4" fill="{c}" stroke="none"/><circle cx="12" cy="12" r="1.4" fill="{c}" stroke="none"/><circle cx="19" cy="12" r="1.4" fill="{c}" stroke="none"/>"#,
        "menu" => r#"<path d="M4 6h16M4 12h16M4 18h16"/>"#,
        "info" => r#"<circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/>"#,
        "alert" => r#"<path d="M12 9v4M12 17h.01"/><path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/>"#,
        "save" => r#"<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><path d="M7 3v6h8V3M7 21v-8h10v8"/>"#,
        "file" => r#"<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/>"#,
        "minus" => r#"<path d="M5 12h14"/>"#,
        "logout" => r#"<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><path d="m16 17 5-5-5-5M21 12H9"/>"#,
        "login" => r#"<path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/><path d="m10 17 5-5-5-5M15 12H3"/>"#,
        "github" => r#"<path transform="scale(1.5)" fill="{c}" stroke="none" d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0016 8c0-4.42-3.58-8-8-8z"/>"#,
        "link" => r#"<path d="M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.7 1.7"/><path d="M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.7-1.7"/>"#,
        "layers" => r#"<path d="M12 2 2 7l10 5 10-5z"/><path d="m2 12 10 5 10-5M2 17l10 5 10-5"/>"#,
        "inbox" => r#"<path d="M22 12h-6l-2 3h-4l-2-3H2"/><path d="M5.5 5.1 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.5-6.9A2 2 0 0 0 16.7 4H7.3a2 2 0 0 0-1.8 1.1z"/>"#,
        "package" => r#"<path d="M21 16V8a2 2 0 0 0-1-1.7l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.7l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/><path d="M3.3 7 12 12l8.7-5M12 22V12"/>"#,
        "users" => r#"<path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 21v-2a4 4 0 0 0-3-3.9M16 3.1a4 4 0 0 1 0 7.8"/>"#,
        "building" => r#"<path d="M3 21h18M5 21V5a2 2 0 0 1 2-2h6a2 2 0 0 1 2 2v16M15 9h4a2 2 0 0 1 2 2v10M9 7h2M9 11h2M9 15h2"/>"#,
        "key" => r#"<circle cx="7.5" cy="15.5" r="5.5"/><path d="m11.5 11.5 9-9M17 6l3 3 2.5-2.5-3-3"/>"#,
        "shield" => r#"<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>"#,
        "cloud" => r#"<path d="M18 10h-1.3A7 7 0 1 0 5 15.7"/><path d="M18 10a5 5 0 0 1 1 9.9H8"/>"#,
        "chart" => r#"<path d="M3 3v18h18"/><path d="m7 15 4-4 3 3 5-6"/>"#,
        "zap" => r#"<path d="M13 2 3 14h9l-1 8 10-12h-9z"/>"#,
        "help" => r#"<circle cx="12" cy="12" r="10"/><path d="M9.1 9a3 3 0 0 1 5.8 1c0 2-3 2-3 4"/><path d="M12 17h.01"/>"#,
        "undo" => r#"<path d="m9 14-5-5 5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>"#,
        "workflow" => r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/><path d="M10 6.5h4a3 3 0 0 1 3 3V14M17.5 11l-3-3M17.5 11l3-3" transform="translate(0 0)"/>"#,
        "calendar" => r#"<rect x="3" y="4" width="18" height="18" rx="2"/><path d="M16 2v4M8 2v4M3 10h18"/>"#,
        "play" => r#"<path d="m6 3 14 9-14 9z"/>"#,
        "stop" => r#"<rect x="5" y="5" width="14" height="14" rx="2"/>"#,
        "smile" => r#"<circle cx="12" cy="12" r="10"/><path d="M8 14s1.5 2 4 2 4-2 4-2M9 9h.01M15 9h.01"/>"#,
        "code" => r#"<path d="m16 18 6-6-6-6M8 6l-6 6 6 6"/>"#,
        "book" => r#"<path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20V3H6.5A2.5 2.5 0 0 0 4 5.5z"/><path d="M4 19.5A2.5 2.5 0 0 0 6.5 22H20v-5"/>"#,
        "sidebar" => r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/>"#,
        "sun" => r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>"#,
        "moon" => r#"<path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z"/>"#,
        "dot" => r#"<circle cx="12" cy="12" r="4" fill="{c}" stroke="none"/>"#,
        "grip" => r#"<circle cx="9" cy="6" r="1.2" fill="{c}" stroke="none"/><circle cx="15" cy="6" r="1.2" fill="{c}" stroke="none"/><circle cx="9" cy="12" r="1.2" fill="{c}" stroke="none"/><circle cx="15" cy="12" r="1.2" fill="{c}" stroke="none"/><circle cx="9" cy="18" r="1.2" fill="{c}" stroke="none"/><circle cx="15" cy="18" r="1.2" fill="{c}" stroke="none"/>"#,
        _ => r#"<circle cx="12" cy="12" r="9"/>"#,
    }
}

/// Every Font Awesome name that `icons::icon` can render (kept in sync with `fa_svg`).
const FA_ICON_NAMES: &[&str] = &[
    "fa-house",
    "fa-folder-tree",
    "fa-folder-open",
    "fa-cubes",
    "fa-box-archive",
    "fa-circle-dot",
    "fa-code-pull-request",
    "fa-play",
    "fa-bell",
    "fa-code-commit",
    "fa-code-branch",
    "fa-clock-rotate-left",
    "fa-code-compare",
    "fa-table-columns",
    "fa-pen-to-square",
    "fa-terminal",
    "fa-network-wired",
    "fa-clock",
    "fa-cloud",
    "fa-gear",
    "fa-users",
    "fa-graduation-cap",
    "fa-circle-question",
    "fa-circle-check",
    "fa-circle-info",
    "fa-arrow-left",
    "fa-arrow-right",
    "fa-xmark",
    "fa-user",
];

/// Font Awesome Free Solid icon files (name -> embedded SVG source).
fn fa_svg(name: &str) -> Option<&'static str> {
    match name {
        "fa-house" => Some(include_str!("../assets/icons/fontawesome/solid/house.svg")),
        "fa-folder-tree" => Some(include_str!("../assets/icons/fontawesome/solid/folder-tree.svg")),
        "fa-folder-open" => Some(include_str!("../assets/icons/fontawesome/solid/folder-open.svg")),
        "fa-cubes" => Some(include_str!("../assets/icons/fontawesome/solid/cubes.svg")),
        "fa-box-archive" => Some(include_str!("../assets/icons/fontawesome/solid/box-archive.svg")),
        "fa-circle-dot" => Some(include_str!("../assets/icons/fontawesome/solid/circle-dot.svg")),
        "fa-code-pull-request" => Some(include_str!("../assets/icons/fontawesome/solid/code-pull-request.svg")),
        "fa-play" => Some(include_str!("../assets/icons/fontawesome/solid/play.svg")),
        "fa-bell" => Some(include_str!("../assets/icons/fontawesome/solid/bell.svg")),
        "fa-code-commit" => Some(include_str!("../assets/icons/fontawesome/solid/code-commit.svg")),
        "fa-code-branch" => Some(include_str!("../assets/icons/fontawesome/solid/code-branch.svg")),
        "fa-clock-rotate-left" => Some(include_str!("../assets/icons/fontawesome/solid/clock-rotate-left.svg")),
        "fa-code-compare" => Some(include_str!("../assets/icons/fontawesome/solid/code-compare.svg")),
        "fa-table-columns" => Some(include_str!("../assets/icons/fontawesome/solid/table-columns.svg")),
        "fa-pen-to-square" => Some(include_str!("../assets/icons/fontawesome/solid/pen-to-square.svg")),
        "fa-terminal" => Some(include_str!("../assets/icons/fontawesome/solid/terminal.svg")),
        "fa-network-wired" => Some(include_str!("../assets/icons/fontawesome/solid/network-wired.svg")),
        "fa-clock" => Some(include_str!("../assets/icons/fontawesome/solid/clock.svg")),
        "fa-cloud" => Some(include_str!("../assets/icons/fontawesome/solid/cloud.svg")),
        "fa-gear" => Some(include_str!("../assets/icons/fontawesome/solid/gear.svg")),
        "fa-users" => Some(include_str!("../assets/icons/fontawesome/solid/users.svg")),
        "fa-graduation-cap" => Some(include_str!("../assets/icons/fontawesome/solid/graduation-cap.svg")),
        "fa-circle-question" => Some(include_str!("../assets/icons/fontawesome/solid/circle-question.svg")),
        "fa-circle-check" => Some(include_str!("../assets/icons/fontawesome/solid/circle-check.svg")),
        "fa-circle-info" => Some(include_str!("../assets/icons/fontawesome/solid/circle-info.svg")),
        "fa-arrow-left" => Some(include_str!("../assets/icons/fontawesome/solid/arrow-left.svg")),
        "fa-arrow-right" => Some(include_str!("../assets/icons/fontawesome/solid/arrow-right.svg")),
        "fa-xmark" => Some(include_str!("../assets/icons/fontawesome/solid/xmark.svg")),
        "fa-user" => Some(include_str!("../assets/icons/fontawesome/solid/user.svg")),
        _ => None,
    }
}

fn svg_source(name: &str, color: Color) -> Vec<u8> {
    let c = hex_string(color);
    if let Some(raw) = fa_svg(name) {
        let styled = raw.replacen("<svg ", &format!(r#"<svg width="512" height="512" fill="{c}" "#), 1);
        return styled.into_bytes();
    }
    let b = body(name).replace("{c}", &c);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="{c}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{b}</svg>"##
    )
    .into_bytes()
}

/// Returns a handle for the requested icon in the given color (cached).
pub fn handle(name: &str, color: Color) -> svg::Handle {
    let key = format!("{name}:{}", hex_string(color));
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = cache.get(&key) {
        return h.clone();
    }
    let h = svg::Handle::from_memory(svg_source(name, color));
    cache.insert(key, h.clone());
    h
}

/// An icon widget at the given pixel size.
pub fn icon<'a>(name: &str, size: f32, color: Color) -> iced::widget::Svg<'a> {
    svg(handle(name, color)).width(size).height(size)
}

/// Icon tinted with the primary text color.
pub fn icon_primary<'a>(colors: &Colors, name: &str, size: f32) -> iced::widget::Svg<'a> {
    icon(name, size, colors.text)
}

/// Icon tinted with the secondary text color.
pub fn icon_muted<'a>(colors: &Colors, name: &str, size: f32) -> iced::widget::Svg<'a> {
    icon(name, size, colors.text_secondary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_awesome_icons_render_with_fill_color() {
        for name in FA_ICON_NAMES {
            let raw = fa_svg(name).unwrap_or_else(|| panic!("missing Font Awesome icon {name}"));
            assert!(raw.contains("viewBox="), "{name} must have a viewBox");
            assert!(raw.contains("<path"), "{name} must contain path data");
            let svg = String::from_utf8(svg_source(name, Color::from_rgb(0.1, 0.2, 0.3))).unwrap();
            assert!(svg.contains("width=\"512\""), "{name} must size to 512 px in the SVG source");
            assert!(svg.contains("fill="), "{name} must inherit the requested color");
            assert!(svg.matches("fill=").count() == 1, "{name} must set fill only on the SVG root");
        }
    }

    #[test]
    fn unknown_fa_name_falls_back_to_stroke_icon() {
        let svg = String::from_utf8(svg_source("fa-not-an-icon", Color::BLACK)).unwrap();
        assert!(svg.contains("stroke-width"));
        assert!(svg.contains("<circle"));
    }
}

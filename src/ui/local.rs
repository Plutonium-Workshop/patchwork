//! Local Git workspace: repository switcher, changes/stage/discard/commit, branches,
//! stashes, remotes/tags and Git identity. Every action runs real `git` through `update_local`.

use crate::app::App;
use crate::git::{BranchInfo, ChangedFile, DiffLineKind, FileDiff, InProgress, RemoteInfo, RepoStatus, StashEntry, TagInfo};
use crate::message::Message;
use crate::db::LocalRepoRow;
use crate::state::{CommandId, Load, LocalDiffSource, LocalDiffView, LocalMsg, LocalTab, SettingsSection};
use crate::theme::Colors;
use crate::ui::common::{self, *};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::text::Wrapping;
use iced::widget::{button, container, Column, Row};
use iced::{Alignment, Color, Font, Length};
use std::collections::HashMap;

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

fn lmsg(m: LocalMsg) -> Message {
    Message::Local(m)
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

// ---------- Entry point ----------

pub fn view(app: &App) -> El<'_> {
    if app.local.current.is_none() {
        local_home(app)
    } else {
        local_repo_view(app)
    }
}

// ---------- No repository open: recent list + add/clone ----------

fn local_home<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let actions = vec![
        tip(c, icon_btn(c, "refresh", Some(lmsg(LocalMsg::RefreshList)), ButtonKind::Ghost), "Refresh repositories"),
        btn_icon_sm(c, "plus", "New repository", Some(lmsg(LocalMsg::InitDialog)), ButtonKind::Secondary),
        btn_icon_sm(c, "folder-open", "Add existing", Some(lmsg(LocalMsg::AddExisting)), ButtonKind::Secondary),
        btn_icon_sm(c, "download", "Clone repository", Some(lmsg(LocalMsg::ShowCloneDialog)), ButtonKind::Primary),
    ];
    let list: Vec<LocalRepoRow> = app.local.repo_list.clone();
    let body: El<'a> = if list.is_empty() {
        empty(
            c,
            "repo",
            "No local repositories yet",
            "Add a Git repository from this computer, or clone one from a URL. Files stay where they are on disk.",
        )
    } else {
        let mut col = Column::new().spacing(8).width(Length::Fill);
        for r in &list {
            col = col.push(local_repo_row(c, r));
        }
        col.into()
    };
    page(c, "Local", Some("Git repositories on this computer"), actions, body)
}

fn local_repo_row<'a>(c: &Colors, r: &LocalRepoRow) -> El<'a> {
    let cc = *c;
    let missing = !std::path::Path::new(&r.path).is_dir();
    let mut title = Row::new().spacing(8).align_y(Alignment::Center)
        .push(icons::icon(if missing { "alert" } else { "folder" }, 16.0, if missing { c.danger } else { c.accent }))
        .push(text(r.name.clone()).size(14).color(c.text).font(SEMI));
    if r.pinned {
        title = title.push(badge(c, "Pinned", BadgeKind::Accent));
    }
    if missing {
        title = title.push(badge(c, "Missing", BadgeKind::Danger));
    }
    let state = if missing {
        "folder was moved or deleted".to_string()
    } else if r.last_opened > 0 {
        format!("opened {}", crate::util::relative_time_now(r.last_opened))
    } else {
        "found in your GitHub folder".to_string()
    };
    title = title.push(small(c, state));
    let mut info = Column::new()
        .spacing(2)
        .width(Length::Fill)
        .push(title)
        .push(text(r.path.clone()).size(11.5).color(c.text_muted).font(MONO));
    if missing {
        info = info.push(small(c, "Locate the repository to update its path, or remove it from the recent list. Files are never deleted."));
    }
    let mut row = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(container(info).width(Length::Fill));
    if missing {
        row = row.push(btn_sm(c, "Locate…", Some(lmsg(LocalMsg::RelocateRepo(r.path.clone()))), ButtonKind::Primary));
        row = row.push(btn_sm(c, "Remove", Some(lmsg(LocalMsg::RemoveRepo(r.path.clone()))), ButtonKind::Ghost));
    } else {
        row = row.push(btn_sm(c, "Open", Some(lmsg(LocalMsg::OpenRepo(r.path.clone()))), ButtonKind::Primary));
        row = row.push(btn_sm(
            c,
            if r.pinned { "Unpin" } else { "Pin" },
            Some(lmsg(LocalMsg::TogglePin(r.path.clone()))),
            ButtonKind::Ghost,
        ));
        row = row.push(btn_sm(c, "Remove", Some(lmsg(LocalMsg::RemoveRepo(r.path.clone()))), ButtonKind::Ghost));
    }
    container(row)
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

// ---------- Repository picker ----------

#[derive(Clone, PartialEq)]
struct RepoPick {
    path: String,
    label: String,
}

impl std::fmt::Display for RepoPick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn picker_parent(path: &str) -> String {
    std::path::Path::new(path)
        .parent()
        .and_then(|p| p.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Case- and separator-insensitive key for comparing saved paths on Windows.
fn picker_path_key(path: &str) -> String {
    path.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Build the repository picker options. Unique names stay short; duplicate names add the
/// parent folder, and names that still collide (same name and parent folder) fall back to
/// the full path so every option stays distinguishable.
fn picker_options(repos: &[(String, String)], current: Option<(String, String)>) -> Vec<RepoPick> {
    // Drop duplicate entries for the same path (ignoring case, trailing separators and
    // slash direction) so repeated saved rows do not force long full-path labels.
    let mut items: Vec<(String, String)> = Vec::new();
    for (name, path) in repos {
        let key = picker_path_key(path);
        if !items.iter().any(|(_, p)| picker_path_key(p) == key) {
            items.push((name.clone(), path.clone()));
        }
    }
    if let Some((name, path)) = current {
        let key = picker_path_key(&path);
        if !path.is_empty() && !items.iter().any(|(_, p)| picker_path_key(p) == key) {
            items.insert(0, (name, path));
        }
    }
    let mut name_counts: HashMap<String, usize> = HashMap::new();
    for (name, _) in &items {
        *name_counts.entry(name.clone()).or_insert(0) += 1;
    }
    let mut parent_counts: HashMap<(String, String), usize> = HashMap::new();
    for (name, path) in &items {
        if name_counts.get(name).copied().unwrap_or(0) > 1 {
            *parent_counts
                .entry((name.clone(), picker_parent(path).to_lowercase()))
                .or_insert(0) += 1;
        }
    }
    items
        .into_iter()
        .map(|(name, path)| {
            let label = if name_counts.get(&name).copied().unwrap_or(0) <= 1 {
                name
            } else {
                let parent = picker_parent(&path);
                if parent.is_empty()
                    || parent_counts
                        .get(&(name.clone(), parent.to_lowercase()))
                        .copied()
                        .unwrap_or(0)
                        > 1
                {
                    path.clone()
                } else {
                    format!("{name}  ({parent})")
                }
            };
            RepoPick { path, label }
        })
        .collect()
}

fn repo_picker<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let repos: Vec<(String, String)> = app.local.repo_list.iter().map(|r| (r.name.clone(), r.path.clone())).collect();
    let current = app
        .local
        .current
        .as_ref()
        .map(|r| (r.name.clone(), r.path.to_string_lossy().into_owned()));
    let cur_key = current.as_ref().map(|(_, path)| picker_path_key(path)).unwrap_or_default();
    let options = picker_options(&repos, current);
    let selected = options.iter().find(|o| picker_path_key(&o.path) == cur_key).cloned();
    pick(c, options, selected, "Switch repository", |p: RepoPick| Message::Local(LocalMsg::OpenRepo(p.path)))
}

// ---------- Small shared pieces ----------

fn notice<'a>(c: &Colors, kind: BadgeKind, msg: &str) -> El<'a> {
    let fg = badge_fg(c, kind);
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("info", 15.0, fg))
        .push(text(msg.to_string()).size(13).color(c.text).wrapping(Wrapping::Word));
    container(row)
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(Color { a: 0.12, ..fg })),
            border: iced::Border { color: Color { a: 0.45, ..fg }, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn op_banner<'a>(c: &Colors, op: InProgress, conflicts: usize) -> El<'a> {
    let cc = *c;
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("alert", 16.0, c.warning))
        .push(text(op.label().to_string()).size(13).color(c.text).font(SEMI))
        .push(hfill());
    match op {
        InProgress::Merge => {
            top = top.push(btn_sm(c, "Continue merge", Some(lmsg(LocalMsg::ContinueMerge)), ButtonKind::Primary));
            top = top.push(btn_sm(c, "Abort merge", Some(lmsg(LocalMsg::AbortOperation)), ButtonKind::Danger));
        }
        InProgress::Rebase => {
            top = top.push(btn_sm(c, "Continue rebase", Some(lmsg(LocalMsg::ContinueRebase)), ButtonKind::Primary));
            top = top.push(btn_sm(c, "Abort rebase", Some(lmsg(LocalMsg::AbortOperation)), ButtonKind::Danger));
        }
        InProgress::CherryPick => {
            top = top.push(btn_sm(c, "Continue cherry-pick", Some(lmsg(LocalMsg::ContinueCherryPick)), ButtonKind::Primary));
            top = top.push(btn_sm(c, "Abort cherry-pick", Some(lmsg(LocalMsg::AbortOperation)), ButtonKind::Danger));
        }
        InProgress::Revert => {
            top = top.push(btn_sm(c, "Continue revert", Some(lmsg(LocalMsg::ContinueRevert)), ButtonKind::Primary));
            top = top.push(btn_sm(c, "Abort revert", Some(lmsg(LocalMsg::AbortOperation)), ButtonKind::Danger));
        }
    }
    let mut col = Column::new().spacing(6).width(Length::Fill).push(top);
    if conflicts > 0 {
        col = col.push(small(
            c,
            format!("{conflicts} conflicted file(s) need attention. Resolve them in the Changes tab before continuing."),
        ));
    } else {
        col = col.push(small(c, "No conflicted files are left. Continue to finish the operation."));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(Color { a: 0.10, ..cc.warning })),
            border: iced::Border { color: cc.warning, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
}

// ---------- Open repository ----------

fn local_repo_view<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let Some(cur) = app.local.current.as_ref() else {
        return local_home(app);
    };
    let st = app.local.status.ready();
    let branch_name = st.map(|s| s.branch.clone()).unwrap_or_default();
    let detached = st.map(|s| s.detached).unwrap_or(false);
    let has_upstream = st.map(|s| s.upstream.is_some()).unwrap_or(true);
    let initial = st.map(|s| s.initial).unwrap_or(false);
    let busy = app.local.busy || app.local.committing || app.local.publish_busy;
    let gate = |m: LocalMsg| if busy { None } else { Some(lmsg(m)) };
    let unpublished = st.is_some() && !initial && !detached && !branch_name.is_empty() && !has_upstream;

    // Title row: back, repository name, branch state and a compact repository picker.
    let mut title = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(tip(
            c,
            icon_btn(c, "chevron-left", Some(lmsg(LocalMsg::ShowHome)), ButtonKind::Ghost),
            "All repositories",
        ))
        .push(h1(c, cur.name.clone()));
    if detached {
        title = title.push(badge(c, "Detached HEAD", BadgeKind::Warning));
    } else if !branch_name.is_empty() {
        title = title.push(badge(c, branch_name.clone(), BadgeKind::Accent));
    }
    if unpublished {
        title = title.push(badge(c, "Not published", BadgeKind::Warning));
    }
    title = title.push(hfill()).push(repo_picker(app));

    // One quiet metadata line replaces the old stack of status badges. The path fills the
    // remaining space and clips first so long paths never push the state text off screen.
    let mut path_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(
            container(text(cur.path.display().to_string()).size(11.5).color(c.text_muted).font(MONO))
                .width(Length::Fill)
                .clip(true),
        );
    if let Some(s) = st {
        if s.detached && !s.branch.is_empty() {
            path_row = path_row.push(small(c, format!("at {}", short(&s.branch))));
        } else if !s.detached && s.branch.is_empty() {
            path_row = path_row.push(small(c, "no branch"));
        }
        if let Some(up) = &s.upstream {
            path_row = path_row.push(small(c, format!("tracking {up}")));
        }
        if s.ahead > 0 {
            path_row = path_row.push(small(c, format!("{} ahead", s.ahead)));
        }
        if s.behind > 0 {
            path_row = path_row.push(small(c, format!("{} behind", s.behind)));
        }
        if s.initial {
            path_row = path_row.push(small(c, "no commits yet"));
        }
    }

    // Primary Git actions. An unpublished branch offers Publish instead of Push and
    // Force push, so the common sync row stays compact.
    let mut actions = Row::new().spacing(6).align_y(Alignment::Center);
    actions = actions.push(btn_icon_sm(c, "download", "Fetch", gate(LocalMsg::Fetch), ButtonKind::Secondary));
    actions = actions.push(btn_icon_sm(c, "chevron-down", "Pull", gate(LocalMsg::Pull), ButtonKind::Secondary));
    if unpublished {
        actions = actions.push(btn_icon_sm(c, "upload", "Publish branch", gate(LocalMsg::PublishBranch), ButtonKind::Primary));
    } else {
        actions = actions.push(btn_icon_sm(c, "upload", "Push", gate(LocalMsg::Push), ButtonKind::Primary));
        if !detached && has_upstream {
            actions = actions.push(btn_sm(c, "Force push", gate(LocalMsg::PushForce), ButtonKind::Ghost));
        }
    }
    actions = actions.push(tip(c, icon_btn(c, "refresh", gate(LocalMsg::Refresh), ButtonKind::Ghost), "Refresh repository"));

    // Repository shortcuts. History and Compare remain in the sidebar; All repositories is
    // the back button beside the title.
    let mut open_actions = Row::new().spacing(2).align_y(Alignment::Center);
    open_actions = open_actions.push(btn_sm(c, "Explorer", Some(lmsg(LocalMsg::OpenInExplorer)), ButtonKind::Ghost));
    open_actions = open_actions.push(btn_sm(c, "Editor", Some(lmsg(LocalMsg::OpenInEditor)), ButtonKind::Ghost));
    open_actions = open_actions.push(btn_sm(c, "Terminal", Some(lmsg(LocalMsg::OpenInTerminal)), ButtonKind::Ghost));
    open_actions = open_actions.push(btn_sm(c, "GitHub", Some(lmsg(LocalMsg::OpenGitHubRepo)), ButtonKind::Ghost));
    open_actions = open_actions.push(btn_sm(c, "Browser", Some(lmsg(LocalMsg::OpenInBrowser)), ButtonKind::Ghost));

    let header = Column::new()
        .spacing(6)
        .width(Length::Fill)
        .push(title)
        .push(path_row)
        .push(actions)
        .push(open_actions);

    let tab_items: Vec<(String, bool, Message)> = LocalTab::ALL
        .iter()
        .map(|t| (t.label().to_string(), app.local.tab == *t, lmsg(LocalMsg::SetTab(*t))))
        .collect();

    // Body: banners + tab content.
    let mut body = Column::new().spacing(12).width(Length::Fill);
    if let Some(res) = &app.local.op_result {
        match res {
            Ok(m) => body = body.push(notice(c, BadgeKind::Success, m)),
            Err(e) => body = body.push(error_box(c, e, None)),
        }
    }
    if let Some(fs) = &app.local.fetch_summary {
        if !fs.trim().is_empty() {
            body = body.push(notice(c, BadgeKind::Info, fs));
        }
    }
    if let Some(op) = st.and_then(|s| s.operation) {
        body = body.push(op_banner(c, op, st.map(|s| s.conflicted().len()).unwrap_or(0)));
    }
    body = body.push(match app.local.tab {
        LocalTab::Changes => changes_tab(app),
        LocalTab::Branches => branches_tab(app),
        LocalTab::Stashes => stashes_tab(app),
        LocalTab::Remotes => remotes_tab(app),
        LocalTab::Identity => identity_tab(app),
    });

    Column::new()
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(container(header).padding(iced::Padding { top: 16.0, right: 24.0, bottom: 6.0, left: 24.0 }).width(Length::Fill))
        .push(container(tabs(c, tab_items)).padding(iced::Padding { top: 4.0, right: 24.0, bottom: 8.0, left: 24.0 }).width(Length::Fill))
        .push(scroll(c, container(body).padding(iced::Padding { top: 8.0, right: 24.0, bottom: 24.0, left: 24.0 }).width(Length::Fill)))
        .into()
}

// ---------- Diff rendering ----------

fn diff_status_label(fd: &FileDiff) -> &'static str {
    match fd.status() {
        crate::git::DiffStatus::Modified => "Modified",
        crate::git::DiffStatus::Added => "Added",
        crate::git::DiffStatus::Deleted => "Deleted",
        crate::git::DiffStatus::Renamed => "Renamed",
        crate::git::DiffStatus::Binary => "Binary",
    }
}

fn diff_status_kind(fd: &FileDiff) -> BadgeKind {
    match fd.status() {
        crate::git::DiffStatus::Modified => BadgeKind::Info,
        crate::git::DiffStatus::Added => BadgeKind::Success,
        crate::git::DiffStatus::Deleted => BadgeKind::Danger,
        crate::git::DiffStatus::Renamed => BadgeKind::Purple,
        crate::git::DiffStatus::Binary => BadgeKind::Neutral,
    }
}

fn diff_line_el<'a>(line: &str, fg: Color, bg: Option<Color>) -> El<'a> {
    let st = match bg {
        Some(bg) => container::Style {
            background: Some(iced::Background::Color(bg)),
            ..container::Style::default()
        },
        None => container::Style::default(),
    };
    container(text(line.to_string()).size(12).color(fg).font(MONO))
        .width(Length::Fill)
        .padding([1, 8])
        .style(move |_t| st)
        .into()
}

fn render_file_diff<'a>(c: &Colors, fd: &FileDiff) -> El<'a> {
    let cc = *c;
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("file", 14.0, c.text_secondary))
        .push(mono(c, fd.display_path().to_string(), 12.5));
    if let Some(old) = &fd.old_path {
        if fd.new_path.is_some() && old != fd.display_path() {
            head = head.push(small(c, format!("from {old}")));
        }
    }
    head = head
        .push(badge(c, diff_status_label(fd), diff_status_kind(fd)))
        .push(text(format!("+{}", fd.additions)).size(12).color(c.add_fg).font(MONO))
        .push(text(format!("-{}", fd.deletions)).size(12).color(c.del_fg).font(MONO));

    let mut col = Column::new()
        .spacing(0)
        .width(Length::Fill)
        .push(container(head).padding([8, 10]).style(move |_t| style::elevated(&cc)));

    if fd.binary {
        col = col.push(container(small(c, "Binary file — no text diff is shown.")).padding([8, 10]));
    } else if fd.hunks.is_empty() {
        col = col.push(container(small(c, "No textual changes in this file (mode or metadata only).")).padding([8, 10]));
    } else {
        for h in &fd.hunks {
            let header = format!("@@ -{},{} +{},{} @@ {}", h.old_start, h.old_count, h.new_start, h.new_count, h.header);
            col = col.push(diff_line_el(&header, c.hunk_fg, Some(c.hunk_bg)));
            for l in &h.lines {
                let (prefix, fg, bg) = match l.kind {
                    DiffLineKind::Add => ('+', c.add_fg, Some(c.add_bg)),
                    DiffLineKind::Del => ('-', c.del_fg, Some(c.del_bg)),
                    DiffLineKind::NoNewline => ('\\', c.text_muted, None),
                    DiffLineKind::Context => (' ', c.text, None),
                };
                let old = l.old_no.map(|n| format!("{n:>4}")).unwrap_or_else(|| "    ".to_string());
                let new = l.new_no.map(|n| format!("{n:>4}")).unwrap_or_else(|| "    ".to_string());
                let line = format!("{old} {new}  {prefix}{}", l.content);
                col = col.push(diff_line_el(&line, fg, bg));
            }
        }
    }
    container(col)
        .width(Length::Fill)
        .style(move |_t| container::Style {
            border: iced::Border { color: cc.border, width: 1.0, radius: 12.0.into() },
            ..container::Style::default()
        })
        .into()
}

pub(crate) fn diff_panel<'a>(app: &'a App) -> Option<El<'a>> {
    let c = &app.colors;
    let diff: &LocalDiffView = app.local.diff.as_ref()?;
    let cc = *c;
    let source_label = match diff.source {
        LocalDiffSource::Unstaged => "Working tree diff",
        LocalDiffSource::Staged => "Staged diff",
        LocalDiffSource::Commit => "Commit diff",
        LocalDiffSource::Stash(_) => "Stash diff",
    };
    let title = match &diff.path {
        Some(p) => format!("{source_label} — {p}"),
        None => format!("{source_label} — all files"),
    };
    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("file", 15.0, c.accent))
        .push(h3(c, title))
        .push(hfill())
        .push(icon_btn(c, "x", Some(lmsg(LocalMsg::CloseDiff)), ButtonKind::Ghost));
    let mut col = Column::new().spacing(10).width(Length::Fill).push(head);
    let selected = diff.selected;
    col = col.push(common::state(c, &diff.files, move |files| {
        if files.is_empty() {
            return small(c, "No differences to display.");
        }
        let mut inner = Column::new().spacing(8).width(Length::Fill);
        if files.len() > 1 {
            let mut chips = Row::new().spacing(6).align_y(Alignment::Center);
            for (i, f) in files.iter().enumerate() {
                let active = i == selected;
                let label = format!("{}  +{} -{}", f.display_path(), f.additions, f.deletions);
                chips = chips.push(
                    button(text(label).size(12).color(if active { c.text } else { c.text_secondary }).font(SEMI))
                        .padding([4, 8])
                        .style(move |t, s| style::pill_button(&cc, active)(t, s))
                        .on_press(lmsg(LocalMsg::SelectDiffFile(i))),
                );
            }
            inner = inner.push(chips);
        }
        let idx = selected.min(files.len() - 1);
        inner = inner.push(render_file_diff(c, &files[idx]));
        inner.into()
    }));
    Some(card_pad(c, col))
}

// ---------- Changes tab ----------

fn file_kind(label: &str) -> BadgeKind {
    match label {
        "Added" | "Untracked" => BadgeKind::Success,
        "Deleted" | "Conflicted" => BadgeKind::Danger,
        "Modified" | "Type changed" => BadgeKind::Info,
        "Renamed" | "Copied" => BadgeKind::Purple,
        _ => BadgeKind::Neutral,
    }
}

fn change_row<'a>(c: &Colors, f: &ChangedFile, staged: bool) -> El<'a> {
    let cc = *c;
    let label = f.status_label();
    let path_btn = button(text(f.path.clone()).font(MONO).size(12.5).color(c.text))
        .padding([2, 4])
        .style(move |t, s| style::button_style(&cc, ButtonKind::Ghost)(t, s))
        .on_press(lmsg(LocalMsg::SelectFile { path: f.path.clone(), staged }));
    let mut row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(badge(c, label, file_kind(label)))
        .push(path_btn);
    if let Some(orig) = &f.orig_path {
        if orig != &f.path {
            row = row.push(small(c, format!("from {orig}")));
        }
    }
    row = row.push(hfill());
    if staged {
        row = row.push(btn_sm(c, "Unstage", Some(lmsg(LocalMsg::UnstageFile(f.path.clone()))), ButtonKind::Secondary));
    } else {
        row = row.push(btn_sm(c, "Stage", Some(lmsg(LocalMsg::StageFile(f.path.clone()))), ButtonKind::Secondary));
        row = row.push(btn_sm(c, "Discard", Some(lmsg(LocalMsg::DiscardFile(f.path.clone()))), ButtonKind::Ghost));
    }
    container(row)
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn conflict_row<'a>(c: &Colors, f: &ChangedFile) -> El<'a> {
    let cc = *c;
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(badge(c, "Conflicted", BadgeKind::Danger))
        .push(mono(c, f.path.clone(), 12.5))
        .push(hfill())
        .push(btn_sm(
            c,
            "Use my version",
            Some(lmsg(LocalMsg::ResolveConflict { path: f.path.clone(), use_theirs: false })),
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Use incoming version",
            Some(lmsg(LocalMsg::ResolveConflict { path: f.path.clone(), use_theirs: true })),
            ButtonKind::Secondary,
        ))
        .push(btn_sm(c, "Mark resolved", Some(lmsg(LocalMsg::MarkResolved(f.path.clone()))), ButtonKind::Primary));
    container(row)
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn commit_box<'a>(app: &'a App, status: &RepoStatus) -> El<'a> {
    let c = &app.colors;
    let staged_count = status.staged().len();
    let summary = app.local.commit_summary.trim().to_string();
    let amend = app.local.amend;
    let can_commit = !app.local.committing && !summary.is_empty() && (staged_count > 0 || (amend && !status.initial));
    let label = if app.local.committing {
        "Committing…"
    } else if amend {
        "Amend commit"
    } else {
        "Commit"
    };

    let mut hint = format!("{staged_count} staged file(s) will be committed");
    if amend && !status.initial {
        hint.push_str(" into the last commit");
    }
    if status.initial && staged_count > 0 {
        hint.push_str(" as the first commit of this repository");
    }

    let mut col = Column::new().spacing(8).width(Length::Fill).push(h3(c, "Commit"));
    if amend {
        col = col.push(notice(c, BadgeKind::Info, "Amend is on: the staged changes are folded into the last commit and the summary below replaces its message."));
    }
    col = col
        .push(input(c, "Summary (required)", &app.local.commit_summary, |v| Message::Local(LocalMsg::CommitSummary(v))))
        .push(input(c, "Description (optional)", &app.local.commit_description, |v| Message::Local(LocalMsg::CommitDescription(v))));
    let mut controls = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(check(c, "Amend last commit", amend, |b| Message::Local(LocalMsg::AmendToggle(b))));
    if !status.initial {
        controls = controls.push(btn_sm(
            c,
            "Undo last commit",
            if app.local.committing || app.local.busy { None } else { Some(lmsg(LocalMsg::UndoLastCommit)) },
            ButtonKind::Ghost,
        ));
    }
    controls = controls
        .push(hfill())
        .push(small(c, hint))
        .push(btn_icon(
            c,
            "commit",
            Some(label),
            if can_commit { Some(lmsg(LocalMsg::Commit)) } else { None },
            ButtonKind::Primary,
        ));
    col = col.push(controls);
    card_pad(c, col)
}

/// Number of rows shown and hidden for a Local changes list.
fn change_window(total: usize, limit: usize) -> (usize, usize) {
    let shown = total.min(limit);
    (shown, total.saturating_sub(shown))
}

fn load_more_row<'a>(c: &Colors, shown: usize, total: usize, msg: LocalMsg) -> El<'a> {
    container(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(hfill())
            .push(btn_sm(
                c,
                &format!("Load more ({} of {} shown)", shown, total),
                Some(lmsg(msg)),
                ButtonKind::Secondary,
            ))
            .push(hfill()),
    )
    .padding([2, 0])
    .width(Length::Fill)
    .into()
}

fn changes_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let Load::Ready(status) = &app.local.status else {
        let el: El<'a> = match &app.local.status {
            Load::Failed(e) => error_box(c, e, Some(lmsg(LocalMsg::Refresh))),
            _ => loading(c, "Reading repository status…"),
        };
        return col.push(el).into();
    };

    if let Some(panel) = diff_panel(app) {
        col = col.push(panel);
    }

    let conflicted = status.conflicted();
    if !conflicted.is_empty() {
        let (shown, hidden) = change_window(conflicted.len(), app.local.conflict_limit);
        let mut list = Column::new().spacing(6).width(Length::Fill);
        for &f in conflicted.iter().take(shown) {
            list = list.push(conflict_row(c, f));
        }
        if hidden > 0 {
            list = list.push(load_more_row(c, shown, conflicted.len(), LocalMsg::LoadMoreConflicts));
        }
        col = col.push(section(c, &format!("Conflicts ({})", conflicted.len()), None, list.into()));
    }

    if status.files.is_empty() {
        col = col.push(empty(
            c,
            "check",
            "No changes in the working tree",
            "Edit files in your editor or terminal, then return here to stage and commit.",
        ));
    }

    let staged: Vec<&ChangedFile> = status.staged();
    if !staged.is_empty() {
        let head = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(h3(c, "Staged changes"))
            .push(badge(c, staged.len().to_string(), BadgeKind::Success))
            .push(hfill())
            .push(btn_sm(c, "View all", Some(lmsg(LocalMsg::SelectAllDiff { staged: true })), ButtonKind::Ghost))
            .push(btn_sm(c, "Unstage all", Some(lmsg(LocalMsg::UnstageAll)), ButtonKind::Secondary));
        let mut list = Column::new().spacing(6).width(Length::Fill).push(head);
        let (shown, hidden) = change_window(staged.len(), app.local.staged_limit);
        for &f in staged.iter().take(shown) {
            list = list.push(change_row(c, f, true));
        }
        if hidden > 0 {
            list = list.push(load_more_row(c, shown, staged.len(), LocalMsg::LoadMoreStaged));
        }
        col = col.push(card_pad(c, list));
    }

    let unstaged: Vec<&ChangedFile> = status.unstaged();
    if !unstaged.is_empty() {
        let busy = app.local.busy || app.local.committing || app.local.publish_busy;
        let head = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(h3(c, "Changes"))
            .push(badge(c, unstaged.len().to_string(), BadgeKind::Warning))
            .push(hfill())
            .push(btn_sm(c, "View all", Some(lmsg(LocalMsg::SelectAllDiff { staged: false })), ButtonKind::Ghost))
            .push(btn_sm(
                c,
                "Stage all",
                if busy { None } else { Some(lmsg(LocalMsg::StageAll)) },
                ButtonKind::Primary,
            ))
            .push(btn_sm(c, "Discard all", Some(lmsg(LocalMsg::DiscardAll)), ButtonKind::Danger));
        let mut list = Column::new().spacing(6).width(Length::Fill).push(head);
        let (shown, hidden) = change_window(unstaged.len(), app.local.unstaged_limit);
        for &f in unstaged.iter().take(shown) {
            list = list.push(change_row(c, f, false));
        }
        if hidden > 0 {
            list = list.push(load_more_row(c, shown, unstaged.len(), LocalMsg::LoadMoreUnstaged));
        }
        col = col.push(card_pad(c, list));
    }

    // Commit box when there is something to commit or amend; otherwise a short hint.
    if !status.files.is_empty() || app.local.amend || status.initial {
        col = col.push(commit_box(app, status));
    }

    col.into()
}

// ---------- Branches tab ----------

fn branch_row<'a>(c: &Colors, b: &BranchInfo) -> El<'a> {
    let cc = *c;
    let mut row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon(
            if b.is_remote { "globe" } else { "branch" },
            15.0,
            if b.is_current { c.accent } else { c.text_secondary },
        ))
        .push(text(b.name.clone()).size(13).color(c.text).font(if b.is_current { SEMI } else { Font::DEFAULT }));
    if b.is_current {
        row = row.push(badge(c, "Current", BadgeKind::Accent));
    }
    if b.is_remote {
        row = row.push(badge(c, "Remote", BadgeKind::Neutral));
    }
    row = row.push(mono(c, short(&b.sha), 11.5));
    if let Some(up) = &b.upstream {
        row = row.push(small(c, format!("tracking {up}")));
    }
    if !b.track.is_empty() {
        row = row.push(badge(c, b.track.clone(), BadgeKind::Info));
    }
    row = row.push(hfill());
    if !b.is_current && !b.is_remote {
        row = row.push(btn_sm(c, "Switch", Some(lmsg(LocalMsg::SwitchBranch(b.name.clone()))), ButtonKind::Primary));
    }
    if !b.is_current {
        row = row.push(btn_sm(c, "Merge", Some(lmsg(LocalMsg::MergeBranch(b.name.clone()))), ButtonKind::Secondary));
    }
    if !b.is_remote {
        row = row.push(btn_sm(c, "Rename", Some(lmsg(LocalMsg::RenameBranchDialog(b.name.clone()))), ButtonKind::Ghost));
        if !b.is_current {
            row = row.push(btn_sm(
                c,
                "Delete",
                Some(lmsg(LocalMsg::DeleteBranch { name: b.name.clone(), force: false })),
                ButtonKind::Ghost,
            ));
            row = row.push(btn_sm(
                c,
                "Force delete",
                Some(lmsg(LocalMsg::DeleteBranch { name: b.name.clone(), force: true })),
                ButtonKind::Danger,
            ));
        }
    }
    container(row)
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn branches_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let merge_value = app.local.merge_source.trim().to_string();
    let merge_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(container(input(c, "Branch or remote ref to merge into the current branch (for example feature/login or origin/main)", &app.local.merge_source, |v| Message::Local(LocalMsg::MergeSource(v)))).width(Length::Fill))
        .push(btn_sm(
            c,
            "Merge into current",
            if merge_value.is_empty() { None } else { Some(lmsg(LocalMsg::MergeBranch(merge_value.clone()))) },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Rebase onto",
            if merge_value.is_empty() { None } else { Some(lmsg(LocalMsg::RebaseBranch(merge_value))) },
            ButtonKind::Secondary,
        ));

    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h3(c, "Branches"))
        .push(hfill())
        .push(btn_icon(c, "plus", Some("New branch"), Some(lmsg(LocalMsg::NewBranchDialog)), ButtonKind::Primary));

    let list: El<'a> = common::state(c, &app.local.branches, |branches| {
        if branches.is_empty() {
            return small(c, "No branches yet. Create the first commit, then create branches here.");
        }
        let mut locals = Column::new().spacing(6).width(Length::Fill);
        let mut remotes = Column::new().spacing(6).width(Length::Fill);
        let mut local_count = 0usize;
        let mut remote_count = 0usize;
        for b in branches.iter().filter(|b| !b.is_remote) {
            locals = locals.push(branch_row(c, b));
            local_count += 1;
        }
        for b in branches.iter().filter(|b| b.is_remote) {
            remotes = remotes.push(branch_row(c, b));
            remote_count += 1;
        }
        let mut inner = Column::new().spacing(12).width(Length::Fill);
        if local_count > 0 {
            inner = inner.push(locals);
        }
        if remote_count > 0 {
            inner = inner.push(h3(c, format!("Remote-tracking branches ({remote_count})")));
            inner = inner.push(small(c, "Remote branches can be merged into the current branch. Switching to one creates a local tracking branch through the integrated terminal or the New branch dialog."));
            inner = inner.push(remotes);
        }
        inner.into()
    });

    col = col
        .push(card_pad(c, Column::new().spacing(10).width(Length::Fill).push(head).push(merge_row)))
        .push(list);
    col.into()
}

// ---------- Stashes tab ----------

fn stash_row<'a>(c: &Colors, s: &StashEntry) -> El<'a> {
    let cc = *c;
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("layers", 15.0, c.text_secondary))
        .push(mono(c, s.selector.clone(), 12.0))
        .push(text(crate::util::first_line(&s.message).to_string()).size(13).color(c.text))
        .push(mono(c, short(&s.sha), 11.5))
        .push(small(c, crate::util::relative_time_now(s.time)))
        .push(hfill())
        .push(btn_sm(c, "View", Some(lmsg(LocalMsg::StashShow(s.index))), ButtonKind::Secondary))
        .push(btn_sm(c, "Apply", Some(lmsg(LocalMsg::StashApply(s.index))), ButtonKind::Secondary))
        .push(btn_sm(c, "Pop", Some(lmsg(LocalMsg::StashPop(s.index))), ButtonKind::Primary))
        .push(btn_sm(c, "Drop", Some(lmsg(LocalMsg::StashDrop(s.index))), ButtonKind::Ghost));
    container(row)
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn stashes_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h3(c, "Stashes"))
        .push(hfill())
        .push(btn_icon(c, "plus", Some("Stash changes"), Some(lmsg(LocalMsg::StashPush)), ButtonKind::Primary));

    let list: El<'a> = common::state(c, &app.local.stashes, |stashes| {
        if stashes.is_empty() {
            return small(c, "No stashes. Use Stash changes to set uncommitted work aside, including untracked files.");
        }
        let mut inner = Column::new().spacing(6).width(Length::Fill);
        for s in stashes {
            inner = inner.push(stash_row(c, s));
        }
        inner.into()
    });

    col = col.push(card_pad(c, Column::new().spacing(10).width(Length::Fill).push(head).push(list)));

    if let Some(panel) = diff_panel(app) {
        col = col.push(panel);
    }
    col.into()
}

// ---------- Remotes + tags tab ----------

fn remote_row<'a>(c: &Colors, r: &RemoteInfo) -> El<'a> {
    let cc = *c;
    let mut info = Column::new().spacing(1).width(Length::Fill)
        .push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(text(r.name.clone()).size(13).color(c.text).font(SEMI))
            .push(mono(c, r.fetch_url.clone(), 12.0)));
    if r.push_url != r.fetch_url {
        info = info.push(small(c, format!("push URL: {}", r.push_url)));
    }
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("globe", 15.0, c.text_secondary))
        .push(container(info).width(Length::Fill))
        .push(btn_sm(
            c,
            "Edit",
            Some(lmsg(LocalMsg::EditRemoteDialog { name: r.name.clone(), url: r.fetch_url.clone() })),
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Copy URL",
            Some(Message::Command(CommandId::CopyText(format!("{} URL", r.name), r.fetch_url.clone()))),
            ButtonKind::Ghost,
        ))
        .push(btn_sm(c, "Remove", Some(lmsg(LocalMsg::RemoveRemote(r.name.clone()))), ButtonKind::Ghost));
    container(row)
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn tag_row<'a>(c: &Colors, t: &TagInfo) -> El<'a> {
    let cc = *c;
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text("#").size(14).color(c.accent).font(MONO))
        .push(text(t.name.clone()).size(13).color(c.text).font(SEMI))
        .push(mono(c, short(&t.sha), 11.5))
        .push(small(c, crate::util::relative_time_now(t.time)))
        .push(hfill())
        .push(btn_sm(
            c,
            "Copy name",
            Some(Message::Command(CommandId::CopyText("tag name".into(), t.name.clone()))),
            ButtonKind::Ghost,
        ))
        .push(btn_sm(c, "Delete", Some(lmsg(LocalMsg::DeleteTag(t.name.clone()))), ButtonKind::Ghost));
    container(row)
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn remotes_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let remotes_head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h3(c, "Remotes"))
        .push(hfill())
        .push(btn_icon_sm(c, "plus", "Add remote", Some(lmsg(LocalMsg::NewRemoteDialog)), ButtonKind::Primary));
    let remotes_list: El<'a> = common::state(c, &app.local.remotes, |remotes| {
        if remotes.is_empty() {
            return small(
                c,
                "This repository has no remotes. Use Add remote to connect one, or publish the branch to origin.",
            );
        }
        let mut inner = Column::new().spacing(6).width(Length::Fill);
        for r in remotes {
            inner = inner.push(remote_row(c, r));
        }
        inner.into()
    });
    col = col.push(card_pad(c, Column::new().spacing(10).width(Length::Fill).push(remotes_head).push(remotes_list)));

    let tags_head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h3(c, "Tags"))
        .push(hfill())
        .push(btn_sm(c, "New tag", Some(lmsg(LocalMsg::NewTagDialog)), ButtonKind::Primary))
        .push(btn_sm(c, "Push all tags", Some(lmsg(LocalMsg::PushTags)), ButtonKind::Secondary));
    let tags_list: El<'a> = common::state(c, &app.local.tags, |tags| {
        if tags.is_empty() {
            return small(c, "No tags yet. Use New tag to tag the current commit.");
        }
        let mut inner = Column::new().spacing(6).width(Length::Fill);
        for t in tags {
            inner = inner.push(tag_row(c, t));
        }
        inner.into()
    });
    col = col.push(card_pad(c, Column::new().spacing(10).width(Length::Fill).push(tags_head).push(tags_list)));

    col.into()
}

// ---------- Identity tab ----------

fn identity_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let local_name = app.local.identity_local_name.trim().to_string();
    let local_email = app.local.identity_local_email.trim().to_string();
    let can_save_local = !local_name.is_empty() && !local_email.is_empty() && !app.local.busy;

    let mut local_form = Column::new().spacing(8).width(Length::Fill)
        .push(small(c, "Used as the author of commits you create in this repository. Stored in this repository's .git/config."));
    if local_name.is_empty() || local_email.is_empty() {
        local_form = local_form.push(small(c, "No repository identity is set here yet. Commits fall back to your global Git identity until you save one."));
    }
    local_form = local_form
        .push(text("Name").size(11.5).color(c.text_secondary).font(SEMI))
        .push(input(c, "Your name", &app.local.identity_local_name, |v| Message::Local(LocalMsg::IdentityName(v))))
        .push(text("Email").size(11.5).color(c.text_secondary).font(SEMI))
        .push(input(c, "you@example.com", &app.local.identity_local_email, |v| Message::Local(LocalMsg::IdentityEmail(v))))
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(btn_sm(
                    c,
                    "Save for this repository",
                    if can_save_local {
                        Some(lmsg(LocalMsg::SaveIdentity { global: false, name: local_name.clone(), email: local_email.clone() }))
                    } else {
                        None
                    },
                    ButtonKind::Primary,
                ))
                .push(hfill())
                .push(btn_sm(c, "Reload", Some(lmsg(LocalMsg::SetTab(LocalTab::Identity))), ButtonKind::Ghost)),
        );
    col = col.push(section(c, "Identity for this repository", None, local_form.into()));

    let g_name = app.local.identity_global_name.trim().to_string();
    let g_email = app.local.identity_global_email.trim().to_string();
    let global_text = match (g_name.is_empty(), g_email.is_empty()) {
        (true, true) => "No global Git identity is configured.".to_string(),
        _ => format!(
            "{} <{}>",
            if g_name.is_empty() { "(no name)" } else { g_name.as_str() },
            if g_email.is_empty() { "(no email)" } else { g_email.as_str() }
        ),
    };
    let mut global_body = Column::new().spacing(8).width(Length::Fill)
        .push(small(c, "Inherited by repositories that have no local identity of their own."))
        .push(mono(c, global_text, 12.5));
    let saved_name = app.settings.git_identity_name.trim();
    let saved_email = app.settings.git_identity_email.trim();
    if !saved_name.is_empty() && !saved_email.is_empty() {
        global_body = global_body.push(small(
            c,
            format!("Patchwork commits use {saved_name} <{saved_email}> from Settings → Git."),
        ));
    }
    let global_body = global_body
        .push(small(c, "The global identity and the Patchwork commit identity are edited in Settings."))
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(btn_sm(
                    c,
                    "Open Git settings",
                    Some(Message::Command(CommandId::OpenSettingsSection(SettingsSection::Git))),
                    ButtonKind::Secondary,
                ))
                .push(hfill()),
        );
    col = col.push(section(c, "Global Git identity", None, global_body.into()));

    col.into()
}

#[cfg(test)]
mod tests {
    use super::{change_window, picker_options};
    use crate::state::CHANGES_PAGE_SIZE;

    fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
        items.iter().map(|(name, path)| (name.to_string(), path.to_string())).collect()
    }

    #[test]
    fn picker_uses_short_names_when_unique() {
        let repos = pairs(&[("patchwork", "C:/dev/patchwork"), ("notes", "C:/dev/notes")]);
        let options = picker_options(&repos, None);
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(labels, vec!["patchwork", "notes"]);
    }

    #[test]
    fn picker_disambiguates_duplicate_names_and_parent_collisions() {
        let repos = pairs(&[
            ("app", "C:/one/dev/app"),
            ("app", "D:/two/dev/app"),
            ("app", "E:/other/app"),
            ("lib", "C:/dev/lib"),
        ]);
        let options = picker_options(&repos, None);
        let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(
            labels,
            vec!["C:/one/dev/app", "D:/two/dev/app", "app  (other)", "lib"]
        );
    }

    #[test]
    fn picker_includes_current_repo_and_resolves_label_collisions() {
        let repos = pairs(&[("app", "C:/dev/app")]);
        let current = Some(("app".to_string(), "D:/dev/app".to_string()));
        let options = picker_options(&repos, current);
        assert_eq!(options.len(), 2);
        assert_eq!(options[0].path, "D:/dev/app");
        assert_eq!(options[0].label, "D:/dev/app");
        assert_eq!(options[1].label, "C:/dev/app");

        // The current repository is not repeated when it is already in the recent list.
        let repos = pairs(&[("patchwork", "C:/dev/patchwork")]);
        let current = Some(("patchwork".to_string(), "C:/dev/patchwork".to_string()));
        let options = picker_options(&repos, current);
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].label, "patchwork");
    }

    #[test]
    fn changes_list_shows_ten_then_load_more_adds_ten() {
        assert_eq!(CHANGES_PAGE_SIZE, 10);
        assert_eq!(change_window(0, 10), (0, 0));
        assert_eq!(change_window(7, 10), (7, 0));
        assert_eq!(change_window(10, 10), (10, 0));
        assert_eq!(change_window(11, 10), (10, 1));
        assert_eq!(change_window(25, 20), (20, 5));
        assert_eq!(change_window(25, 30), (25, 0));

        // Clicking Load more grows the limit by 10 until every file is shown.
        let total = 25;
        let mut limit = CHANGES_PAGE_SIZE;
        let mut steps = Vec::new();
        loop {
            let (shown, hidden) = change_window(total, limit);
            steps.push(shown);
            if hidden == 0 {
                break;
            }
            limit += CHANGES_PAGE_SIZE;
        }
        assert_eq!(steps, vec![10, 20, 25]);
    }

    #[test]
    fn picker_drops_identical_duplicate_entries() {
        let repos = pairs(&[
            ("patchwork", "C:/dev/patchwork"),
            ("patchwork", "C:/dev/patchwork"),
            ("patchwork", "C:/dev/patchwork/"),
            ("patchwork", "c:/dev/patchwork"),
        ]);
        let options = picker_options(&repos, None);
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].label, "patchwork");
    }
}

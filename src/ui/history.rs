//! History screen: interactive commit graph, commit details, file diffs and blame.
//!
//! Graph rows come from `layout_graph` (stored in `app.history.graph`). Each row shows the
//! commit dot in its lane, pass-through lanes of older edges and elbow connectors for merges.

use crate::app::App;
use crate::git::{BlameLine, CommitNode, DiffLineKind, DiffStatus, FileDiff};
use crate::message::Message;
use crate::state::{CommandId, CommitDetailData, GraphRow, HistoryMsg, Load, Route};
use crate::theme::Colors;
use crate::ui::common::{self as ui, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Length};

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn lane_color(c: &Colors, lane: usize) -> Color {
    match lane % 6 {
        0 => c.accent,
        1 => c.success,
        2 => c.info,
        3 => c.purple,
        4 => c.warning,
        _ => c.danger,
    }
}

fn repo_name(app: &App) -> Option<String> {
    app.history_repo()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// Colored ref chips (HEAD, branches, tags, remotes) attached to a commit.
fn ref_badges<'a>(c: &Colors, refs: &[String], limit: usize) -> Vec<El<'a>> {
    let mut out = Vec::new();
    for r in refs.iter().take(limit) {
        let kind = if r.starts_with("HEAD") {
            BadgeKind::Accent
        } else if r.starts_with("tag:") {
            BadgeKind::Info
        } else if r.contains('/') {
            BadgeKind::Neutral
        } else {
            BadgeKind::Success
        };
        out.push(ui::badge(c, r.clone(), kind));
    }
    if refs.len() > limit {
        out.push(ui::badge(c, format!("+{}", refs.len() - limit), BadgeKind::Neutral));
    }
    out
}

/// File status badge used by the history and compare screens.
pub(crate) fn status_badge<'a>(c: &Colors, s: DiffStatus) -> El<'a> {
    let (label, kind) = match s {
        DiffStatus::Added => ("Added", BadgeKind::Success),
        DiffStatus::Deleted => ("Deleted", BadgeKind::Danger),
        DiffStatus::Modified => ("Modified", BadgeKind::Info),
        DiffStatus::Renamed => ("Renamed", BadgeKind::Purple),
        DiffStatus::Binary => ("Binary", BadgeKind::Neutral),
    };
    ui::badge(c, label, kind)
}

/// Rebuild unified-diff text from a parsed `FileDiff` so it can be rendered by `common::patch_view`.
pub(crate) fn patch_text(f: &FileDiff) -> Option<String> {
    if f.hunks.is_empty() {
        return None;
    }
    let mut s = String::new();
    for h in &f.hunks {
        s.push_str(&format!("@@ -{},{} +{},{} @@", h.old_start, h.old_count, h.new_start, h.new_count));
        if !h.header.is_empty() {
            s.push(' ');
            s.push_str(&h.header);
        }
        s.push('\n');
        for l in &h.lines {
            match l.kind {
                DiffLineKind::Context => s.push(' '),
                DiffLineKind::Add => s.push('+'),
                DiffLineKind::Del => s.push('-'),
                DiffLineKind::NoNewline => s.push('\\'),
            }
            s.push_str(&l.content);
            s.push('\n');
        }
    }
    Some(s)
}

/// Selectable changed-file row shared with the compare screen.
pub(crate) fn file_row<'a>(c: &Colors, f: &FileDiff, selected: bool, msg: Message) -> El<'a> {
    let cc = *c;
    let accent = c.accent;
    let sel_bg = c.accent_soft;
    let mut label = f.display_path().to_string();
    if let (Some(old), Some(new)) = (&f.old_path, &f.new_path) {
        if old != new {
            label = format!("{old} → {new}");
        }
    }
    let mut r = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(status_badge(c, f.status()))
        .push(text(label).size(12.5).color(c.text).font(ui::MONO));
    r = r.push(ui::hfill());
    if f.binary {
        r = r.push(ui::small(c, "binary"));
    } else {
        r = r.push(ui::mono_colored(format!("+{}", f.additions), 12.0, c.success));
        r = r.push(ui::mono_colored(format!("-{}", f.deletions), 12.0, c.danger));
    }
    button(
        container(r).width(Length::Fill).padding([5, 8]).style(move |_t| container::Style {
            background: if selected { Some(Background::Color(sel_bg)) } else { None },
            border: Border {
                color: if selected { accent } else { Color::TRANSPARENT },
                width: if selected { 1.0 } else { 0.0 },
                radius: 10.0.into(),
            },
            ..container::Style::default()
        }),
    )
    .width(Length::Fill)
    .padding(0)
    .style(move |_t, s| style::button_style(&cc, ButtonKind::Ghost)(_t, s))
    .on_press(msg)
    .into()
}

/// Unified diff card for one file.
pub(crate) fn diff_card<'a>(c: &Colors, f: &FileDiff) -> El<'a> {
    let mut col = Column::new().spacing(8).width(Length::Fill);
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(ui::h3(c, f.display_path().to_string()))
        .push(status_badge(c, f.status()))
        .push(ui::hfill());
    if !f.binary {
        head = head.push(ui::mono_colored(format!("+{}", f.additions), 12.0, c.success));
        head = head.push(ui::mono_colored(format!("-{}", f.deletions), 12.0, c.danger));
    }
    col = col.push(head);
    if f.binary {
        col = col.push(ui::small(c, "Binary file — no textual diff is available."));
    } else {
        match patch_text(f) {
            Some(p) => col = col.push(ui::patch_view(c, Some(&p))),
            None => col = col.push(ui::small(c, "No textual changes in this file (mode or metadata change only).")),
        }
    }
    ui::card_pad(c, col)
}

fn lane_count(graph: &[GraphRow]) -> usize {
    let mut max = 0usize;
    for g in graph {
        max = max.max(g.lane + 1);
        for e in &g.edges {
            max = max.max(e.to_lane + 1).max(e.color_lane + 1);
        }
    }
    max.clamp(1, 10)
}

/// For every row, which lanes are crossed by edges from older rows, and the color lane of that edge.
fn compute_verticals(graph: &[GraphRow], rows: usize, lanes: usize) -> Vec<Vec<Option<usize>>> {
    let mut vert = vec![vec![None; lanes]; rows];
    for (j, g) in graph.iter().enumerate().take(rows) {
        for e in &g.edges {
            if e.to_lane >= lanes {
                continue;
            }
            let end = e.to_row.min(rows);
            let mut r = j + 1;
            while r < end {
                if vert[r][e.to_lane].is_none() {
                    vert[r][e.to_lane] = Some(e.color_lane);
                }
                r += 1;
            }
        }
    }
    vert
}

fn graph_cells<'a>(c: &Colors, row_idx: usize, row_lane: usize, graph_row: Option<&GraphRow>, vert_row: &[Option<usize>], lanes: usize) -> Vec<El<'a>> {
    let row_lane = row_lane.min(lanes.saturating_sub(1));
    let mut horiz: Vec<Option<(char, usize)>> = vec![None; lanes];
    if let Some(g) = graph_row {
        for e in &g.edges {
            if e.to_lane >= lanes || e.to_lane == row_lane {
                continue;
            }
            let (lo, hi) = if row_lane < e.to_lane { (row_lane, e.to_lane) } else { (e.to_lane, row_lane) };
            for l in (lo + 1)..hi {
                if horiz[l].is_none() {
                    horiz[l] = Some(('─', e.color_lane));
                }
            }
            if e.to_lane > row_lane {
                horiz[e.to_lane] = Some(('╭', e.color_lane));
            } else {
                horiz[e.to_lane] = Some(('╮', e.color_lane));
            }
        }
    }
    let _ = row_idx;
    let mut cells = Vec::with_capacity(lanes);
    for l in 0..lanes {
        let (ch, color): (String, Color) = if l == row_lane {
            ("●".to_string(), lane_color(c, graph_row.map(|g| g.lane).unwrap_or(0)))
        } else if let Some((ch, cl)) = horiz.get(l).and_then(|x| *x) {
            (ch.to_string(), lane_color(c, cl))
        } else if let Some(cl) = vert_row.get(l).and_then(|x| *x) {
            ("│".to_string(), lane_color(c, cl))
        } else {
            (" ".to_string(), c.text_muted)
        };
        cells.push(ui::mono_colored(ch, 13.0, color));
    }
    cells
}

fn commit_row<'a>(
    app: &'a App,
    idx: usize,
    commit: &CommitNode,
    lanes: usize,
    vert_row: &[Option<usize>],
) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let selected = app.history.selected.as_deref() == Some(commit.sha.as_str());
    let accent = c.accent;
    let sel_bg = c.accent_soft;
    let graph_row = app.history.graph.get(idx);
    let row_lane = graph_row.map(|g| g.lane).unwrap_or(0);
    let cells = graph_cells(c, idx, row_lane, graph_row, vert_row, lanes);
    let graph_el = Row::with_children(cells).spacing(0).width(Length::Fixed(lanes as f32 * 15.0));
    let mut info = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(graph_el)
        .push(ui::mono(c, short(&commit.sha), 12.0))
        .push(text(crate::util::truncate(&commit.summary, 74)).size(13.0).color(c.text));
    for b in ref_badges(c, &commit.refs, 2) {
        info = info.push(b);
    }
    info = info
        .push(ui::hfill())
        .push(ui::small(c, format!("{} · {}", commit.author, crate::util::relative_time_now(commit.time))));
    button(
        container(info).width(Length::Fill).padding([4, 8]).style(move |_t| container::Style {
            background: if selected { Some(Background::Color(sel_bg)) } else { None },
            border: Border {
                color: if selected { accent } else { Color::TRANSPARENT },
                width: if selected { 1.0 } else { 0.0 },
                radius: 10.0.into(),
            },
            ..container::Style::default()
        }),
    )
    .width(Length::Fill)
    .padding(0)
    .style(move |_t, s| style::button_style(&cc, ButtonKind::Ghost)(_t, s))
    .on_press(Message::History(HistoryMsg::Select(idx)))
    .into()
}

fn left_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let h = &app.history;
    let mut col = Column::new().spacing(8).width(Length::Fill);

    // Search controls: message text, author, date range, ref scope and explicit Search.
    col = col.push(
        Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(container(ui::input_submit(
                c,
                "Search commit messages…",
                &h.filter,
                |v| Message::History(HistoryMsg::Filter(v)),
                Some(Message::History(HistoryMsg::Search)),
            )).width(Length::Fill))
            .push(ui::btn(c, "Search", Some(Message::History(HistoryMsg::Search)), ButtonKind::Primary))
            .push(ui::btn(c, "Clear", Some(Message::History(HistoryMsg::ClearSearch)), ButtonKind::Ghost)),
    );
    col = col.push(
        Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(container(ui::input_submit(
                c,
                "Filter by author (name or email)",
                &h.author_filter,
                |v| Message::History(HistoryMsg::AuthorFilter(v)),
                Some(Message::History(HistoryMsg::Search)),
            )).width(Length::Fill))
            .push(container(ui::input_submit(
                c,
                "From date",
                &h.date_from,
                |v| Message::History(HistoryMsg::DateFrom(v)),
                Some(Message::History(HistoryMsg::Search)),
            )).width(Length::Fixed(118.0)))
            .push(container(ui::input_submit(
                c,
                "To date",
                &h.date_to,
                |v| Message::History(HistoryMsg::DateTo(v)),
                Some(Message::History(HistoryMsg::Search)),
            )).width(Length::Fixed(118.0))),
    );
    col = col.push(
        Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(ui::check(c, "All branches and tags", h.all_refs, |b| Message::History(HistoryMsg::AllRefs(b))))
            .push(ui::small(c, "Dates accept YYYY-MM-DD, ISO 8601 or relative values such as 2 weeks ago.")),
    );
    if h.search_active {
        col = col.push(ui::small(c, "Search results come from git log with your message, author, date and ref filters."));
    }

    let content: El<'a> = match &app.history.commits {
        Load::Idle | Load::Loading => ui::loading(c, "Reading commit history…"),
        Load::Failed(e) => ui::error_box(c, e, Some(Message::Command(CommandId::Refresh))),
        Load::Ready(commits) => {
            if commits.is_empty() {
                if h.search_active {
                    ui::empty(c, "filter", "No matching commits", "Adjust the message, author, date range or ref scope, then search again.")
                } else {
                    ui::empty(
                        c,
                        "commit",
                        "No commits yet",
                        "Create a commit in this repository to start its history.",
                    )
                }
            } else {
                let lanes = lane_count(&app.history.graph);
                let verticals = compute_verticals(&app.history.graph, commits.len(), lanes);
                let mut outer = Column::new().spacing(8).width(Length::Fill);
                outer = outer.push(ui::small(
                    c,
                    if h.search_active {
                        format!("{} matching commit(s)", commits.len())
                    } else {
                        format!("{} loaded commit(s)", commits.len())
                    },
                ));
                let mut list = Column::new().spacing(2).width(Length::Fill);
                for (idx, commit) in commits.iter().enumerate() {
                    let vert_row: &[Option<usize>] = verticals.get(idx).map(|v| v.as_slice()).unwrap_or(&[]);
                    list = list.push(commit_row(app, idx, commit, lanes, vert_row));
                }
                outer = outer.push(list);
                let cap = if h.search_active { 1000 } else { 2000 };
                if commits.len() >= h.limit && h.limit < cap {
                    outer = outer.push(ui::btn_icon(
                        c,
                        "plus",
                        Some(&format!("Load more ({} of up to {cap})", h.limit)),
                        Some(Message::History(HistoryMsg::LoadMore)),
                        ButtonKind::Secondary,
                    ));
                } else if commits.len() >= h.limit && h.search_active {
                    outer = outer.push(ui::small(c, "Search limit reached (1000 commits). Narrow the message, author or date filters to find older matches."));
                } else if commits.len() >= h.limit {
                    outer = outer.push(ui::small(c, "History limit reached (2000 commits). Search with filters or use Compare for older ranges."));
                } else if h.search_active {
                    outer = outer.push(ui::small(c, "Select a commit to open its details, changed files and diffs."));
                }
                outer.into()
            }
        }
    };
    col = col.push(content);
    ui::scroll(c, container(col).padding(14).width(Length::Fill)).into()
}

fn blame_block<'a>(c: &'a Colors, load: &'a Load<(String, Vec<BlameLine>)>) -> El<'a> {
    match load {
        Load::Idle | Load::Loading => ui::loading(c, "Running git blame…"),
        Load::Failed(e) => ui::error_box(c, e, None),
        Load::Ready((path, lines)) => {
            let shown = lines.len().min(4000);
            let mut col = Column::new().spacing(0).width(Length::Fill);
            col = col.push(ui::small(
                c,
                format!(
                    "Blame for {path} — {} lines{}",
                    lines.len(),
                    if lines.len() > shown { format!(" (showing first {shown})") } else { String::new() }
                ),
            ));
            for l in lines.iter().take(shown) {
                let r = Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(container(ui::mono(c, format!("{:>4}", l.line_no), 11.5)).width(Length::Fixed(40.0)))
                    .push(container(ui::mono(c, short(&l.sha), 11.5)).width(Length::Fixed(62.0)))
                    .push(container(ui::small(c, crate::util::truncate(&l.author, 16))).width(Length::Fixed(112.0)))
                    .push(container(ui::small(c, crate::util::relative_time_now(l.time))).width(Length::Fixed(68.0)))
                    .push(text(l.content.clone()).size(12.0).color(c.text).font(ui::MONO));
                col = col.push(container(r).padding([1, 4]).width(Length::Fill));
            }
            ui::section(c, "Blame", None, col.into())
        }
    }
}

fn detail_view<'a>(app: &'a App, d: &'a CommitDetailData) -> El<'a> {
    let c = &app.colors;
    let m = &d.meta;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(ui::h2(c, m.summary().to_string()))
        .push(ui::hfill());
    if let Some(repo_path) = app.history_repo() {
        let path = repo_path.to_string_lossy().into_owned();
        head = head
            .push(ui::btn_sm(
                c,
                "Cherry-pick",
                Some(Message::Local(crate::state::LocalMsg::CherryPickCommit { path: path.clone(), sha: m.sha.clone() })),
                ButtonKind::Secondary,
            ))
            .push(ui::btn_sm(
                c,
                "Revert",
                Some(Message::Local(crate::state::LocalMsg::RevertCommit { path, sha: m.sha.clone() })),
                ButtonKind::Secondary,
            ));
    }
    head = head
        .push(ui::btn_sm(
            c,
            "Copy SHA",
            Some(Message::Command(CommandId::CopyText("Commit SHA".into(), m.sha.clone()))),
            ButtonKind::Ghost,
        ))
        .push(ui::btn_icon(c, "external", Some("Open on GitHub"), Some(Message::History(HistoryMsg::OpenInBrowser)), ButtonKind::Ghost))
        .push(ui::btn_icon(c, "x", None, Some(Message::History(HistoryMsg::CloseDetail)), ButtonKind::Ghost));
    col = col.push(head);

    let mut sha_row = Row::new().spacing(6).align_y(Alignment::Center).push(ui::mono(c, m.sha.clone(), 12.0));
    for b in ref_badges(c, &m.refs, 6) {
        sha_row = sha_row.push(b);
    }
    col = col.push(sha_row);

    let body_text = m.body();
    if !body_text.is_empty() {
        col = col.push(ui::para(c, body_text));
    }

    let meta = Column::new()
        .spacing(6)
        .push(ui::kv(c, "Author", format!("{} <{}>", m.author, m.author_email)))
        .push(ui::kv(c, "Authored", crate::util::format_timestamp(m.authored_at)))
        .push(ui::kv(c, "Committer", format!("{} <{}>", m.committer, m.committer_email)))
        .push(ui::kv(c, "Committed", crate::util::format_timestamp(m.committed_at)))
        .push(ui::kv(
            c,
            "Parents",
            if m.parents.is_empty() {
                "None (root commit)".to_string()
            } else {
                m.parents.iter().map(|p| short(p)).collect::<Vec<_>>().join(", ")
            },
        ));
    col = col.push(ui::card_pad(c, meta));

    let adds: u32 = d.diffs.iter().map(|f| f.additions).sum();
    let dels: u32 = d.diffs.iter().map(|f| f.deletions).sum();
    let stats = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(ui::h3(
            c,
            format!("{} changed {}", d.diffs.len(), if d.diffs.len() == 1 { "file" } else { "files" }),
        ))
        .push(ui::mono_colored(format!("+{adds}"), 12.0, c.success))
        .push(ui::mono_colored(format!("-{dels}"), 12.0, c.danger));
    col = col.push(stats);

    if d.diffs.is_empty() {
        col = col.push(ui::empty(
            c,
            "file",
            "No file changes",
            "This commit does not change file contents (for example, it is a merge commit or an empty commit).",
        ));
    } else {
        let mut files = Column::new().spacing(2).width(Length::Fill);
        for (i, f) in d.diffs.iter().enumerate() {
            files = files.push(file_row(c, f, i == d.selected_file, Message::History(HistoryMsg::SelectFile(i))));
        }
        col = col.push(ui::card_pad(c, files));
        let sel_idx = if d.selected_file < d.diffs.len() { d.selected_file } else { 0 };
        if let Some(f) = d.diffs.get(sel_idx) {
            col = col.push(diff_card(c, f));
            let path = f.display_path().to_string();
            let blame_btn = ui::btn_icon(
                c,
                "user",
                Some("Blame this file"),
                Some(Message::History(HistoryMsg::BlameFile(path.clone()))),
                ButtonKind::Secondary,
            );
            col = col.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(ui::h3(c, format!("File: {path}")))
                    .push(ui::hfill())
                    .push(blame_btn),
            );
            if let Some(blame) = &d.blame_lines {
                col = col.push(blame_block(c, blame));
            }
        }
    }

    if let Some((path, commits)) = &d.history_of_file {
        let mut hist = Column::new().spacing(4);
        hist = hist.push(ui::h3(c, format!("History of {path}")));
        if commits.is_empty() {
            hist = hist.push(ui::small(c, "No commits found for this file."));
        }
        for cm in commits.iter().take(50) {
            hist = hist.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(ui::mono(c, short(&cm.sha), 12.0))
                    .push(text(crate::util::truncate(&cm.summary, 70)).size(12.5).color(c.text))
                    .push(ui::hfill())
                    .push(ui::small(c, crate::util::relative_time_now(cm.time))),
            );
        }
        col = col.push(ui::card_pad(c, hist));
    }
    col.into()
}

fn selected_index(app: &App) -> Option<usize> {
    let sha = app.history.selected.as_deref()?;
    let commits = app.history.commits.ready()?;
    commits.iter().position(|cm| cm.sha == sha)
}

fn right_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let inner: El<'a> = match &app.history.detail {
        None => ui::empty(
            c,
            "commit",
            "Select a commit",
            "Pick a commit from the graph to inspect its message, changed files and blame.",
        ),
        Some(Load::Idle) | Some(Load::Loading) => ui::loading(c, "Loading commit…"),
        Some(Load::Failed(e)) => {
            let retry = selected_index(app).map(|i| Message::History(HistoryMsg::Select(i)));
            ui::error_box(c, e, retry)
        }
        Some(Load::Ready(d)) => detail_view(app, d),
    };
    ui::scroll(c, container(inner).padding(16).width(Length::Fill)).into()
}

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let repo = repo_name(app);
    let actions = vec![
        ui::tip(
            c,
            ui::icon_btn(c, "refresh", Some(Message::Command(CommandId::Refresh)), ButtonKind::Ghost),
            "Refresh history",
        ),
        ui::btn_icon_sm(c, "layers", "Compare", Some(Message::Nav(Route::Compare)), ButtonKind::Secondary),
    ];
    let subtitle = match &repo {
        Some(r) => format!("{r} · commit graph, details and blame"),
        None => "commit graph, details and blame".to_string(),
    };
    if app.history_repo().is_none() {
        let content: El<'_> = Column::new()
            .spacing(12)
            .align_x(Alignment::Center)
            .push(ui::empty(
                c,
                "commit",
                "No repository selected",
                "Open a local repository to browse its commit graph, inspect diffs and run blame.",
            ))
            .push(ui::btn(c, "Open Local changes", Some(Message::Nav(Route::Local)), ButtonKind::Primary))
            .into();
        return ui::page(c, "History", Some(&subtitle), actions, content);
    }
    // Split panes each scroll on their own and need the full page height, so no outer
    // scrollable is used (a fill-height row inside one would resolve against an unbounded
    // height and break the layout).
    let cb = *c;
    let panes: El<'_> = Row::new()
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(container(left_panel(app)).width(Length::FillPortion(11)).height(Length::Fill))
        .push(
            container(Space::new(Length::Fixed(1.0), Length::Fill)).style(move |_t| container::Style {
                background: Some(Background::Color(cb.border)),
                ..container::Style::default()
            }),
        )
        .push(container(right_panel(app)).width(Length::FillPortion(10)).height(Length::Fill))
        .into();
    ui::page_fixed(c, "History", Some(&subtitle), actions, panes)
}

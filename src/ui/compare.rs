//! Repository compare screen: branches, commits and file diffs between two refs.

use crate::app::App;
use crate::git::{CommitNode, DiffLineKind, FileDiff};
use crate::message::Message;
use crate::state::{CommandId, CompareMsg, Load, Route};
use crate::theme::Colors;
use crate::ui::common::{self as ui, text, El};
use crate::ui::history::{diff_card, file_row};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, Column, Row};
use iced::{Alignment, Background, Color, Length};

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn side_cell<'a>(c: &Colors, no: Option<u32>, content: &str, bg: Option<Color>, fg: Color) -> El<'a> {
    let r = Row::new()
        .spacing(6)
        .align_y(Alignment::Start)
        .push(container(ui::mono_colored(no.map(|n| n.to_string()).unwrap_or_default(), 11.0, c.text_muted)).width(Length::Fixed(36.0)))
        .push(ui::mono_colored(content.to_string(), 12.0, fg));
    let cell = container(r).width(Length::FillPortion(1)).padding([1, 4]);
    match bg {
        Some(bg) => cell
            .style(move |_t| container::Style {
                background: Some(Background::Color(bg)),
                ..container::Style::default()
            })
            .into(),
        None => cell.into(),
    }
}

/// Side-by-side diff: old lines on the left, new lines on the right, grouped by hunk.
fn side_by_side<'a>(c: &Colors, f: &FileDiff) -> El<'a> {
    let cc = *c;
    let mut col = Column::new().spacing(0).width(Length::Fill);
    for h in &f.hunks {
        let hdr = format!("@@ -{},{} +{},{} @@ {}", h.old_start, h.old_count, h.new_start, h.new_count, h.header);
        let hcell = container(ui::mono_colored(hdr, 12.0, cc.hunk_fg))
            .width(Length::Fill)
            .padding([2, 6])
            .style(move |_t| container::Style {
                background: Some(Background::Color(cc.hunk_bg)),
                ..container::Style::default()
            });
        col = col.push(hcell);
        for l in &h.lines {
            let row = match l.kind {
                DiffLineKind::Context => Row::new()
                    .width(Length::Fill)
                    .push(side_cell(c, l.old_no, &l.content, None, c.text))
                    .push(side_cell(c, l.new_no, &l.content, None, c.text)),
                DiffLineKind::Del => Row::new()
                    .width(Length::Fill)
                    .push(side_cell(c, l.old_no, &l.content, Some(c.del_bg), c.del_fg))
                    .push(side_cell(c, l.new_no, "", None, c.text_muted)),
                DiffLineKind::Add => Row::new()
                    .width(Length::Fill)
                    .push(side_cell(c, l.old_no, "", None, c.text_muted))
                    .push(side_cell(c, l.new_no, &l.content, Some(c.add_bg), c.add_fg)),
                DiffLineKind::NoNewline => Row::new()
                    .width(Length::Fill)
                    .push(side_cell(c, l.old_no, &l.content, None, c.text_muted))
                    .push(side_cell(c, l.new_no, &l.content, None, c.text_muted)),
            };
            col = col.push(row);
        }
    }
    container(col).width(Length::Fill).padding([6, 0]).into()
}

fn side_by_side_card<'a>(c: &Colors, f: &FileDiff) -> El<'a> {
    let mut col = Column::new().spacing(8).width(Length::Fill);
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(ui::h3(c, f.display_path().to_string()))
        .push(super::history::status_badge(c, f.status()))
        .push(ui::hfill());
    if !f.binary {
        head = head.push(ui::mono_colored(format!("+{}", f.additions), 12.0, c.success));
        head = head.push(ui::mono_colored(format!("-{}", f.deletions), 12.0, c.danger));
    }
    col = col.push(head);
    if f.binary {
        col = col.push(ui::small(c, "Binary file — no textual diff is available."));
    } else if f.hunks.is_empty() {
        col = col.push(ui::small(c, "No textual changes in this file (mode or metadata change only)."));
    } else {
        col = col.push(side_by_side(c, f));
    }
    ui::card_pad(c, col)
}

fn commits_list<'a>(c: &'a Colors, commits: &'a [CommitNode]) -> El<'a> {
    if commits.is_empty() {
        return ui::small(c, "No commits are unique to the head branch.");
    }
    let cc = *c;
    let mut col = Column::new().spacing(2).width(Length::Fill);
    for cm in commits {
        let r = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(ui::mono(c, short(&cm.sha), 12.0))
            .push(text(crate::util::truncate(&cm.summary, 80)).size(13.0).color(c.text))
            .push(ui::hfill())
            .push(ui::small(c, format!("{} · {}", cm.author, crate::util::relative_time_now(cm.time))));
        let btn = button(container(r).width(Length::Fill).padding([5, 8]))
            .width(Length::Fill)
            .padding(0)
            .style(move |_t, s| style::button_style(&cc, ButtonKind::Ghost)(_t, s))
            .on_press(Message::Compare(CompareMsg::OpenCommit(cm.sha.clone())));
        col = col.push(btn);
    }
    col.into()
}

fn selector<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let st = &app.compare;
    match &st.branches {
        Load::Idle | Load::Loading => ui::loading(c, "Reading branches…"),
        Load::Failed(e) => ui::error_box(c, e, Some(Message::Command(CommandId::Refresh))),
        Load::Ready(branches) => {
            let names: Vec<String> = branches.iter().filter(|b| !b.is_remote).map(|b| b.name.clone()).collect();
            if names.is_empty() {
                return ui::empty(c, "branch", "No branches found", "This repository has no local branches to compare.");
            }
            let base_sel = if st.base.is_empty() { None } else { Some(st.base.clone()) };
            let head_sel = if st.head.is_empty() { None } else { Some(st.head.clone()) };
            let can_run = !st.loading && !st.base.is_empty() && !st.head.is_empty();
            let mut r = Row::new().spacing(8).align_y(Alignment::Center);
            r = r.push(text("Base".to_string()).size(12.0).color(c.text_secondary).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT }));
            r = r.push(ui::pick(c, names.clone(), base_sel, "Base branch", |v| Message::Compare(CompareMsg::Base(v))));
            r = r.push(ui::icon_btn(
                c,
                "chevron-right",
                Some(Message::Compare(CompareMsg::Swap)),
                ButtonKind::Ghost,
            ));
            r = r.push(text("Head".to_string()).size(12.0).color(c.text_secondary).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT }));
            r = r.push(ui::pick(c, names, head_sel, "Head branch", |v| Message::Compare(CompareMsg::Head(v))));
            r = r.push(ui::btn_icon(
                c,
                "play",
                Some("Compare"),
                if can_run { Some(Message::Compare(CompareMsg::Run)) } else { None },
                ButtonKind::Primary,
            ));
            r = r.push(ui::hfill());
            r = r.push(ui::btn_icon(
                c,
                "layers",
                Some(if st.side_by_side { "Unified view" } else { "Side-by-side view" }),
                Some(Message::Compare(CompareMsg::ToggleMode)),
                ButtonKind::Secondary,
            ));
            ui::card_pad(c, r)
        }
    }
}

fn result_view<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let st = &app.compare;
    match &st.result {
        Load::Idle => ui::empty(
            c,
            "layers",
            "Choose branches to compare",
            "Pick a base and a head branch above. The commits and file changes that differ between them appear here.",
        ),
        Load::Loading => ui::loading(c, "Comparing branches…"),
        Load::Failed(e) => ui::error_box(c, e, Some(Message::Compare(CompareMsg::Run))),
        Load::Ready(data) => {
            if data.commits.is_empty() && data.diffs.is_empty() {
                return ui::empty(
                    c,
                    "check",
                    "No differences",
                    "There are no commits or file changes between the selected base and head.",
                );
            }
            let adds: u32 = data.diffs.iter().map(|f| f.additions).sum();
            let dels: u32 = data.diffs.iter().map(|f| f.deletions).sum();
            let mut col = Column::new().spacing(14).width(Length::Fill);
            let summary = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(ui::badge(c, format!("{} ahead", data.ahead), BadgeKind::Info))
                .push(ui::badge(c, format!("{} behind", data.behind), BadgeKind::Warning))
                .push(ui::badge(
                    c,
                    format!("{} {}", data.commits.len(), if data.commits.len() == 1 { "commit" } else { "commits" }),
                    BadgeKind::Neutral,
                ))
                .push(ui::badge(
                    c,
                    format!("{} changed {}", data.diffs.len(), if data.diffs.len() == 1 { "file" } else { "files" }),
                    BadgeKind::Neutral,
                ))
                .push(ui::mono_colored(format!("+{adds}"), 12.5, c.success))
                .push(ui::mono_colored(format!("-{dels}"), 12.5, c.danger));
            col = col.push(ui::card_pad(c, summary));

            col = col.push(ui::section(
                c,
                &format!("Commits in {} not in {} ({})", if st.head.is_empty() { "head" } else { &st.head }, if st.base.is_empty() { "base" } else { &st.base }, data.commits.len()),
                Some(ui::small(c, "Select a commit to open it in History")),
                commits_list(c, &data.commits),
            ));

            if data.diffs.is_empty() {
                col = col.push(ui::section(
                    c,
                    "Files changed (0)",
                    None,
                    ui::small(c, "No file content changes between these refs."),
                ));
            } else {
                let sel = st.selected_file.min(data.diffs.len() - 1);
                let mut files = Column::new().spacing(2).width(Length::Fill);
                for (i, f) in data.diffs.iter().enumerate() {
                    files = files.push(file_row(c, f, i == sel, Message::Compare(CompareMsg::SelectFile(i))));
                }
                col = col.push(ui::section(
                    c,
                    &format!("Files changed ({})", data.diffs.len()),
                    Some(ui::small(c, if st.side_by_side { "Side-by-side diff" } else { "Unified diff" })),
                    files.into(),
                ));
                let f = &data.diffs[sel];
                col = col.push(if st.side_by_side { side_by_side_card(c, f) } else { diff_card(c, f) });
            }
            col.into()
        }
    }
}

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let repo = app
        .compare_repo()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()));
    let actions = vec![
        ui::btn_icon(c, "refresh", Some("Refresh"), Some(Message::Command(CommandId::Refresh)), ButtonKind::Secondary),
        ui::btn_icon(c, "commit", Some("History"), Some(Message::Nav(Route::History)), ButtonKind::Secondary),
        ui::btn_icon(c, "folder-open", Some("Local changes"), Some(Message::Nav(Route::Local)), ButtonKind::Ghost),
    ];
    let subtitle = match &repo {
        Some(r) => format!("{r} · compare branches, commits and file changes"),
        None => "compare branches, commits and file changes".to_string(),
    };
    let content: El<'_> = if app.compare_repo().is_none() {
        Column::new()
            .spacing(12)
            .align_x(Alignment::Center)
            .push(ui::empty(
                c,
                "layers",
                "No repository selected",
                "Open a local repository to compare branches and see the commits and file changes between them.",
            ))
            .push(ui::btn(c, "Open Local changes", Some(Message::Nav(Route::Local)), ButtonKind::Primary))
            .into()
    } else {
        Column::new()
            .spacing(14)
            .width(Length::Fill)
            .push(selector(app))
            .push(result_view(app))
            .into()
    };
    ui::page(c, "Compare", Some(&subtitle), actions, content)
}

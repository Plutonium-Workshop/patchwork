//! Git command history: operations performed through Patchwork, with redacted outputs,
//! success/failure status, search and filters.

use crate::app::App;
use crate::db::GitCommandRow;
use crate::message::Message;
use crate::state::{GitHistoryFilter, GitHistoryMsg, Load, Route};
use crate::theme::Colors;
use crate::ui::common::{self as ui, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, scrollable, Column, Row};
use iced::{Alignment, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };
const MONO: Font = Font { family: iced::font::Family::Monospace, weight: iced::font::Weight::Normal, ..Font::DEFAULT };

fn hmsg(m: GitHistoryMsg) -> Message {
    Message::GitHistory(m)
}

fn when(ts: i64) -> String {
    crate::util::relative_time_now(ts)
}

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let st = &app.git_history;
    let entries_count = st.entries.ready().map(|e| e.len()).unwrap_or(0);
    let actions = vec![
        ui::btn_icon(c, "refresh", Some("Refresh"), Some(hmsg(GitHistoryMsg::Refresh)), ButtonKind::Secondary),
        ui::btn_icon(
            c,
            "trash",
            Some("Clear history"),
            if entries_count > 0 { Some(hmsg(GitHistoryMsg::Clear)) } else { None },
            ButtonKind::Ghost,
        ),
        ui::btn_icon(c, "commit", Some("Local changes"), Some(Message::Nav(Route::Local)), ButtonKind::Ghost),
    ];

    let mut col = Column::new().spacing(12).width(Length::Fill);

    // Search + status filter
    let mut filters = Row::new().spacing(6).align_y(Alignment::Center);
    for f in GitHistoryFilter::ALL {
        let active = st.filter == f;
        filters = filters.push(ui::btn_sm(
            c,
            f.label(),
            Some(hmsg(GitHistoryMsg::SetFilter(f))),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    let search_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(container(ui::input_submit(
            c,
            "Search commands, repositories, paths or output…",
            &st.query,
            |q| hmsg(GitHistoryMsg::Query(q)),
            Some(hmsg(GitHistoryMsg::Search)),
        )).width(Length::Fill))
        .push(ui::btn(c, "Search", Some(hmsg(GitHistoryMsg::Search)), ButtonKind::Primary))
        .push(filters);
    col = col.push(search_row);

    col = col.push(ui::small(
        c,
        "History records Git operations run through Patchwork. Tokens, URL credentials and sensitive arguments are redacted before saving. Outputs are stored locally in the Patchwork database.",
    ));

    let selected_id = st.selected;
    let entries = match &st.entries {
        Load::Ready(list) => Some(list.as_slice()),
        Load::Failed(e) => {
            col = col.push(ui::error_box(c, e, Some(hmsg(GitHistoryMsg::Refresh))));
            None
        }
        Load::Idle | Load::Loading => {
            col = col.push(ui::loading(c, "Loading Git command history…"));
            None
        }
    };

    if let Some(entries) = entries {
        if entries.is_empty() {
            let (title, detail) = if st.query.trim().is_empty() && st.filter == GitHistoryFilter::All {
                ("No Git operations recorded yet", "Fetch, pull, push, commit, branch, stash, merge and other Git actions you run in Patchwork appear here with their results and output.")
            } else {
                ("No matching commands", "Change the search text or status filter, then search again.")
            };
            col = col.push(ui::empty(c, "clock", title, detail));
        } else {
            col = col.push(ui::small(c, format!("Showing {} recorded operation(s)", entries.len())));
            let mut list = Column::new().spacing(6).width(Length::Fill);
            for entry in entries {
                list = list.push(history_row(c, entry, selected_id == Some(entry.id)));
            }
            col = col.push(list);
            if let Some(entry) = selected_id.and_then(|id| entries.iter().find(|e| e.id == id)) {
                col = col.push(detail_card(c, entry));
            } else {
                col = col.push(ui::small(c, "Select an operation to inspect its command output."));
            }
        }
    }

    ui::page(
        c,
        "Git command history",
        Some("Git operations performed through Patchwork · success and failure results with inspectable output"),
        actions,
        col.into(),
    )
}

fn history_row<'a>(c: &Colors, e: &GitCommandRow, selected: bool) -> El<'a> {
    let cc = *c;
    let (label, kind) = if e.success { ("Succeeded", BadgeKind::Success) } else { ("Failed", BadgeKind::Danger) };
    let top = Row::new().spacing(8).align_y(Alignment::Center)
        .push(ui::icons::icon(if e.success { "check" } else { "alert" }, 14.0, if e.success { c.success } else { c.danger }))
        .push(text(e.command.clone()).size(13.5).color(c.text).font(SEMI))
        .push(ui::mono(c, e.invocation.clone(), 11.5))
        .push(ui::badge(c, label, kind))
        .push(ui::hfill())
        .push(ui::small(c, when(e.created_at)));
    let meta = Row::new().spacing(8).align_y(Alignment::Center)
        .push(ui::icons::icon("folder", 12.0, c.text_muted))
        .push(text(e.repo_name.clone()).size(12.0).color(c.text_secondary))
        .push(ui::mono(c, e.repo_path.clone(), 11.0))
        .push(ui::hfill())
        .push(ui::small(c, if selected { "Selected" } else { "View output" }));
    let inner = Column::new().spacing(3).width(Length::Fill).push(top).push(meta);
    button(
        container(inner)
            .padding([7, 10])
            .width(Length::Fill)
            .style(move |_t| container::Style {
                background: Some(iced::Background::Color(if selected { cc.accent_soft } else { cc.elevated })),
                border: iced::Border { color: if selected { cc.accent } else { cc.border }, width: 1.0, radius: 6.0.into() },
                ..container::Style::default()
            }),
    )
    .width(Length::Fill)
    .padding(0)
    .style(move |_t, s| style::button_style(&cc, ButtonKind::Ghost)(_t, s))
    .on_press(hmsg(GitHistoryMsg::Select(e.id)))
    .into()
}

fn detail_card<'a>(c: &Colors, e: &GitCommandRow) -> El<'a> {
    let cc = *c;
    let mut head = Row::new().spacing(8).align_y(Alignment::Center)
        .push(ui::h3(c, format!("{} · {}", e.command, e.invocation)))
        .push(ui::hfill())
        .push(ui::badge(c, if e.success { "Succeeded" } else { "Failed" }, if e.success { BadgeKind::Success } else { BadgeKind::Danger }))
        .push(ui::small(c, when(e.created_at)));
    if !e.repo_path.is_empty() {
        head = head.push(ui::btn_sm(
            c,
            "Copy output",
            Some(Message::Command(crate::state::CommandId::CopyText("command output".into(), e.output.clone()))),
            ButtonKind::Ghost,
        ));
    }
    let mut col = Column::new().spacing(8).width(Length::Fill).push(head);
    let meta = Row::new().spacing(14).align_y(Alignment::Center)
        .push(ui::kv(c, "Repository", e.repo_name.clone()))
        .push(ui::kv(c, "Path", e.repo_path.clone()))
        .push(ui::kv(c, "Recorded", format!("{} (#{})", when(e.created_at), e.id)));
    col = col.push(meta);
    col = col.push(ui::h3(c, "Command output"));
    let output = if e.output.trim().is_empty() { "No output was recorded for this operation.".to_string() } else { e.output.clone() };
    let out_text: El<'a> = iced::widget::text(output)
        .size(12.0)
        .color(if e.success { c.text } else { c.text })
        .font(MONO)
        .wrapping(iced::widget::text::Wrapping::Word)
        .into();
    let out_box = container(scrollable(container(out_text).padding(10).width(Length::Fill)))
        .width(Length::Fill)
        .height(Length::Fixed(300.0))
        .style(move |_t| style::elevated(&cc));
    col = col.push(out_box);
    ui::card_pad(c, col)
}

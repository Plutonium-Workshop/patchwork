//! Stash Manager: create stashes with custom messages and optional untracked files, inspect
//! diffs, apply, pop, drop and handle conflicts without hiding the stash.

use crate::app::App;
use crate::git::StashEntry;
use crate::message::Message;
use crate::state::{Load, LocalDiffSource, LocalMsg, Route};
use crate::theme::Colors;
use crate::ui::common::{self as ui, text, El};
use crate::ui::style::{BadgeKind, ButtonKind};
use iced::widget::{container, Column, Row};
use iced::{Alignment, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

fn lmsg(m: LocalMsg) -> Message {
    Message::Local(m)
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    if app.local.current.is_none() {
        let content = Column::new()
            .spacing(12)
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .push(ui::empty(
                c,
                "layers",
                "No local repository open",
                "Open a local repository to create, inspect, apply, pop and drop Git stashes.",
            ))
            .push(ui::btn(c, "Open a repository", Some(lmsg(LocalMsg::AddExisting)), ButtonKind::Primary))
            .into();
        return ui::page(c, "Stashes", Some("Stash manager"), vec![], content);
    }
    let repo = app.local.current.as_ref().map(|r| (r.name.clone(), r.path.clone())).unwrap_or_default();
    let actions = vec![
        ui::btn_icon(c, "refresh", Some("Refresh"), Some(lmsg(LocalMsg::Refresh)), ButtonKind::Secondary),
        ui::btn_icon(c, "commit", Some("Local changes"), Some(Message::Nav(Route::Local)), ButtonKind::Ghost),
        ui::btn_icon(c, "layers", Some("History"), Some(Message::Nav(Route::History)), ButtonKind::Ghost),
    ];
    let subtitle = format!("{} · create, inspect and restore stashed changes", repo.0);
    let mut col = Column::new().spacing(12).width(Length::Fill);

    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(ui::icons::icon("folder", 14.0, c.accent))
            .push(text(repo.0.clone()).size(13).color(c.text).font(SEMI))
            .push(ui::mono(c, repo.1.display().to_string(), 11.5))
            .push(ui::hfill())
            .push(ui::btn_sm(c, "Branch manager", Some(Message::Nav(Route::Branches)), ButtonKind::Ghost)),
    );

    if let Some(res) = &app.local.op_result {
        let (kind, title, body) = match res {
            Ok(msg) => (BadgeKind::Success, "Last operation succeeded", msg.clone()),
            Err(err) => {
                let conflict = err.to_lowercase().contains("conflict");
                (if conflict { BadgeKind::Warning } else { BadgeKind::Danger }, if conflict { "Stash conflict" } else { "Last operation failed" }, err.clone())
            }
        };
        let fg = ui::badge_fg(c, kind);
        let cc = *c;
        let banner = container(
            Column::new()
                .spacing(4)
                .width(Length::Fill)
                .push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(ui::icons::icon(if kind == BadgeKind::Success { "check" } else { "alert" }, 15.0, fg))
                        .push(text(title).size(13).color(c.text).font(SEMI)),
                )
                .push(text(body.clone()).size(12.5).color(c.text_secondary).wrapping(iced::widget::text::Wrapping::Word))
                .push(ui::small(c, "If Git reported conflicts, the stash was kept. Open Local changes to resolve the conflicted files, stage them, then apply or pop the stash again.")),
        )
        .padding([9, 12])
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(iced::Color { a: 0.12, ..fg })),
            border: iced::Border { color: iced::Color { a: 0.45, ..fg }, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        });
        col = col.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(banner)
                .push(ui::btn_sm(c, "Open Local changes", Some(Message::Nav(Route::Local)), ButtonKind::Secondary)),
        );
        let _ = cc;
    }

    // Create stash card
    let no_changes = app.local.status.ready().map(|s| s.files.is_empty()).unwrap_or(false);
    let mut create = Column::new().spacing(8).width(Length::Fill)
        .push(ui::h3(c, "Stash current changes"))
        .push(ui::small(c, "Saves staged and unstaged changes on the current branch without committing. Leave the message empty to use Git's default WIP message."));
    if let Some(status) = app.local.status.ready() {
        let mut info = Row::new().spacing(8).align_y(Alignment::Center);
        info = info
            .push(ui::badge(c, if status.detached { "Detached HEAD".into() } else { status.branch.clone() }, BadgeKind::Accent))
            .push(ui::small(c, format!("{} changed file(s)", status.files.len())));
        if no_changes {
            info = info.push(ui::badge(c, "Working tree clean", BadgeKind::Neutral));
        }
        create = create.push(info);
    }
    create = create.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(container(ui::input_submit(
                c,
                "Stash message (optional), for example: WIP login validation",
                &app.local.stash_message,
                |v| lmsg(LocalMsg::StashMessage(v)),
                Some(lmsg(LocalMsg::StashPush)),
            )).width(Length::Fill))
            .push(ui::check(c, "Include untracked files", app.local.stash_include_untracked, |b| lmsg(LocalMsg::StashIncludeUntracked(b))))
            .push(ui::btn_icon(c, "plus", Some("Stash changes"), Some(lmsg(LocalMsg::StashPush)), ButtonKind::Primary)),
    );
    col = col.push(ui::card_pad(c, create));

    // Stash list
    let selected_index = app.local.diff.as_ref().and_then(|d| match d.source {
        LocalDiffSource::Stash(i) => Some(i),
        _ => None,
    });
    let list_el: El<'_> = match &app.local.stashes {
        Load::Ready(stashes) => {
            if stashes.is_empty() {
                ui::empty(
                    c,
                    "layers",
                    "No stashes yet",
                    "Use Stash changes above to set uncommitted work aside. Stashes you create in Patchwork or the terminal are listed here.",
                )
            } else {
                let mut list = Column::new().spacing(8).width(Length::Fill);
                list = list.push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(ui::h3(c, format!("Stash entries ({})", stashes.len())))
                        .push(ui::hfill())
                        .push(ui::small(c, "Newest entries first · stash@{0} is the most recent")),
                );
                for s in stashes {
                    list = list.push(stash_row(c, s, selected_index == Some(s.index)));
                }
                list.into()
            }
        }
        Load::Failed(e) => ui::error_box(c, e, Some(lmsg(LocalMsg::Refresh))),
        Load::Idle | Load::Loading => ui::loading(c, "Loading stashes…"),
    };
    col = col.push(list_el);

    // Inline diff panel for the selected stash
    if let Some(panel) = crate::ui::local::diff_panel(app) {
        col = col.push(panel);
    }

    // Help / conflict behavior card
    col = col.push(ui::card_pad(
        c,
        Column::new()
            .spacing(4)
            .width(Length::Fill)
            .push(ui::h3(c, "Apply, Pop and conflicts"))
            .push(ui::small(c, "Apply restores the stashed changes and keeps the stash entry. Pop restores and removes the stash when it applies cleanly. If Git reports a conflict, the stash stays in the list and conflicted files are marked in Local changes so nothing is lost. Drop permanently removes a stash after confirmation.")),
    ));

    ui::page(c, "Stashes", Some(&subtitle), actions, col.into())
}

fn stash_row<'a>(c: &Colors, s: &StashEntry, selected: bool) -> El<'a> {
    let cc = *c;
    let mut top = Row::new().spacing(8).align_y(Alignment::Center)
        .push(ui::icons::icon("layers", 15.0, if selected { c.accent } else { c.text_secondary }))
        .push(ui::mono(c, s.selector.clone(), 12.0))
        .push(ui::mono(c, short(&s.sha), 11.5))
        .push(ui::small(c, crate::util::relative_time_now(s.time)))
        .push(ui::hfill());
    top = top.push(ui::btn_sm(c, if selected { "Selected" } else { "View diff" }, Some(lmsg(LocalMsg::StashShow(s.index))), if selected { ButtonKind::Ghost } else { ButtonKind::Secondary }));
    top = top.push(ui::btn_sm(c, "Apply", Some(lmsg(LocalMsg::StashApply(s.index))), ButtonKind::Secondary));
    top = top.push(ui::btn_sm(c, "Pop", Some(lmsg(LocalMsg::StashPop(s.index))), ButtonKind::Primary));
    top = top.push(ui::btn_sm(c, "Drop", Some(lmsg(LocalMsg::StashDrop(s.index))), ButtonKind::Ghost));
    let col = Column::new().spacing(6).width(Length::Fill)
        .push(top)
        .push(text(s.message.clone()).size(13).color(c.text).wrapping(iced::widget::text::Wrapping::Word))
        .push(ui::small(c, "Apply keeps the stash · Pop removes it on success · conflicts keep the stash"));
    container(col)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(if selected { cc.accent_soft } else { cc.elevated })),
            border: iced::Border { color: if selected { cc.accent } else { cc.border }, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
}

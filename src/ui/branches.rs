//! Branch Manager: local and remote branches, tracking relationships, ahead/behind counts,
//! switching, creation, renaming, deletion safeguards, upstream tracking, pushing and comparing.

use crate::app::App;
use crate::git::BranchInfo;
use crate::message::Message;
use crate::state::{CommandId, Load, LocalMsg, Route};
use crate::theme::Colors;
use crate::ui::common::{self as ui, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{container, Column, Row};
use iced::{Alignment, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

fn lmsg(m: LocalMsg) -> Message {
    Message::Local(m)
}

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn notice<'a>(c: &Colors, kind: BadgeKind, title: &str, body: &str) -> El<'a> {
    let fg = ui::badge_fg(c, kind);
    let col = Column::new()
        .spacing(4)
        .width(Length::Fill)
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(ui::icons::icon("info", 15.0, fg))
                .push(text(title.to_string()).size(13).color(c.text).font(SEMI)),
        )
        .push(text(body.to_string()).size(12.5).color(c.text_secondary).wrapping(iced::widget::text::Wrapping::Word));
    container(col)
        .padding([9, 12])
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(iced::Color { a: 0.12, ..fg })),
            border: iced::Border { color: iced::Color { a: 0.45, ..fg }, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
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
                "branch",
                "No local repository open",
                "Open a local repository to manage its local branches, remote-tracking branches and upstream tracking.",
            ))
            .push(ui::btn(c, "Open a repository", Some(lmsg(LocalMsg::AddExisting)), ButtonKind::Primary))
            .into();
        return ui::page(c, "Branches", Some("Local branch manager"), vec![], content);
    }
    let repo = app.local.current.as_ref().map(|r| (r.name.clone(), r.path.clone())).unwrap_or_default();
    let actions = vec![
        ui::btn_icon(c, "refresh", Some("Refresh"), Some(lmsg(LocalMsg::Refresh)), ButtonKind::Secondary),
        ui::btn_icon(c, "download", Some("Fetch"), Some(lmsg(LocalMsg::Fetch)), ButtonKind::Secondary),
        ui::btn_icon(c, "merge", Some("History"), Some(Message::Nav(Route::History)), ButtonKind::Ghost),
        ui::btn_icon(c, "layers", Some("Compare"), Some(Message::Nav(Route::Compare)), ButtonKind::Ghost),
        ui::btn_icon(c, "plus", Some("New branch"), Some(lmsg(LocalMsg::NewBranchDialog)), ButtonKind::Primary),
    ];
    let subtitle = format!("{} · local and remote branches, tracking and comparison", repo.0);

    let mut col = Column::new().spacing(12).width(Length::Fill);

    // Repository line
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(ui::icons::icon("folder", 14.0, c.accent))
            .push(text(repo.0.clone()).size(13).color(c.text).font(SEMI))
            .push(ui::mono(c, repo.1.display().to_string(), 11.5))
            .push(ui::hfill())
            .push(ui::btn_sm(c, "Local changes", Some(Message::Nav(Route::Local)), ButtonKind::Ghost)),
    );

    if let Some(res) = &app.local.op_result {
        let (kind, title, body) = match res {
            Ok(msg) => (BadgeKind::Success, "Last operation succeeded", msg.clone()),
            Err(err) => {
                let conflict = err.to_lowercase().contains("conflict");
                (if conflict { BadgeKind::Warning } else { BadgeKind::Danger }, if conflict { "Conflicts need attention" } else { "Last operation failed" }, err.clone())
            }
        };
        col = col.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(container(notice(c, kind, title, &body)).width(Length::Fill))
                .push(ui::btn_sm(c, "Open Local changes", Some(Message::Nav(Route::Local)), ButtonKind::Secondary)),
        );
    }

    let branches_el: El<'_> = match &app.local.branches {
        Load::Ready(branches) => {
            if branches.is_empty() {
                Column::new()
                    .spacing(10)
                    .push(ui::empty(
                        c,
                        "branch",
                        "No branches yet",
                        "Create the first commit in Local changes, then create branches here.",
                    ))
                    .into()
            } else {
                branches_body(app, branches)
            }
        }
        Load::Failed(e) => ui::error_box(c, e, Some(lmsg(LocalMsg::Refresh))),
        Load::Idle | Load::Loading => ui::loading(c, "Loading branches…"),
    };
    col = col.push(branches_el);
    ui::page(c, "Branches", Some(&subtitle), actions, col.into())
}

fn branches_body<'a>(app: &'a App, branches: &[BranchInfo]) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let current = branches
        .iter()
        .find(|b| b.is_current)
        .map(|b| b.name.clone())
        .or_else(|| app.local.status.ready().filter(|s| !s.detached).map(|s| s.branch.clone()))
        .unwrap_or_default();
    let has_current = !current.is_empty();
    let locals: Vec<&BranchInfo> = branches.iter().filter(|b| !b.is_remote).collect();
    let remotes: Vec<&BranchInfo> = branches.iter().filter(|b| b.is_remote).collect();
    let filter = app.local.branch_filter.trim().to_lowercase();

    // Current branch summary
    let cur_info = branches.iter().find(|b| !b.is_remote && b.is_current).cloned();
    let status = app.local.status.ready();
    let upstream = cur_info.as_ref().and_then(|b| b.upstream.clone()).or_else(|| status.and_then(|s| s.upstream.clone()));
    let ahead = cur_info.as_ref().map(|b| b.ahead).unwrap_or_else(|| status.map(|s| s.ahead).unwrap_or(0));
    let behind = cur_info.as_ref().map(|b| b.behind).unwrap_or_else(|| status.map(|s| s.behind).unwrap_or(0));
    let mut current_card = Column::new().spacing(8).width(Length::Fill);
    let mut head = Row::new().spacing(8).align_y(Alignment::Center)
        .push(ui::h3(c, "Current branch"));
    if has_current {
        head = head.push(ui::badge(c, current.clone(), BadgeKind::Accent));
    } else {
        head = head.push(ui::badge(c, "Detached HEAD", BadgeKind::Warning));
    }
    if let Some(sha) = cur_info.as_ref().map(|b| short(&b.sha)).filter(|s| !s.is_empty()) {
        head = head.push(ui::mono(c, sha, 11.5));
    }
    if let Some(up) = upstream.clone() {
        head = head.push(ui::small(c, format!("tracking {up}")));
    } else if has_current {
        head = head.push(ui::badge(c, "No upstream", BadgeKind::Warning));
    }
    head = head.push(ui::hfill());
    if ahead > 0 {
        head = head.push(ui::badge(c, format!("↑ {ahead} ahead"), BadgeKind::Info));
    }
    if behind > 0 {
        head = head.push(ui::badge(c, format!("↓ {behind} behind"), BadgeKind::Warning));
    }
    if ahead == 0 && behind == 0 && upstream.is_some() {
        head = head.push(ui::badge(c, "Up to date", BadgeKind::Success));
    }
    current_card = current_card.push(head);

    let mut current_actions = Row::new().spacing(8).align_y(Alignment::Center);
    if has_current {
        let push_msg = if upstream.is_some() { Some(lmsg(LocalMsg::Push)) } else { Some(lmsg(LocalMsg::PublishBranch)) };
        current_actions = current_actions
            .push(ui::btn_sm(c, "Pull", Some(lmsg(LocalMsg::Pull)), ButtonKind::Secondary))
            .push(ui::btn_sm(c, if upstream.is_some() { "Push" } else { "Publish branch" }, push_msg, ButtonKind::Primary))
            .push(ui::btn_sm(c, "Set upstream…", Some(lmsg(LocalMsg::TrackDialog(current.clone()))), ButtonKind::Ghost))
            .push(ui::btn_sm(c, "Compare…", Some(Message::Nav(Route::Compare)), ButtonKind::Ghost))
            .push(ui::btn_sm(c, "Commit history", Some(Message::Nav(Route::History)), ButtonKind::Ghost));
    } else {
        current_actions = current_actions.push(ui::small(c, "Switch to a local branch to pull, push or track an upstream."));
    }
    current_card = current_card.push(current_actions);
    col = col.push(ui::card_pad(c, current_card));

    // Visual branch relationship view
    if !locals.is_empty() {
        let mut rel = Column::new().spacing(8).width(Length::Fill);
        rel = rel.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(ui::h3(c, "Branch relationships"))
                .push(ui::hfill())
                .push(ui::small(c, "Local branch → tracked upstream branch · ahead/behind counts")),
        );
        let mut shown = 0usize;
        for b in &locals {
            if !filter.is_empty()
                && !b.name.to_lowercase().contains(&filter)
                && !b.upstream.as_deref().unwrap_or("").to_lowercase().contains(&filter)
            {
                continue;
            }
            let cc = *c;
            let active = b.is_current;
            let mut line = Row::new().spacing(8).align_y(Alignment::Center)
                .push(container(ui::icons::icon("branch", 14.0, if active { c.accent } else { c.text_secondary })).width(Length::Fixed(20.0)))
                .push(container(
                    Row::new().spacing(6).align_y(Alignment::Center)
                        .push(text(b.name.clone()).size(12.5).color(if active { c.accent } else { c.text }).font(SEMI))
                        .push(if active { ui::badge(c, "current", BadgeKind::Accent) } else { ui::small(c, short(&b.sha)) }),
                ).width(Length::Fixed(220.0)));
            match &b.upstream {
                Some(up) => {
                    line = line
                        .push(ui::icons::icon("chevron-right", 13.0, c.text_muted))
                        .push(ui::badge(c, up.clone(), BadgeKind::Neutral));
                    if b.ahead > 0 {
                        line = line.push(ui::badge(c, format!("↑ {ahead}", ahead = b.ahead), BadgeKind::Info));
                    }
                    if b.behind > 0 {
                        line = line.push(ui::badge(c, format!("↓ {behind}", behind = b.behind), BadgeKind::Warning));
                    }
                    if b.ahead == 0 && b.behind == 0 {
                        line = line.push(ui::badge(c, "in sync", BadgeKind::Success));
                    }
                }
                None => {
                    line = line
                        .push(ui::icons::icon("chevron-right", 13.0, c.text_muted))
                        .push(ui::badge(c, "not tracking a remote", BadgeKind::Neutral))
                        .push(ui::btn_sm(c, "Set upstream", Some(lmsg(LocalMsg::TrackDialog(b.name.clone()))), ButtonKind::Ghost));
                }
            }
            rel = rel.push(
                container(line)
                    .padding([6, 10])
                    .width(Length::Fill)
                    .style(move |_t| container::Style {
                        background: Some(iced::Background::Color(if active { cc.accent_soft } else { cc.elevated })),
                        border: iced::Border { color: if active { cc.accent } else { cc.border }, width: 1.0, radius: 6.0.into() },
                        ..container::Style::default()
                    }),
            );
            shown += 1;
            if shown >= 40 {
                rel = rel.push(ui::small(c, "Showing the first 40 branches. Use the filter below to narrow the list."));
                break;
            }
        }
        if shown == 0 {
            rel = rel.push(ui::small(c, "No branches match the filter."));
        }
        col = col.push(ui::card_pad(c, rel));
    }

    // Track upstream dialog
    if let Some(track_branch) = &app.local.branch_track_for {
        let mut dlg = Column::new().spacing(8).width(Length::Fill)
            .push(ui::h3(c, format!("Set upstream for {track_branch}")))
            .push(ui::small(c, "Choose a remote-tracking branch. Git records it as the upstream of this local branch so ahead/behind counts and Pull/Push use it."));
        let remote_names: Vec<String> = remotes.iter().map(|b| b.name.clone()).collect();
        if remote_names.is_empty() {
            dlg = dlg.push(ui::small(c, "No remote-tracking branches are known yet. Fetch first, then try again."));
        } else {
            let selected = if remote_names.contains(&app.local.branch_track_value) { Some(app.local.branch_track_value.clone()) } else { None };
            dlg = dlg.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(ui::pick(c, remote_names, selected, "Select remote-tracking branch", |v: String| lmsg(LocalMsg::TrackValue(v))))
                    .push(ui::btn_sm(c, "Save upstream", Some(lmsg(LocalMsg::SaveUpstream)), ButtonKind::Primary))
                    .push(ui::btn_sm(c, "Cancel", Some(lmsg(LocalMsg::CancelTrack)), ButtonKind::Ghost)),
            );
        }
        col = col.push(ui::card_pad(c, dlg));
    }

    // Local branches
    let mut local_section = Column::new().spacing(8).width(Length::Fill);
    local_section = local_section.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(ui::h3(c, format!("Local branches ({})", locals.len())))
            .push(ui::hfill())
            .push(container(ui::input(c, "Filter branches by name or upstream…", &app.local.branch_filter, |v| lmsg(LocalMsg::BranchFilter(v)))).width(Length::Fixed(280.0)))
            .push(ui::btn_sm(c, "New branch", Some(lmsg(LocalMsg::NewBranchDialog)), ButtonKind::Primary)),
    );
    let mut any_local = false;
    for b in &locals {
        if !filter.is_empty() && !b.name.to_lowercase().contains(&filter) && !b.upstream.as_deref().unwrap_or("").to_lowercase().contains(&filter) && !b.sha.to_lowercase().starts_with(&filter) {
            continue;
        }
        any_local = true;
        local_section = local_section.push(local_branch_row(c, b, &current));
    }
    if !any_local {
        local_section = local_section.push(ui::small(c, if filter.is_empty() { "No local branches." } else { "No local branches match the filter." }));
    }
    col = col.push(local_section);

    // Remote-tracking branches
    let mut remote_section = Column::new().spacing(8).width(Length::Fill);
    remote_section = remote_section.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(ui::h3(c, format!("Remote-tracking branches ({})", remotes.len())))
            .push(ui::hfill())
            .push(ui::small(c, "Checkout creates a local tracking branch; Delete reference only removes the local remote-tracking ref.")),
    );
    let mut any_remote = false;
    for b in &remotes {
        if !filter.is_empty() && !b.name.to_lowercase().contains(&filter) && !b.sha.to_lowercase().starts_with(&filter) {
            continue;
        }
        any_remote = true;
        remote_section = remote_section.push(remote_branch_row(c, b, &locals));
    }
    if !any_remote {
        remote_section = remote_section.push(ui::small(c, if filter.is_empty() { "No remote-tracking branches. Add a remote or publish a branch, then Fetch." } else { "No remote-tracking branches match the filter." }));
    }
    col = col.push(ui::card_pad(c, remote_section));

    // Safeguards note
    col = col.push(ui::card_pad(
        c,
        Column::new()
            .spacing(4)
            .width(Length::Fill)
            .push(ui::h3(c, "Branch safeguards"))
            .push(ui::small(c, "Git refuses to delete an unmerged local branch with a normal delete. Force delete asks for confirmation and can discard unmerged commits. The current branch cannot be deleted; switch away first. Renames and deletions never touch the remote server.")),
    ));

    col.into()
}

fn local_branch_row<'a>(c: &Colors, b: &BranchInfo, current: &str) -> El<'a> {
    let cc = *c;
    let mut info = Row::new().spacing(8).align_y(Alignment::Center)
        .push(ui::icons::icon("branch", 15.0, if b.is_current { c.accent } else { c.text_secondary }))
        .push(text(b.name.clone()).size(13).color(c.text).font(if b.is_current { SEMI } else { Font::DEFAULT }));
    if b.is_current {
        info = info.push(ui::badge(c, "Current", BadgeKind::Accent));
    }
    info = info.push(ui::mono(c, short(&b.sha), 11.5));
    match &b.upstream {
        Some(up) => {
            info = info.push(ui::small(c, format!("→ {up}")));
            if b.ahead > 0 {
                info = info.push(ui::badge(c, format!("↑{}", b.ahead), BadgeKind::Info));
            }
            if b.behind > 0 {
                info = info.push(ui::badge(c, format!("↓{}", b.behind), BadgeKind::Warning));
            }
            if b.ahead == 0 && b.behind == 0 {
                info = info.push(ui::badge(c, "up to date", BadgeKind::Success));
            }
        }
        None => {
            info = info.push(ui::badge(c, "No upstream", BadgeKind::Neutral));
        }
    }
    let mut actions = Row::new().spacing(6).align_y(Alignment::Center);
    if b.is_current {
        actions = actions
            .push(ui::btn_sm(c, "Pull", Some(lmsg(LocalMsg::Pull)), ButtonKind::Secondary))
            .push(ui::btn_sm(c, if b.upstream.is_some() { "Push" } else { "Publish" }, if b.upstream.is_some() { Some(lmsg(LocalMsg::Push)) } else { Some(lmsg(LocalMsg::PublishBranch)) }, ButtonKind::Primary))
            .push(ui::btn_sm(c, "Upstream", Some(lmsg(LocalMsg::TrackDialog(b.name.clone()))), ButtonKind::Ghost));
    } else {
        let compare = if current.is_empty() {
            None
        } else {
            Some(lmsg(LocalMsg::CompareBranch { base: current.to_string(), head: b.name.clone() }))
        };
        actions = actions
            .push(ui::btn_sm(c, "Switch", Some(lmsg(LocalMsg::SwitchBranch(b.name.clone()))), ButtonKind::Primary))
            .push(ui::btn_sm(c, "Push", Some(lmsg(LocalMsg::PushBranch(b.name.clone()))), ButtonKind::Secondary))
            .push(ui::btn_sm(c, "Compare", compare, ButtonKind::Secondary))
            .push(ui::btn_sm(c, "Track", Some(lmsg(LocalMsg::TrackDialog(b.name.clone()))), ButtonKind::Ghost))
            .push(ui::btn_sm(c, "Rename", Some(lmsg(LocalMsg::RenameBranchDialog(b.name.clone()))), ButtonKind::Ghost))
            .push(ui::btn_sm(c, "Merge", Some(lmsg(LocalMsg::MergeBranch(b.name.clone()))), ButtonKind::Ghost))
            .push(ui::btn_sm(c, "Delete", Some(lmsg(LocalMsg::DeleteBranch { name: b.name.clone(), force: false })), ButtonKind::Ghost))
            .push(ui::btn_sm(c, "Force delete", Some(lmsg(LocalMsg::DeleteBranch { name: b.name.clone(), force: true })), ButtonKind::Danger));
    }
    container(Column::new().spacing(6).width(Length::Fill).push(info).push(actions))
        .padding([7, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn remote_branch_row<'a>(c: &Colors, b: &BranchInfo, locals: &[&BranchInfo]) -> El<'a> {
    let cc = *c;
    let local_matches = b.name.split_once('/').map(|(_, rest)| rest).unwrap_or(b.name.as_str());
    let matching_local = locals.iter().find(|l| l.name == local_matches).map(|l| l.name.clone());
    let mut info = Row::new().spacing(8).align_y(Alignment::Center)
        .push(ui::icons::icon("globe", 15.0, c.text_secondary))
        .push(text(b.name.clone()).size(13).color(c.text).font(SEMI))
        .push(ui::badge(c, "Remote-tracking", BadgeKind::Neutral))
        .push(ui::mono(c, short(&b.sha), 11.5));
    if let Some(local_name) = &matching_local {
        info = info.push(ui::small(c, format!("local branch: {local_name}")));
    }
    let actions = Row::new().spacing(6).align_y(Alignment::Center)
        .push(ui::btn_sm(c, "Checkout", Some(lmsg(LocalMsg::SwitchRemoteBranch(b.name.clone()))), ButtonKind::Primary))
        .push(ui::btn_sm(c, "Merge into current", Some(lmsg(LocalMsg::MergeBranch(b.name.clone()))), ButtonKind::Secondary))
        .push(ui::btn_sm(c, "Copy name", Some(Message::Command(CommandId::CopyText("branch name".into(), b.name.clone()))), ButtonKind::Ghost))
        .push(ui::btn_sm(c, "Delete ref", Some(lmsg(LocalMsg::DeleteRemoteTracking(b.name.clone()))), ButtonKind::Ghost));
    container(Column::new().spacing(6).width(Length::Fill).push(info).push(actions))
        .padding([7, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

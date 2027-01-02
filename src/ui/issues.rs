//! Global issue list (GitHub Search API) and the issue detail overlay.

use crate::app::App;
use crate::github::types::*;
use crate::message::Message;
use crate::state::*;
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, Column, Row};
use iced::{Alignment, Length};

const FONT_SEMIBOLD: iced::Font = iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT };

/// Relative time for an optional RFC 3339 timestamp.
fn when(iso: &Option<String>) -> String {
    iso.as_deref()
        .and_then(crate::util::parse_iso)
        .map(|dt| crate::util::relative_time_now(dt.timestamp()))
        .unwrap_or_default()
}

/// Like [`common::state`], but the ready closure receives a reference tied to the
/// load's own lifetime so it can return widgets that borrow the loaded data.
fn with_load<'a, T, F>(c: &Colors, load: &'a Load<T>, f: F) -> El<'a>
where
    F: FnOnce(&'a T) -> El<'a>,
{
    match load {
        Load::Ready(v) => f(v),
        Load::Failed(e) => error_box(c, e, None),
        Load::Idle | Load::Loading => loading(c, "Loading…"),
    }
}

/// Derive `owner/name` for an issue returned by the search API.
fn repo_of_issue(issue: &Issue) -> String {
    if let Some(r) = &issue.repository {
        if !r.full_name.is_empty() {
            return r.full_name.clone();
        }
    }
    if let Some(u) = &issue.repository_url {
        let parts: Vec<&str> = u.trim_end_matches('/').rsplit('/').take(2).collect();
        if parts.len() == 2 {
            return format!("{}/{}", parts[1], parts[0]);
        }
    }
    String::new()
}

// =====================================================================
// List view
// =====================================================================

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let st = &app.issues;

    let refresh = icon_btn_tip(
        c,
        "refresh",
        "Refresh issues",
        Some(Message::Issues(IssuesMsg::Refresh)),
        ButtonKind::Ghost,
    );

    let mut filters = Row::new().spacing(6).align_y(Alignment::Center);
    for f in ListFilter::ALL {
        let active = st.filter == f;
        filters = filters.push(btn_sm(
            c,
            f.label(),
            Some(Message::Issues(IssuesMsg::SetFilter(f))),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }

    let search_row = Row::new().spacing(8).align_y(Alignment::Center)
        .push(container(input_submit(
            c,
            "Search issues (owner, repo, label, author, is:open …)",
            &st.query,
            |q| Message::Issues(IssuesMsg::Query(q)),
            Some(Message::Issues(IssuesMsg::Search)),
        )).width(Length::Fill))
        .push(btn(c, "Search", Some(Message::Issues(IssuesMsg::Search)), ButtonKind::Primary));

    let list: El<'_> = with_load(c, &st.items, |items| {
        let loaded = items.len();
        let mut col = Column::new().spacing(10).width(Length::Fill);
        if st.total > 0 || loaded > 0 {
            col = col.push(small(c, format!("Showing {} of {} issues", loaded, crate::util::format_number(st.total))));
        }
        if items.is_empty() {
            col = col.push(empty(
                c,
                "issue",
                "No issues found",
                "Change the filter or search query, or refresh to query GitHub again.",
            ));
        } else {
            let mut rows = Column::new().spacing(6).width(Length::Fill);
            for issue in items {
                rows = rows.push(issue_row(app, issue));
            }
            col = col.push(rows);
        }
        if (loaded as u64) < st.total {
            col = col.push(Row::new().push(hfill()).push(btn_sm(
                c,
                "Load more",
                Some(Message::Issues(IssuesMsg::LoadMore)),
                ButtonKind::Secondary,
            )).push(hfill()));
        }
        col.into()
    });

    let content: El<'_> = Column::new().spacing(12).width(Length::Fill)
        .push(filters)
        .push(search_row)
        .push(list)
        .into();

    page(
        c,
        "Issues",
        Some("Assigned to you, created by you, or matching your search"),
        vec![refresh],
        content,
    )
}

fn issue_row<'a>(app: &'a App, issue: &'a Issue) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let full = repo_of_issue(issue);
    let (owner, name) = full
        .split_once('/')
        .map(|(o, n)| (o.to_string(), n.to_string()))
        .unwrap_or_else(|| (String::new(), String::new()));
    let msg = Message::Issues(IssuesMsg::OpenIssue { owner, repo: name, number: issue.number });

    let is_open = issue.state == "open";
    let author = issue.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());

    let mut head = Row::new().spacing(8).align_y(Alignment::Center);
    if issue.draft == Some(true) {
        head = head.push(badge(c, "Draft", BadgeKind::Neutral));
    }
    if let Some(repo) = &issue.repository {
        if repo.private {
            head = head.push(badge(c, "Private", BadgeKind::Neutral));
        }
    }
    head = head.push(h3(c, issue.title.clone())).push(hfill());
    if issue.comments > 0 {
        head = head.push(small(c, format!("{} comments", issue.comments)));
    }
    head = head.push(badge(
        c,
        if is_open { "Open" } else { "Closed" },
        if is_open { BadgeKind::Success } else { BadgeKind::Purple },
    ));

    let mut meta = Row::new().spacing(6).align_y(Alignment::Center)
        .push(small(c, format!("{full}#{}", issue.number)))
        .push(small(c, "·"))
        .push(small(c, format!("{author} {}", when(&issue.updated_at))));
    if let Some(reason) = issue.state_reason.as_deref() {
        meta = meta.push(small(c, "·")).push(small(c, reason.replace('_', " ")));
    }

    let mut inner = Column::new().spacing(4).width(Length::Fill)
        .push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(icons::icon("issue", 15.0, if is_open { c.success } else { c.purple }))
            .push(container(head).width(Length::Fill)))
        .push(container(meta).padding(iced::Padding { left: 23.0, ..iced::Padding::ZERO }));

    if !issue.labels.is_empty() {
        let mut labels = Row::new().spacing(6).align_y(Alignment::Center);
        for l in &issue.labels {
            labels = labels.push(label_chip(c, &l.name, &l.color));
        }
        inner = inner.push(container(labels).padding(iced::Padding { left: 23.0, top: 2.0, ..iced::Padding::ZERO }));
    }

    button(inner)
        .padding([10, 12])
        .width(Length::Fill)
        .style(move |_t, s| style::button_style(&cc, ButtonKind::Subtle)(_t, s))
        .on_press(msg)
        .into()
}

// =====================================================================
// Detail overlay
// =====================================================================

pub fn overlay(app: &App) -> Option<El<'_>> {
    let iv = app.issue_view.as_ref()?;
    Some(overlay_panel(app, iv))
}

fn overlay_panel<'a>(app: &'a App, iv: &'a IssueViewState) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let header = Row::new().spacing(8).align_y(Alignment::Center)
        .push(icons::icon("issue", 16.0, c.accent))
        .push(h2(c, format!("#{} · {}/{}", iv.number, iv.owner, iv.repo)))
        .push(hfill())
        .push(btn_icon(c, "refresh", None, Some(Message::Issue(IssueMsg::Refresh)), ButtonKind::Ghost))
        .push(btn_icon(c, "external", None, Some(Message::Issue(IssueMsg::OpenInBrowser)), ButtonKind::Ghost))
        .push(btn_icon(c, "x", None, Some(Message::Issue(IssueMsg::Close)), ButtonKind::Ghost));

    let body: El<'a> = with_load(c, &iv.detail, |data| detail(app, iv, data));

    let inner = Column::new().spacing(0).width(Length::Fill).height(Length::Fill)
        .push(container(header).padding([12, 18]).width(Length::Fill))
        .push(iced::widget::horizontal_rule(1).style(move |_t| style::rule_style(&cc)))
        .push(scroll(c, container(body).padding([16, 18]).width(Length::Fill)));

    let panel_style = move |_t: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(cc.bg)),
        border: iced::Border { color: cc.border_strong, width: 1.0, radius: 10.0.into() },
        ..container::Style::default()
    };

    container(container(inner).width(Length::Fill).height(Length::Fill).style(panel_style))
        .padding(18)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_t| style::modal_backdrop(&cc))
        .into()
}

fn detail<'a>(app: &'a App, iv: &'a IssueViewState, data: &'a IssueDetailData) -> El<'a> {
    let c = &app.colors;
    let issue = &data.issue;
    let mut col = Column::new().spacing(14).width(Length::Fill);

    if let Some(err) = &iv.error {
        col = col.push(error_box(c, err, None));
    }

    // Title (inline edit)
    if iv.editing_title {
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(container(input(c, "Issue title", &iv.title_input, |v| Message::Issue(IssueMsg::TitleInput(v)))).width(Length::Fill))
            .push(btn(c, "Save", Some(Message::Issue(IssueMsg::SaveTitle)), ButtonKind::Primary))
            .push(btn(c, "Cancel", Some(Message::Issue(IssueMsg::CancelTitle)), ButtonKind::Ghost)));
    } else {
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(h1(c, issue.title.clone()))
            .push(icon_btn(c, "edit", Some(Message::Issue(IssueMsg::StartEditTitle)), ButtonKind::Ghost)));
    }

    // Meta row
    let is_open = issue.state == "open";
    let author = issue.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());
    let mut meta = Row::new().spacing(8).align_y(Alignment::Center)
        .push(badge(c, if is_open { "Open" } else { "Closed" }, if is_open { BadgeKind::Success } else { BadgeKind::Purple }))
        .push(avatar(c, &author, 20.0))
        .push(muted(c, format!("{author} opened this issue {}", when(&issue.created_at))));
    if let Some(reason) = issue.state_reason.as_deref() {
        meta = meta.push(small(c, format!("({})", reason.replace('_', " "))));
    }
    if issue.locked {
        meta = meta.push(badge(c, "Locked", BadgeKind::Warning));
    }
    col = col.push(meta);

    // Labels
    let mut labels_row = Row::new().spacing(6).align_y(Alignment::Center);
    if issue.labels.is_empty() {
        labels_row = labels_row.push(small(c, "No labels"));
    }
    for l in &issue.labels {
        labels_row = labels_row.push(label_chip(c, &l.name, &l.color));
    }
    labels_row = labels_row.push(hfill()).push(btn_sm(
        c,
        if iv.label_picker { "Done" } else { "Labels" },
        Some(Message::Issue(IssueMsg::ToggleLabelPicker)),
        ButtonKind::Ghost,
    ));
    col = col.push(labels_row);
    if iv.label_picker {
        col = col.push(label_picker(app, iv, data));
    }

    // Description card
    let mut desc = Column::new().spacing(8).width(Length::Fill);
    desc = desc.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(h3(c, "Description"))
        .push(hfill())
        .push(btn_sm(
            c,
            if iv.editing_body { "Editing" } else { "Edit" },
            if iv.editing_body { None } else { Some(Message::Issue(IssueMsg::StartEditBody)) },
            ButtonKind::Ghost,
        )));
    if iv.editing_body {
        desc = desc.push(input(c, "Issue description (Markdown, single line)", &iv.body_input, |v| Message::Issue(IssueMsg::BodyInput(v))));
        desc = desc.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(btn_sm(c, "Save", Some(Message::Issue(IssueMsg::SaveBody)), ButtonKind::Primary))
            .push(btn_sm(c, "Cancel", Some(Message::Issue(IssueMsg::CancelBody)), ButtonKind::Ghost))
            .push(small(c, "Newlines cannot be entered here; edit longer descriptions on GitHub.")));
    } else if issue.body_text().trim().is_empty() {
        desc = desc.push(muted(c, "No description provided."));
    } else {
        desc = desc.push(markdown_view(c, issue.body_text()));
    }
    desc = desc.push(reactions(app, &data.reactions));
    col = col.push(card_pad(c, desc));

    // People and metadata
    let mut details = Column::new().spacing(10).width(Length::Fill);

    let mut asg = Column::new().spacing(6);
    asg = asg.push(text("Assignees".to_string()).size(11).color(c.text_muted).font(FONT_SEMIBOLD));
    let mut asg_row = Row::new().spacing(6).align_y(Alignment::Center);
    if issue.assignees.is_empty() {
        asg_row = asg_row.push(muted(c, "No assignees"));
    }
    for u in &issue.assignees {
        asg_row = asg_row.push(avatar(c, &u.login, 20.0));
        asg_row = asg_row.push(body(c, u.login.clone()));
        asg_row = asg_row.push(btn_sm(c, "Remove", Some(Message::Issue(IssueMsg::RemoveAssignee(u.login.clone()))), ButtonKind::Ghost));
    }
    asg_row = asg_row.push(hfill())
        .push(btn_sm(c, "Assign me", Some(Message::Issue(IssueMsg::AssignSelf)), ButtonKind::Secondary));
    if !issue.assignees.is_empty() {
        asg_row = asg_row.push(btn_sm(c, "Clear", Some(Message::Issue(IssueMsg::ClearAssignees)), ButtonKind::Ghost));
    }
    asg = asg.push(asg_row);
    asg = asg.push(Row::new().spacing(6).align_y(Alignment::Center)
        .push(container(input(c, "GitHub username", &iv.assignee_input, |v| Message::Issue(IssueMsg::AssigneeInput(v)))).width(Length::Fixed(220.0)))
        .push(btn_sm(c, "Add assignee", Some(Message::Issue(IssueMsg::AssignUser)), ButtonKind::Secondary)));
    details = details.push(asg);

    let mut ms = Column::new().spacing(6);
    let current_ms = issue.milestone.as_ref().map(|m| format!("{} (#{})", m.title, m.number)).unwrap_or_else(|| "None".into());
    ms = ms.push(kv(c, "Milestone", current_ms));
    for m in &data.milestones {
        let active = issue.milestone.as_ref().map(|cur| cur.number == m.number).unwrap_or(false);
        let total = m.open_issues + m.closed_issues;
        ms = ms.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(btn_sm(
                c,
                &format!("{} — {}/{} done", m.title, m.closed_issues, total),
                Some(Message::Issue(IssueMsg::SetMilestone(Some(m.number)))),
                if active { ButtonKind::Primary } else { ButtonKind::Secondary },
            ))
            .push(if m.state == "open" { badge(c, "Open", BadgeKind::Success) } else { badge(c, "Closed", BadgeKind::Purple) })
            .push(if let Some(due) = &m.due_on { small(c, format!("due {}", crate::util::truncate(due, 10))) } else { small(c, "") }));
    }
    if issue.milestone.is_some() {
        ms = ms.push(btn_sm(c, "Clear milestone", Some(Message::Issue(IssueMsg::SetMilestone(None))), ButtonKind::Ghost));
    }
    details = details.push(ms);
    col = col.push(card_pad(c, details));

    // Timeline
    if !data.timeline.is_empty() {
        let mut tl = Column::new().spacing(6);
        tl = tl.push(h3(c, "Timeline"));
        for item in &data.timeline {
            if let Some(line) = timeline_line(item) {
                tl = tl.push(Row::new().spacing(6).align_y(Alignment::Center)
                    .push(icons::icon("clock", 12.0, c.text_muted))
                    .push(small(c, line)));
            }
        }
        col = col.push(card_pad(c, tl));
    }

    // Comments
    if !data.comments.is_empty() {
        let mut thread = Column::new().spacing(10).width(Length::Fill);
        for comment in &data.comments {
            thread = thread.push(comment_card(app, iv, comment));
        }
        col = col.push(thread);
    }

    // Composer
    let can_post = !iv.busy && !iv.comment_text.trim().is_empty();
    col = col.push(card_pad(c, Column::new().spacing(8).width(Length::Fill)
        .push(h3(c, "Add a comment"))
        .push(input(c, "Write a comment…", &iv.comment_text, |v| Message::Issue(IssueMsg::CommentText(v))))
        .push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(small(c, "Markdown supported"))
            .push(hfill())
            .push(btn(
                c,
                if iv.busy { "Posting…" } else { "Comment" },
                if can_post { Some(Message::Issue(IssueMsg::SubmitComment)) } else { None },
                ButtonKind::Primary,
            )))));

    // State toggle
    let toggle_label = if is_open { "Close issue" } else { "Reopen issue" };
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(btn(
            c,
            toggle_label,
            if iv.busy { None } else { Some(Message::Issue(IssueMsg::ToggleState)) },
            if is_open { ButtonKind::Danger } else { ButtonKind::Success },
        ))
        .push(small(c, format!("State changes are sent to {}/{} on GitHub.", iv.owner, iv.repo))));

    col.into()
}

fn comment_card<'a>(app: &'a App, iv: &'a IssueViewState, comment: &'a IssueComment) -> El<'a> {
    let c = &app.colors;
    let author = comment.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());
    let editing = iv.editing_comment.as_ref().filter(|(id, _)| *id == comment.id);

    let mut col = Column::new().spacing(8).width(Length::Fill);
    let mut head = Row::new().spacing(8).align_y(Alignment::Center)
        .push(avatar(c, &author, 22.0))
        .push(h3(c, author.clone()))
        .push(small(c, when(&comment.created_at)));
    if let Some(assoc) = comment.author_association.as_deref() {
        if assoc != "NONE" && !assoc.is_empty() {
            head = head.push(badge(c, assoc.replace('_', " ").to_lowercase(), BadgeKind::Neutral));
        }
    }
    head = head.push(hfill());
    if editing.is_none() {
        head = head.push(btn_sm(
            c,
            "Edit",
            Some(Message::Issue(IssueMsg::ToggleCommentEdit(comment.id, comment.body.clone()))),
            ButtonKind::Ghost,
        ));
        head = head.push(btn_sm(
            c,
            "Delete",
            Some(Message::Issue(IssueMsg::DeleteComment(comment.id))),
            ButtonKind::Ghost,
        ));
    }
    col = col.push(head);

    match editing {
        Some((_, text)) => {
            col = col.push(input(c, "Edit comment", text, |v| Message::Issue(IssueMsg::EditingCommentText(v))));
            col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
                .push(btn_sm(c, "Save", Some(Message::Issue(IssueMsg::SaveCommentEdit)), ButtonKind::Primary))
                .push(btn_sm(c, "Cancel", Some(Message::Issue(IssueMsg::CancelCommentEdit)), ButtonKind::Ghost)));
        }
        None => {
            col = col.push(markdown_view(c, &comment.body));
        }
    }
    card_pad(c, col)
}

const REACTION_NAMES: [&str; 8] = ["+1", "-1", "laugh", "hooray", "confused", "heart", "rocket", "eyes"];

fn reactions<'a>(app: &'a App, list: &'a [Reaction]) -> El<'a> {
    let c = &app.colors;
    let me = app.login_name();
    let mut row = Row::new().spacing(6).align_y(Alignment::Center).push(small(c, "Reactions"));
    for content in REACTION_NAMES {
        let count = list.iter().filter(|r| r.content == content).count();
        let mine = list
            .iter()
            .find(|r| r.content == content && r.user.as_ref().map(|u| u.login == me).unwrap_or(false))
            .map(|r| r.id);
        let msg = match mine {
            Some(id) => Message::Issue(IssueMsg::RemoveReaction(id)),
            None => Message::Issue(IssueMsg::AddReaction(content.to_string())),
        };
        let label = if count > 0 { format!("{content} {count}") } else { content.to_string() };
        row = row.push(btn_sm(c, &label, Some(msg), if mine.is_some() { ButtonKind::Primary } else { ButtonKind::Secondary }));
    }
    row.into()
}

fn label_picker<'a>(app: &'a App, iv: &'a IssueViewState, data: &'a IssueDetailData) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(8).width(Length::Fill).push(h3(c, "Labels"));
    if data.labels_all.is_empty() {
        col = col.push(muted(c, "This repository has no labels yet. Create one below."));
    }
    for label in &data.labels_all {
        let applied = data.issue.labels.iter().any(|l| l.name == label.name);
        let mut row = Row::new().spacing(8).align_y(Alignment::Center)
            .push(label_chip(c, &label.name, &label.color));
        if let Some(desc) = label.description.as_deref().filter(|d| !d.is_empty()) {
            row = row.push(small(c, desc.to_string()));
        }
        row = row.push(hfill()).push(btn_sm(
            c,
            if applied { "Remove" } else { "Add" },
            if iv.busy { None } else { Some(Message::Issue(IssueMsg::ToggleLabel(label.name.clone()))) },
            if applied { ButtonKind::Danger } else { ButtonKind::Secondary },
        ));
        col = col.push(row);
    }
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(container(input(c, "New label name", &iv.new_label_name, |v| Message::Issue(IssueMsg::NewLabelName(v)))).width(Length::Fixed(200.0)))
        .push(container(input(c, "Hex color", &iv.new_label_color, |v| Message::Issue(IssueMsg::NewLabelColor(v)))).width(Length::Fixed(110.0)))
        .push(btn_sm(c, "Create label", Some(Message::Issue(IssueMsg::CreateLabel)), ButtonKind::Secondary))
        .push(small(c, "The label is added to the repository; add it to the issue with Add.")));
    card_pad(c, col)
}

/// One-line human readable description of a timeline event.
fn timeline_line(item: &TimelineItem) -> Option<String> {
    let ev = item.event.as_deref()?;
    let who = item
        .actor
        .as_ref()
        .or(item.user.as_ref())
        .map(|u| u.login.clone())
        .unwrap_or_else(|| "someone".into());
    let rel = when(&item.created_at);
    let suffix = if rel.is_empty() { String::new() } else { format!(" · {rel}") };
    let blank = || "?".to_string();
    let line = match ev {
        "labeled" => format!("{who} added the \"{}\" label", item.label.as_ref().map(|l| l.name.clone()).unwrap_or_else(blank)),
        "unlabeled" => format!("{who} removed the \"{}\" label", item.label.as_ref().map(|l| l.name.clone()).unwrap_or_else(blank)),
        "assigned" => format!("{who} assigned {}", item.assignee.as_ref().map(|u| u.login.clone()).unwrap_or_else(blank)),
        "unassigned" => format!("{who} unassigned {}", item.assignee.as_ref().map(|u| u.login.clone()).unwrap_or_else(blank)),
        "closed" => format!("{who} closed this as {}", item.state_reason.clone().unwrap_or_else(|| "completed".into())),
        "reopened" => format!("{who} reopened this"),
        "milestoned" => format!("{who} added this to the \"{}\" milestone", item.milestone.as_ref().map(|m| m.title.clone()).unwrap_or_else(blank)),
        "demilestoned" => format!("{who} removed this from the \"{}\" milestone", item.milestone.as_ref().map(|m| m.title.clone()).unwrap_or_else(blank)),
        "renamed" => format!(
            "{who} changed the title from \"{}\" to \"{}\"",
            item.rename.as_ref().map(|r| r.from.clone()).unwrap_or_else(blank),
            item.rename.as_ref().map(|r| r.to.clone()).unwrap_or_else(blank),
        ),
        "referenced" => format!(
            "{who} referenced this issue in commit {}",
            item.commit_id.as_deref().map(|s| s.chars().take(7).collect::<String>()).unwrap_or_default()
        ),
        "cross-referenced" | "connected" => format!("{who} linked this issue to another item ({ev})"),
        "mentioned" => format!("{who} mentioned this issue"),
        "locked" => format!("{who} locked this conversation"),
        "unlocked" => format!("{who} unlocked this conversation"),
        "pinned" => format!("{who} pinned this issue"),
        "unpinned" => format!("{who} unpinned this issue"),
        "review_requested" => format!("{who} requested a review from {}", item.requested_reviewer.as_ref().map(|u| u.login.clone()).unwrap_or_else(blank)),
        "review_request_removed" => format!("{who} removed the review request for {}", item.requested_reviewer.as_ref().map(|u| u.login.clone()).unwrap_or_else(blank)),
        "committed" => format!("{who} added commit {}", item.commit_id.as_deref().map(|s| s.chars().take(7).collect::<String>()).unwrap_or_default()),
        "commented" => format!("{who} commented"),
        other => format!("{who}: {}", other.replace('_', " ")),
    };
    Some(format!("{line}{suffix}"))
}

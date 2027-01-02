//! Global pull request list (GitHub Search API) and the pull request detail overlay.

use crate::app::App;
use crate::config::MergeMethod;
use crate::github::types::*;
use crate::message::Message;
use crate::state::*;
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, Column, Row};
use iced::{Alignment, Length};

const FONT_SEMIBOLD: iced::Font = iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT };

fn when(iso: &Option<String>) -> String {
    iso.as_deref()
        .and_then(crate::util::parse_iso)
        .map(|dt| crate::util::relative_time_now(dt.timestamp()))
        .unwrap_or_default()
}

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

fn ref_label(r: &PrRef) -> String {
    if !r.label.is_empty() {
        r.label.clone()
    } else if !r.r#ref.is_empty() {
        r.r#ref.clone()
    } else {
        r.sha.chars().take(7).collect()
    }
}

// =====================================================================
// List view
// =====================================================================

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let st = &app.pulls;

    let refresh = icon_btn_tip(
        c,
        "refresh",
        "Refresh pull requests",
        Some(Message::Pulls(PullsMsg::Refresh)),
        ButtonKind::Ghost,
    );

    let mut primary_filters = Row::new().spacing(6).align_y(Alignment::Center);
    for f in [PullListFilter::ReviewRequested, PullListFilter::Created, PullListFilter::Assigned, PullListFilter::AllOpen] {
        let active = st.filter == f;
        primary_filters = primary_filters.push(btn_sm(
            c,
            f.label(),
            Some(Message::Pulls(PullsMsg::SetFilter(f))),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    let mut status_filters = Row::new().spacing(6).align_y(Alignment::Center)
        .push(small(c, "Status:"));
    for f in [PullListFilter::Closed, PullListFilter::Merged, PullListFilter::Drafts] {
        let active = st.filter == f;
        status_filters = status_filters.push(btn_sm(
            c,
            f.label(),
            Some(Message::Pulls(PullsMsg::SetFilter(f))),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    let filters = Column::new().spacing(6).width(Length::Fill).push(primary_filters).push(status_filters);

    let list: El<'_> = with_load(c, &st.items, |items| {
        let loaded = items.len();
        let mut col = Column::new().spacing(10).width(Length::Fill);
        if st.total > 0 || loaded > 0 {
            col = col.push(small(c, format!("Showing {} of {} pull requests", loaded, crate::util::format_number(st.total))));
        }
        if items.is_empty() {
            col = col.push(empty(
                c,
                "pr",
                "No pull requests found",
                "Switch the filter or refresh to query GitHub again.",
            ));
        } else {
            let mut rows = Column::new().spacing(6).width(Length::Fill);
            for issue in items {
                rows = rows.push(pull_row(app, issue));
            }
            col = col.push(rows);
        }
        if (loaded as u64) < st.total {
            col = col.push(Row::new().push(hfill()).push(btn_sm(
                c,
                "Load more",
                Some(Message::Pulls(PullsMsg::LoadMore)),
                ButtonKind::Secondary,
            )).push(hfill()));
        }
        col.into()
    });

    let content: El<'_> = Column::new().spacing(12).width(Length::Fill).push(filters).push(list).into();

    page(
        c,
        "Pull requests",
        Some("Review requests, your pull requests, and open, closed, merged and draft pull requests"),
        vec![refresh],
        content,
    )
}

fn pull_row<'a>(app: &'a App, issue: &'a Issue) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let full = repo_of_issue(issue);
    let (owner, name) = full
        .split_once('/')
        .map(|(o, n)| (o.to_string(), n.to_string()))
        .unwrap_or_else(|| (String::new(), String::new()));
    let msg = Message::Pulls(PullsMsg::OpenPull { owner, repo: name, number: issue.number });

    let merged = issue.is_merged_pr();
    let is_open = issue.state == "open";
    let draft = issue.draft.unwrap_or(false);
    let author = issue.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());

    let mut head = Row::new().spacing(8).align_y(Alignment::Center).push(h3(c, issue.title.clone()));
    if draft && !merged {
        head = head.push(badge(c, "Draft", BadgeKind::Neutral));
    }
    if let Some(repo) = &issue.repository {
        if repo.private {
            head = head.push(badge(c, "Private", BadgeKind::Neutral));
        }
    }
    head = head.push(hfill());
    if issue.comments > 0 {
        head = head.push(small(c, format!("{} comments", issue.comments)));
    }
    let (state_label, state_kind) = if merged {
        ("Merged", BadgeKind::Purple)
    } else if is_open {
        ("Open", BadgeKind::Success)
    } else {
        ("Closed", BadgeKind::Danger)
    };
    head = head.push(badge(c, state_label, state_kind));

    let meta = Row::new().spacing(6).align_y(Alignment::Center)
        .push(small(c, format!("{full}#{}", issue.number)))
        .push(small(c, "·"))
        .push(small(c, format!("{author} {}", when(&issue.updated_at))));

    let mut inner = Column::new().spacing(4).width(Length::Fill)
        .push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(icons::icon("pr", 15.0, if merged { c.purple } else if draft { c.text_muted } else if is_open { c.success } else { c.danger }))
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
    let pv = app.pull_view.as_ref()?;
    Some(overlay_panel(app, pv))
}

fn overlay_panel<'a>(app: &'a App, pv: &'a PullViewState) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let header = Row::new().spacing(8).align_y(Alignment::Center)
        .push(icons::icon("pr", 16.0, c.accent))
        .push(h2(c, format!("#{} · {}/{}", pv.number, pv.owner, pv.repo)))
        .push(hfill())
        .push(btn_icon(c, "refresh", None, Some(Message::Pull(PullMsg::Refresh)), ButtonKind::Ghost))
        .push(btn_icon(c, "external", None, Some(Message::Pull(PullMsg::OpenInBrowser)), ButtonKind::Ghost))
        .push(btn_icon(c, "x", None, Some(Message::Pull(PullMsg::Close)), ButtonKind::Ghost));

    let body: El<'a> = with_load(c, &pv.detail, |data| detail(app, pv, data));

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

fn detail<'a>(app: &'a App, pv: &'a PullViewState, data: &'a PullDetailData) -> El<'a> {
    let c = &app.colors;
    let pr = &data.pr;
    let merged = pr.is_merged();
    let draft = pr.is_draft();
    let open = pr.state == "open";
    let mut col = Column::new().spacing(12).width(Length::Fill);

    if let Some(err) = &pv.error {
        col = col.push(error_box(c, err, None));
    }

    // Title (inline edit)
    if pv.editing_title {
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(container(input(c, "Pull request title", &pv.title_input, |v| Message::Pull(PullMsg::TitleInput(v)))).width(Length::Fill))
            .push(btn(c, "Save", Some(Message::Pull(PullMsg::SaveTitle)), ButtonKind::Primary))
            .push(btn(c, "Cancel", Some(Message::Pull(PullMsg::CancelTitle)), ButtonKind::Ghost)));
    } else {
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(h1(c, pr.title.clone()))
            .push(icon_btn(c, "edit", Some(Message::Pull(PullMsg::StartEditTitle)), ButtonKind::Ghost)));
    }

    // State and metadata row
    let author = pr.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());
    let mut meta = Row::new().spacing(8).align_y(Alignment::Center);
    if merged {
        meta = meta.push(badge(c, "Merged", BadgeKind::Purple));
    } else if draft {
        meta = meta.push(badge(c, "Draft", BadgeKind::Neutral));
    } else if open {
        meta = meta.push(badge(c, "Open", BadgeKind::Success));
    } else {
        meta = meta.push(badge(c, "Closed", BadgeKind::Danger));
    }
    meta = meta.push(avatar(c, &author, 20.0));
    meta = meta.push(muted(c, format!("{author} opened this pull request {}", when(&pr.created_at))));
    if let Some(n) = pr.commits {
        meta = meta.push(small(c, format!("· {n} commits")));
    }
    if let Some(n) = pr.changed_files {
        meta = meta.push(small(c, format!("· {n} files")));
    }
    if let Some(a) = pr.additions {
        meta = meta.push(small(c, format!("+{a}")));
    }
    if let Some(d) = pr.deletions {
        meta = meta.push(small(c, format!("-{d}")));
    }
    col = col.push(meta);
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(small(c, "Merging"))
        .push(badge(c, ref_label(&pr.head), BadgeKind::Info))
        .push(small(c, "into"))
        .push(badge(c, ref_label(&pr.base), BadgeKind::Neutral))
        .push(hfill())
        .push(link_btn(c, "Open on GitHub", Some(Message::OpenUrl(pr.html_url.clone())))));

    let mut extra_meta = Column::new().spacing(6).width(Length::Fill);
    if !pr.labels.is_empty() {
        let mut row = Row::new().spacing(6).align_y(Alignment::Center).push(small(c, "Labels:"));
        for l in &pr.labels {
            row = row.push(label_chip(c, &l.name, &l.color));
        }
        extra_meta = extra_meta.push(row);
    }
    let reviewer_names: Vec<String> = pr
        .requested_reviewers
        .iter()
        .filter(|u| !u.login.is_empty())
        .map(|u| u.login.clone())
        .collect();
    if !reviewer_names.is_empty() {
        extra_meta = extra_meta.push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(small(c, "Reviewers:"))
                .push(badge(c, "Review requested", BadgeKind::Warning))
                .push(body(c, reviewer_names.join(", "))),
        );
    }
    let assignee_names: Vec<String> = pr
        .assignees
        .iter()
        .filter(|u| !u.login.is_empty())
        .map(|u| u.login.clone())
        .collect();
    if !assignee_names.is_empty() {
        extra_meta = extra_meta.push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(small(c, "Assignees:"))
                .push(body(c, assignee_names.join(", "))),
        );
    }
    if let Some(m) = &pr.milestone {
        extra_meta = extra_meta.push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(small(c, "Milestone:"))
                .push(badge(c, m.title.clone(), BadgeKind::Info)),
        );
    }
    col = col.push(extra_meta);

    if open && pr.mergeable_state.as_deref() == Some("dirty") {
        col = col.push(error_box(c, "Merge conflicts: this branch has conflicts with the base branch. Resolve them locally, push, and refresh.", None));
    }

    // Tabs
    let tab_items: Vec<(String, bool, Message)> = PullTab::ALL
        .iter()
        .map(|t| (t.label().to_string(), pv.tab == *t, Message::Pull(PullMsg::SetTab(*t))))
        .collect();
    col = col.push(tabs(c, tab_items));

    match pv.tab {
        PullTab::Conversation => col = col.push(conversation(app, pv, data)),
        PullTab::Files => col = col.push(files_tab(app, pv, data)),
        PullTab::Commits => col = col.push(commits_tab(app, data)),
        PullTab::Checks => col = col.push(checks_tab(app, pv, data)),
    }

    col.into()
}

// ---------- Conversation tab ----------

fn conversation<'a>(app: &'a App, pv: &'a PullViewState, data: &'a PullDetailData) -> El<'a> {
    let c = &app.colors;
    let pr = &data.pr;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    // Description card
    let mut desc = Column::new().spacing(8).width(Length::Fill);
    desc = desc.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(h3(c, "Description"))
        .push(hfill())
        .push(btn_sm(
            c,
            if pv.editing_body { "Editing" } else { "Edit" },
            if pv.editing_body { None } else { Some(Message::Pull(PullMsg::StartEditBody)) },
            ButtonKind::Ghost,
        )));
    if pv.editing_body {
        desc = desc.push(input(c, "Description (Markdown, single line)", &pv.body_input, |v| Message::Pull(PullMsg::BodyInput(v))));
        desc = desc.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(btn_sm(c, "Save", Some(Message::Pull(PullMsg::SaveBody)), ButtonKind::Primary))
            .push(btn_sm(c, "Cancel", Some(Message::Pull(PullMsg::CancelBody)), ButtonKind::Ghost))
            .push(small(c, "Newlines cannot be entered here; edit longer descriptions on GitHub.")));
    } else if pr.body_text().trim().is_empty() {
        desc = desc.push(muted(c, "No description provided."));
    } else {
        desc = desc.push(markdown_view(c, pr.body_text()));
    }
    col = col.push(card_pad(c, desc));

    // Merge / status box
    col = col.push(merge_box(app, pv, data));

    // Reviews
    if !data.reviews.is_empty() {
        let mut rcol = Column::new().spacing(10).width(Length::Fill);
        for r in &data.reviews {
            let who = r.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());
            let kind = match r.state.as_str() {
                "APPROVED" => BadgeKind::Success,
                "CHANGES_REQUESTED" => BadgeKind::Danger,
                "DISMISSED" => BadgeKind::Neutral,
                _ => BadgeKind::Info,
            };
            let label = r.state.replace('_', " ").to_lowercase();
            let mut ccol = Column::new().spacing(6).width(Length::Fill)
                .push(Row::new().spacing(8).align_y(Alignment::Center)
                    .push(avatar(c, &who, 20.0))
                    .push(h3(c, who))
                    .push(badge(c, label, kind))
                    .push(small(c, when(&r.submitted_at))));
            if let Some(b) = r.body.as_deref().filter(|b| !b.trim().is_empty()) {
                ccol = ccol.push(markdown_view(c, b));
            }
            rcol = rcol.push(ccol);
        }
        col = col.push(card_pad(c, Column::new().spacing(8).width(Length::Fill)
            .push(h3(c, format!("Reviews ({})", data.reviews.len())))
            .push(rcol)));
    }

    // Pending inline comment form (opened from the Files tab)
    if let Some(inline) = pv.inline.as_ref() {
        col = col.push(inline_form(app, pv, inline));
    }

    // Review threads (GraphQL)
    let threads_view: El<'a> = match &pv.threads {
        Load::Ready(threads) => {
            if threads.is_empty() {
                empty(c, "message", "No review conversations", "Inline review comments on this pull request appear here as threads.")
            } else {
                let mut tcol = Column::new().spacing(8).width(Length::Fill);
                for t in threads {
                    tcol = tcol.push(thread_card(app, pv, t));
                }
                card_pad(c, Column::new().spacing(8).width(Length::Fill)
                    .push(h3(c, format!("Review conversations ({})", threads.len())))
                    .push(tcol))
            }
        }
        Load::Failed(e) => card_pad(c, Column::new().spacing(8)
            .push(h3(c, "Review conversations"))
            .push(error_box(c, e, None))
            .push(small(c, "Review conversations come from the GitHub GraphQL API. The flat comment list below still shows all inline comments."))),
        Load::Idle | Load::Loading => loading(c, "Loading review conversations…"),
    };
    col = col.push(threads_view);

    // Flat list of all inline review comments (REST)
    if !data.review_comments.is_empty() {
        let mut rcol = Column::new().spacing(8).width(Length::Fill);
        for rc in &data.review_comments {
            rcol = rcol.push(review_comment_card(app, pv, rc));
        }
        col = col.push(card_pad(c, Column::new().spacing(8).width(Length::Fill)
            .push(Row::new().spacing(8).align_y(Alignment::Center)
                .push(h3(c, format!("Review comments ({})", data.review_comments.len())))
                .push(hfill())
                .push(small(c, "All inline comments, including replies")))
            .push(rcol)));
    }

    // Comment + review composer
    col = col.push(composer(app, pv));
    col.into()
}

fn merge_box<'a>(app: &'a App, pv: &'a PullViewState, data: &'a PullDetailData) -> El<'a> {
    let c = &app.colors;
    let pr = &data.pr;
    let mut col = Column::new().spacing(10).width(Length::Fill);

    if pr.is_merged() {
        let by = pr.merged_by.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "someone".into());
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(badge(c, "Merged", BadgeKind::Purple))
            .push(body(c, format!("Merged by {by} {}", when(&pr.merged_at)))));
        return card_pad(c, col);
    }

    if pr.state != "open" {
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(badge(c, "Closed", BadgeKind::Danger))
            .push(body(c, "This pull request is closed. Reopen it to merge, change draft state, or edit it.")));
        col = col.push(btn(
            c,
            "Reopen pull request",
            if pv.busy { None } else { Some(Message::Pull(PullMsg::ToggleState)) },
            ButtonKind::Success,
        ));
        return card_pad(c, col);
    }

    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(h3(c, "Merge pull request"))
        .push(hfill())
        .push(btn_sm(
            c,
            if pr.is_draft() { "Mark ready for review" } else { "Convert to draft" },
            if pv.busy { None } else { Some(Message::Pull(PullMsg::ToggleDraft)) },
            ButtonKind::Ghost,
        ))
        .push(btn_sm(
            c,
            "Close pull request",
            if pv.busy { None } else { Some(Message::Pull(PullMsg::ToggleState)) },
            ButtonKind::Ghost,
        )));

    match pr.mergeable {
        Some(true) => col = col.push(badge(c, "No conflicts — ready to merge", BadgeKind::Success)),
        Some(false) => col = col.push(error_box(c, "This branch has conflicts that must be resolved before merging. Resolve them in a local clone, push, then refresh.", None)),
        None => col = col.push(small(c, "GitHub has not finished computing mergeability. Refresh in a moment.")),
    }
    if let Some(ms) = pr.mergeable_state.as_deref() {
        if !ms.is_empty() && ms != "clean" {
            col = col.push(small(c, format!("Merge state: {ms}")));
        }
    }
    if pr.is_draft() {
        col = col.push(small(c, "Draft pull requests cannot be merged until they are marked ready for review."));
    }

    let mut methods = Row::new().spacing(6).align_y(Alignment::Center).push(small(c, "Method"));
    for m in MergeMethod::ALL {
        methods = methods.push(btn_sm(
            c,
            m.label(),
            Some(Message::Pull(PullMsg::ToggleMergeMethod(m))),
            if pv.merge_method == m { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    col = col.push(methods);

    if pv.merge_method == MergeMethod::Rebase {
        col = col.push(small(c, "Rebase and merge rewrites the pull request commits onto the base branch without a merge commit."));
    } else {
        col = col.push(input(c, "Commit title (optional — defaults to the pull request title)", &pv.merge_title, |v| Message::Pull(PullMsg::MergeTitle(v))));
        col = col.push(input(c, "Commit message (optional)", &pv.merge_message, |v| Message::Pull(PullMsg::MergeMessage(v))));
    }

    let blocked = pv.busy || pr.mergeable == Some(false) || pr.is_draft();
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(btn(
            c,
            if pv.busy { "Working…" } else { "Merge pull request" },
            if blocked { None } else { Some(Message::Pull(PullMsg::Merge)) },
            ButtonKind::Primary,
        ))
        .push(btn(
            c,
            "Update branch from base",
            if pv.busy { None } else { Some(Message::Pull(PullMsg::UpdateBranch)) },
            ButtonKind::Secondary,
        ))
        .push(small(c, format!("{} → {}", ref_label(&pr.head), ref_label(&pr.base)))));

    card_pad(c, col)
}

fn thread_card<'a>(app: &'a App, pv: &'a PullViewState, thread: &'a ReviewThread) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let mut col = Column::new().spacing(8).width(Length::Fill);

    let mut head = Row::new().spacing(8).align_y(Alignment::Center)
        .push(mono(c, thread.path.clone(), 12.0));
    if let Some(line) = thread.line {
        head = head.push(small(c, format!("line {line}")));
    }
    if thread.is_resolved {
        head = head.push(badge(c, "Resolved", BadgeKind::Success));
    }
    if thread.is_outdated {
        head = head.push(badge(c, "Outdated", BadgeKind::Neutral));
    }
    head = head.push(hfill()).push(btn_sm(
        c,
        if thread.is_resolved { "Unresolve" } else { "Resolve conversation" },
        Some(Message::Pull(PullMsg::ResolveThread(thread.id.clone(), !thread.is_resolved))),
        ButtonKind::Secondary,
    ));
    col = col.push(head);

    for tc in &thread.comments {
        let who = tc.author.as_ref().map(|a| a.login.clone()).unwrap_or_else(|| "ghost".into());
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(avatar(c, &who, 20.0))
            .push(h3(c, who))
            .push(small(c, when(&tc.created_at))));
        col = col.push(markdown_view(c, &tc.body));
    }

    // Reply box binds to the last comment of the thread (needs its REST database id).
    if let (Some(last_id), Some(last)) = (
        thread.comments.iter().rev().find_map(|tc| tc.database_id),
        thread.comments.last(),
    ) {
        let replying = pv.reply_to.as_ref().filter(|(cid, _)| *cid == last_id);
        match replying {
            Some((_, body)) => {
                col = col.push(input(c, "Reply…", body, |v| Message::Pull(PullMsg::ReplyBody(v))));
                col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
                    .push(btn_sm(c, "Post reply", Some(Message::Pull(PullMsg::SubmitReply)), ButtonKind::Primary))
                    .push(btn_sm(c, "Cancel", Some(Message::Pull(PullMsg::CancelReply)), ButtonKind::Ghost)));
            }
            None => {
                let who = last.author.as_ref().map(|a| a.login.clone()).unwrap_or_default();
                col = col.push(btn_sm(
                    c,
                    "Reply",
                    Some(Message::Pull(PullMsg::ReplyStart(last_id, who, String::new()))),
                    ButtonKind::Ghost,
                ));
            }
        }
    } else {
        col = col.push(small(c, "Reply requires a comment stored on GitHub with a known REST id."));
    }

    container(col)
        .width(Length::Fill)
        .padding(12)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(cc.elevated)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn review_comment_card<'a>(app: &'a App, pv: &'a PullViewState, rc: &'a ReviewComment) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let who = rc.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());
    let editing = pv.editing_comment.as_ref().filter(|(id, _)| *id == rc.id);
    let replying = pv.reply_to.as_ref().filter(|(cid, _)| *cid == rc.id);

    let mut col = Column::new().spacing(6).width(Length::Fill);
    let mut head = Row::new().spacing(8).align_y(Alignment::Center)
        .push(avatar(c, &who, 20.0))
        .push(h3(c, who.clone()))
        .push(mono(c, format!("{}:{}", rc.path, rc.line.or(rc.original_line).unwrap_or(0)), 11.5))
        .push(small(c, when(&rc.created_at)));
    if let Some(reply_to) = rc.in_reply_to_id {
        head = head.push(small(c, format!("reply to #{reply_to}")));
    }
    head = head.push(hfill());
    if editing.is_none() && replying.is_none() {
        head = head.push(btn_sm(
            c,
            "Reply",
            Some(Message::Pull(PullMsg::ReplyStart(rc.id, who.clone(), String::new()))),
            ButtonKind::Ghost,
        ));
        head = head.push(btn_sm(
            c,
            "Edit",
            Some(Message::Pull(PullMsg::EditReviewComment(rc.id, rc.body.clone()))),
            ButtonKind::Ghost,
        ));
        head = head.push(btn_sm(
            c,
            "Delete",
            Some(Message::Pull(PullMsg::DeleteReviewComment(rc.id))),
            ButtonKind::Ghost,
        ));
    }
    col = col.push(head);

    match editing {
        Some((_, text)) => {
            col = col.push(input(c, "Edit review comment", text, |v| Message::Pull(PullMsg::EditReviewComment(rc.id, v))));
            col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
                .push(btn_sm(
                    c,
                    "Save",
                    if text.trim().is_empty() { None } else { Some(Message::Pull(PullMsg::SaveReviewComment(rc.id, text.clone()))) },
                    ButtonKind::Primary,
                ))
                .push(small(c, "Saving updates the comment on GitHub.")));
        }
        None => {
            if !rc.diff_hunk.trim().is_empty() {
                col = col.push(patch_view(c, Some(rc.diff_hunk.as_str())));
            }
            col = col.push(markdown_view(c, &rc.body));
        }
    }

    if let Some((_, body)) = replying {
        col = col.push(input(c, "Reply…", body, |v| Message::Pull(PullMsg::ReplyBody(v))));
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(btn_sm(
                c,
                "Post reply",
                if body.trim().is_empty() { None } else { Some(Message::Pull(PullMsg::SubmitReply)) },
                ButtonKind::Primary,
            ))
            .push(btn_sm(c, "Cancel", Some(Message::Pull(PullMsg::CancelReply)), ButtonKind::Ghost)));
    }

    container(col)
        .width(Length::Fill)
        .padding(12)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(cc.elevated)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn inline_form<'a>(app: &'a App, pv: &'a PullViewState, inline: &'a InlineCommentForm) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let start = crate::review::parse_start_line(&inline.start_line_input, inline.line);
    let range_label = match (start, inline.start_line_input.trim().is_empty()) {
        (Some(s), _) => format!("{}:{}-{} ({})", inline.path, s, inline.line, inline.side),
        (None, false) => format!("{}:{} ({}) · invalid start line, using single line", inline.path, inline.line, inline.side),
        (None, true) => format!("{}:{} ({})", inline.path, inline.line, inline.side),
    };
    let mut col = Column::new().spacing(8).width(Length::Fill)
        .push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(h3(c, "Inline comment"))
            .push(mono(c, range_label, 12.0))
            .push(hfill())
            .push(btn_sm(c, "Cancel", Some(Message::Pull(PullMsg::CancelInline)), ButtonKind::Ghost)));
    if let Some(e) = &inline.error {
        col = col.push(error_box(c, e, None));
    }
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(container(input(c, "Start line (optional, earlier line for a range)", &inline.start_line_input, |v| Message::Pull(PullMsg::InlineStartLine(v)))).width(Length::FillPortion(1)))
        .push(Row::new().spacing(6).align_y(Alignment::Center)
            .push(check(c, "Suggested change", inline.suggestion, |_| Message::Pull(PullMsg::ToggleInlineSuggestion)))
            .push(small(c, "Wraps the text in a suggestion block"))));
    col = col.push(textarea(c, "Write Markdown for this line or range…", &inline.content, 130.0, |action| {
        Message::Pull(PullMsg::InlineAction(action))
    }));
    let empty = inline.body.trim().is_empty();
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(btn_sm(
            c,
            "Add to review",
            if pv.busy || empty { None } else { Some(Message::Pull(PullMsg::QueueInline)) },
            ButtonKind::Primary,
        ))
        .push(btn_sm(
            c,
            "Post now",
            if pv.busy || empty { None } else { Some(Message::Pull(PullMsg::SubmitInline)) },
            ButtonKind::Secondary,
        ))
        .push(small(c, "Add to review batches comments into one review. Post now sends this comment alone.")));
    let _ = cc;
    card_pad(c, col)
}

/// Pending review batch, decision, summary and submit controls. Used in the Conversation tab and
/// below the diff when comments are queued from the Files tab.
fn review_panel<'a>(app: &'a App, pv: &'a PullViewState) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let inline_draft = pv.inline.as_ref().map(|i| !i.body.trim().is_empty()).unwrap_or(false);
    let pending_extra = usize::from(inline_draft);
    let total_pending = pv.pending_review.len() + pending_extra;
    let mut col = Column::new().spacing(8).width(Length::Fill);
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(h3(c, "Submit a review"))
        .push(hfill())
        .push(badge(
            c,
            format!("{total_pending} pending"),
            if total_pending > 0 { BadgeKind::Accent } else { BadgeKind::Neutral },
        )));
    if pv.pending_review.is_empty() {
        col = col.push(small(c, "No pending inline comments. Open Files changed and choose + on a diff line (or Suggest) to batch comments into this review."));
    } else {
        let mut list = Column::new().spacing(6).width(Length::Fill);
        for (i, p) in pv.pending_review.iter().enumerate() {
            let loc = match p.start_line {
                Some(s) => format!("{}:{}-{}", p.path, s, p.line),
                None => format!("{}:{}", p.path, p.line),
            };
            let mut head = Row::new().spacing(6).align_y(Alignment::Center)
                .push(mono(c, loc, 11.5))
                .push(badge(c, p.side.clone(), BadgeKind::Neutral));
            if p.suggestion {
                head = head.push(badge(c, "Suggestion", BadgeKind::Purple));
            }
            head = head.push(hfill()).push(btn_sm(
                c,
                "Remove",
                Some(Message::Pull(PullMsg::RemovePendingComment(i))),
                ButtonKind::Ghost,
            ));
            let rendered = p.rendered_body();
            let preview: String = if rendered.chars().count() > 300 {
                format!("{}…", rendered.chars().take(300).collect::<String>())
            } else {
                rendered
            };
            list = list.push(container(
                Column::new().spacing(4).width(Length::Fill)
                    .push(head)
                    .push(text(preview).size(11.5).color(c.text_secondary).font(MONO)),
            )
            .padding(8)
            .width(Length::Fill)
            .style(move |_t| container::Style {
                background: Some(iced::Background::Color(cc.input_bg)),
                border: iced::Border { color: cc.border, width: 1.0, radius: 7.0.into() },
                ..container::Style::default()
            }));
        }
        col = col.push(list);
        col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
            .push(small(c, format!("{} inline comment(s) will be submitted together.", pv.pending_review.len())))
            .push(hfill())
            .push(btn_sm(c, "Discard pending", Some(Message::Pull(PullMsg::DiscardPendingReview)), ButtonKind::Ghost)));
    }
    if inline_draft {
        col = col.push(small(c, "The open inline comment form will also be included in this review."));
    }

    let mut events = Row::new().spacing(6).align_y(Alignment::Center).push(small(c, "Decision"));
    for (value, label) in [("COMMENT", "Comment"), ("APPROVE", "Approve"), ("REQUEST_CHANGES", "Request changes")] {
        let active = pv.review_event == value;
        events = events.push(btn_sm(
            c,
            label,
            Some(Message::Pull(PullMsg::SetReviewEvent(value.to_string()))),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    col = col.push(events);
    col = col.push(small(c, "Review summary (Markdown supported)"));
    col = col.push(textarea(
        c,
        "Review summary (optional for comments, recommended for approvals and change requests)",
        &pv.review_content,
        90.0,
        |action| Message::Pull(PullMsg::ReviewAction(action)),
    ));

    let event = pv.review_event.as_str();
    let has_inline = total_pending > 0;
    let review_ok = !pv.busy
        && match event {
            "APPROVE" | "REQUEST_CHANGES" => true,
            _ => !pv.review_body.trim().is_empty() || has_inline,
        };
    let hint = match event {
        "APPROVE" => "Approves the pull request (optionally with a summary and inline comments).",
        "REQUEST_CHANGES" => "Requests changes from the author. A summary is strongly recommended.",
        _ => "Comment review. Write a summary or add an inline comment first.",
    };
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(small(c, hint))
        .push(hfill())
        .push(btn(
            c,
            if pv.busy { "Submitting…" } else { "Submit review" },
            if review_ok { Some(Message::Pull(PullMsg::SubmitReview)) } else { None },
            ButtonKind::Primary,
        )));
    col.into()
}

fn composer<'a>(app: &'a App, pv: &'a PullViewState) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let can_post = !pv.busy && !pv.comment_text.trim().is_empty();
    let mut col = Column::new().spacing(10).width(Length::Fill);

    col = col.push(h3(c, "Add a comment"));
    col = col.push(input(c, "Leave a comment…", &pv.comment_text, |v| Message::Pull(PullMsg::CommentText(v))));
    col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(small(c, "Markdown supported"))
        .push(hfill())
        .push(btn(
            c,
            if pv.busy { "Working…" } else { "Comment" },
            if can_post { Some(Message::Pull(PullMsg::SubmitComment)) } else { None },
            ButtonKind::Primary,
        )));

    col = col.push(iced::widget::horizontal_rule(1).style(move |_t| style::rule_style(&cc)));
    col = col.push(review_panel(app, pv));

    card_pad(c, col)
}

// ---------- Files tab ----------

/// Compact line-level action button used beside diff rows.
fn line_btn<'a>(c: &Colors, label: &str, msg: Message) -> El<'a> {
    let cc = *c;
    button(text(label.to_string()).size(11.0).color(c.text_secondary).font(FONT_SEMIBOLD))
        .padding([1, 6])
        .style(move |_t, s| style::tab_style(&cc, false)(_t, s))
        .on_press(msg)
        .into()
}

/// Diff viewer with old/new line numbers and per-line review controls. Added and context lines
/// anchor comments to the new file (RIGHT); removed lines anchor to the old file (LEFT).
fn diff_view<'a>(app: &'a App, pv: &'a PullViewState, file: &'a PrFile) -> El<'a> {
    let c = &app.colors;
    let Some(patch) = file.patch.as_deref().filter(|p| !p.trim().is_empty()) else {
        return small(c, "No textual diff available for this file.");
    };
    let mut col = Column::new().spacing(0).width(Length::Fill);
    for line in crate::review::parse_patch(patch) {
        use crate::review::DiffLineKind;
        match line.kind {
            DiffLineKind::Hunk => {
                let bg = c.hunk_bg;
                col = col.push(
                    container(text(line.raw.clone()).size(12).color(c.hunk_fg).font(MONO))
                        .width(Length::Fill)
                        .padding([2, 8])
                        .style(move |_t| container::Style {
                            background: Some(iced::Background::Color(bg)),
                            ..container::Style::default()
                        }),
                );
                continue;
            }
            DiffLineKind::Meta => {
                col = col.push(
                    container(text(line.raw.clone()).size(11.5).color(c.text_muted).font(MONO))
                        .width(Length::Fill)
                        .padding([1, 8]),
                );
                continue;
            }
            _ => {}
        }
        let (fg, row_bg) = match line.kind {
            DiffLineKind::Added => (c.add_fg, Some(c.add_bg)),
            DiffLineKind::Removed => (c.del_fg, Some(c.del_bg)),
            _ => (c.text, None),
        };
        let marker = match line.kind {
            DiffLineKind::Added => "+",
            DiffLineKind::Removed => "-",
            _ => " ",
        };
        let anchor = line.anchor();
        let target = anchor
            .map(|(n, side)| {
                pv.inline
                    .as_ref()
                    .map(|i| i.path == file.filename && i.line == n && i.side == side)
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        let bg = if target { Some(c.accent_soft) } else { row_bg };
        let old_label = line.old_line.map(|n| n.to_string()).unwrap_or_default();
        let new_label = line.new_line.map(|n| n.to_string()).unwrap_or_default();
        let mut row = Row::new()
            .spacing(0)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .push(container(text(old_label).size(11.0).color(c.text_muted).font(MONO))
                .width(Length::Fixed(40.0))
                .align_x(Alignment::End)
                .padding([1, 5]))
            .push(container(text(new_label).size(11.0).color(c.text_muted).font(MONO))
                .width(Length::Fixed(40.0))
                .align_x(Alignment::End)
                .padding([1, 5]))
            .push(container(text(marker.to_string()).size(12).color(fg).font(MONO)).width(Length::Fixed(16.0)))
            .push(
                container(text(line.content.clone()).size(12).color(fg).font(MONO))
                    .width(Length::Fill)
                    .padding([1, 4]),
            );
        if let Some((n, side)) = anchor {
            row = row.push(line_btn(
                c,
                "+",
                Message::Pull(PullMsg::OpenInline {
                    path: file.filename.clone(),
                    line: n,
                    side: side.to_string(),
                }),
            ));
            if line.kind == DiffLineKind::Added {
                row = row.push(line_btn(
                    c,
                    "Suggest",
                    Message::Pull(PullMsg::OpenInlineSuggestion {
                        path: file.filename.clone(),
                        line: n,
                        side: side.to_string(),
                        line_text: line.content.clone(),
                    }),
                ));
            }
        }
        col = col.push(
            container(row)
                .width(Length::Fill)
                .padding([0, 4])
                .style(move |_t| container::Style {
                    background: bg.map(iced::Background::Color),
                    ..container::Style::default()
                }),
        );
    }
    container(col).width(Length::Fill).padding([6, 0]).into()
}

fn files_tab<'a>(app: &'a App, pv: &'a PullViewState, data: &'a PullDetailData) -> El<'a> {
    let c = &app.colors;
    if data.files.is_empty() {
        return empty(c, "file", "No file changes", "This pull request changes no files, or the file list could not be loaded.");
    }
    let idx = pv.selected_file.min(data.files.len() - 1);

    let mut list = Column::new().spacing(2).width(Length::Fixed(290.0));
    for (i, f) in data.files.iter().enumerate() {
        let selected = i == idx;
        let cc = *c;
        let color = if selected { c.accent } else { c.text_secondary };
        let label = format!("{}  +{} -{}", f.filename, f.additions, f.deletions);
        list = list.push(button(text(label).size(11.5).color(color).font(MONO))
            .padding([6, 8])
            .width(Length::Fill)
            .style(move |_t, s| style::tab_style(&cc, selected)(_t, s))
            .on_press(Message::Pull(PullMsg::SelectFile(i))));
    }

    let f = &data.files[idx];
    let mut right = Column::new().spacing(8).width(Length::Fill);
    right = right.push(Row::new().spacing(8).align_y(Alignment::Center)
        .push(mono(c, f.filename.clone(), 13.0))
        .push(badge(c, f.status.clone(), state_kind(&f.status)))
        .push(small(c, format!("+{}", f.additions)))
        .push(small(c, format!("-{}", f.deletions))));
    if let Some(prev) = &f.previous_filename {
        right = right.push(small(c, format!("Renamed from {prev}")));
    }
    right = right.push(small(c, "Choose + on any diff line to comment, or Suggest on an added line. Add comments to the review to submit them together."));

    if let Some(inline) = pv.inline.as_ref().filter(|i| i.path == f.filename) {
        right = right.push(inline_form(app, pv, inline));
    }

    right = right.push(diff_view(app, pv, f));

    let row = Row::new()
        .spacing(12)
        .push(container(list))
        .push(container(right).width(Length::Fill));
    let mut out = Column::new().spacing(12).width(Length::Fill).push(row);
    if !pv.pending_review.is_empty() || pv.inline.is_some() {
        out = out.push(card_pad(c, review_panel(app, pv)));
    }
    out.into()
}

// ---------- Commits tab ----------

fn commits_tab<'a>(app: &'a App, data: &'a PullDetailData) -> El<'a> {
    let c = &app.colors;
    if data.commits.is_empty() {
        return empty(c, "commit", "No commits", "Commit data is not available for this pull request.");
    }
    let mut col = Column::new().spacing(6).width(Length::Fill);
    for commit in &data.commits {
        let sha: String = commit.sha.chars().take(7).collect();
        let msg = commit.commit.message.lines().next().unwrap_or("").to_string();
        let author = commit
            .author
            .as_ref()
            .map(|u| u.login.clone())
            .unwrap_or_else(|| commit.commit.author.name.clone());
        let date = commit.commit.author.date.clone();
        let date = crate::util::parse_iso(&date)
            .map(|dt| crate::util::relative_time_now(dt.timestamp()))
            .unwrap_or(date);
        let row = Row::new().spacing(10).align_y(Alignment::Center).width(Length::Fill)
            .push(mono(c, sha, 12.0))
            .push(container(Column::new().spacing(2)
                .push(body(c, msg))
                .push(small(c, format!("{author} · {date}")))).width(Length::Fill))
            .push(btn_sm(c, "Open", Some(Message::OpenUrl(commit.html_url.clone())), ButtonKind::Ghost));
        col = col.push(card(c, row));
    }
    col.into()
}

// ---------- Checks tab ----------

fn checks_tab<'a>(app: &'a App, pv: &'a PullViewState, data: &'a PullDetailData) -> El<'a> {
    let c = &app.colors;
    if data.workflows.is_empty() {
        return empty(c, "workflow", "No check runs", "No workflow runs are associated with this pull request's head commit.");
    }
    let mut col = Column::new().spacing(6).width(Length::Fill);
    for wf in &data.workflows {
        let status = wf
            .conclusion
            .clone()
            .or_else(|| wf.status.clone())
            .unwrap_or_else(|| "unknown".into());
        let name = wf
            .name
            .clone()
            .filter(|n| !n.is_empty())
            .or_else(|| Some(wf.display_title.clone()).filter(|t| !t.is_empty()))
            .unwrap_or_else(|| format!("Run #{}", wf.run_number));
        let branch = wf.head_branch.clone().unwrap_or_default();
        let row = Row::new().spacing(8).align_y(Alignment::Center).width(Length::Fill)
            .push(badge(c, status.replace('_', " "), state_kind(&status)))
            .push(container(Column::new().spacing(2)
                .push(body(c, name))
                .push(small(c, format!("{} · {} · run #{} · {}", wf.event, branch, wf.run_number, when(&wf.updated_at))))).width(Length::Fill))
            .push(btn_sm(
                c,
                "Open run",
                Some(Message::Pull(PullMsg::OpenRun { owner: pv.owner.clone(), repo: pv.repo.clone(), run_id: wf.id })),
                ButtonKind::Secondary,
            ));
        col = col.push(card(c, row));
    }
    col.into()
}

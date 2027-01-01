//! Developer activity: local commits, GitHub events, assigned issues and review requests.

use crate::app::App;
use crate::git::CommitNode;
use crate::github::types::{Event, Issue};
use crate::message::Message;
use crate::state::{ActivityMsg, Load, Route};
use crate::theme::Colors;
use crate::ui::common::{self, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util;
use iced::widget::{button, text, Column, Row};
use iced::{Alignment, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let actions = vec![common::btn_icon(
        c,
        "refresh",
        Some("Refresh"),
        Some(Message::Activity(ActivityMsg::Refresh)),
        ButtonKind::Secondary,
    )];
    let a = &app.activity;
    let mut col = Column::new().spacing(16).width(Length::Fill);

    if !a.loaded {
        col = col.push(common::loading(c, "Loading your activity…"));
    }

    col = col.push(local_commits_section(app));

    if app.signed_in() {
        col = col.push(events_section(app));
        let assigned = issue_section(c, "Assigned issues", "issue", "No open issues are assigned to you.", &a.assigned);
        col = col.push(assigned);
        let review = issue_section(c, "Review requested", "pr", "No open pull requests are waiting for your review.", &a.review_requested);
        col = col.push(review);
    } else {
        col = col.push(common::card_pad(
            c,
            Column::new()
                .spacing(8)
                .width(Length::Fill)
                .push(common::h3(c, "GitHub activity"))
                .push(common::muted(
                    c,
                    "Sign in to your GitHub account to see recent events, issues assigned to you and pull requests that request your review. Local commits from your active workspace are shown above.",
                )),
        ));
    }

    common::page(
        c,
        "Activity",
        Some("Your commits, GitHub events, issues and review requests in one place"),
        actions,
        col.into(),
    )
}

fn row_button<'a>(c: &Colors, content: impl Into<El<'a>>, on_press: Option<Message>) -> El<'a> {
    button(content)
        .width(Length::Fill)
        .padding(10)
        .style(style::button_style(c, ButtonKind::Subtle))
        .on_press_maybe(on_press)
        .into()
}

// ---------- Local commits ----------

fn local_commits_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let a = &app.activity;
    let repo_count = a.workspace_paths.len();
    let count_label = if repo_count > 0 {
        format!("{} in workspace", util::pluralize(repo_count, "repository", "repositories"))
    } else {
        "No repositories in workspace".to_string()
    };
    let trailing: El<'a> = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::small(c, count_label))
        .push(common::link_btn(c, "Workspaces", Some(Message::Nav(Route::Workspace))))
        .into();

    let body: El<'a> = common::state(c, &a.local_commits, |commits| {
        if commits.is_empty() {
            return if a.workspace_paths.is_empty() {
                common::empty(
                    c,
                    "commit",
                    "No workspace repositories",
                    "Add repositories to your active workspace to see their local commits here.",
                )
            } else {
                common::empty(c, "commit", "No local commits", "The repositories in your active workspace have no commits yet.")
            };
        }
        let mut col = Column::new().spacing(2).width(Length::Fill);
        for (repo, node) in commits {
            col = col.push(commit_line(c, repo, node));
        }
        col.into()
    });

    common::section(c, "Recent local commits", Some(trailing), body)
}

fn commit_line<'a>(c: &Colors, repo: &str, node: &CommitNode) -> El<'a> {
    let short: String = node.sha.chars().take(7).collect();
    let summary = util::first_line(&node.summary).to_string();
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::badge(c, repo.to_string(), BadgeKind::Accent))
        .push(common::mono(c, short, 12.0))
        .push(
            text(if summary.is_empty() { "(no commit message)".to_string() } else { summary })
                .size(13)
                .color(c.text)
                .font(SEMI),
        )
        .push(common::hfill());
    if let Some(first) = node.refs.first() {
        top = top.push(common::badge(c, first.clone(), BadgeKind::Purple));
    }
    let mut meta = format!("{} · {}", if node.author.is_empty() { "unknown author" } else { node.author.as_str() }, util::relative_time_now(node.time));
    if node.refs.len() > 1 {
        meta.push_str(&format!(" · {}", node.refs[1..].join(", ")));
    }
    if !node.email.is_empty() {
        meta.push_str(&format!(" · {}", node.email));
    }
    let col = Column::new().spacing(3).width(Length::Fill).push(top).push(common::small(c, meta));
    let on_press = Some(Message::Activity(ActivityMsg::OpenLocalCommit { repo: repo.to_string(), sha: node.sha.clone() }));
    row_button(c, col, on_press)
}

// ---------- GitHub events ----------

fn events_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let body: El<'a> = common::state(c, &app.activity.events, |events| {
        if events.is_empty() {
            return common::empty(
                c,
                "bell",
                "No recent events",
                "GitHub did not return any recent public activity for your account.",
            );
        }
        let mut col = Column::new().spacing(2).width(Length::Fill);
        for e in events {
            col = col.push(event_line(c, e));
        }
        col.into()
    });
    common::section(c, "GitHub events", None, body)
}

fn event_line<'a>(c: &Colors, e: &Event) -> El<'a> {
    let actor = e.actor.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());
    let mut meta = format!("@{actor}");
    if let Some(repo) = &e.repo {
        meta.push_str(&format!(" · {}", repo.name));
    }
    if let Some(t) = e.created_at.as_deref().and_then(util::parse_iso) {
        meta.push_str(&format!(" · {}", util::relative_time_now(t.timestamp())));
    }
    let col = Column::new()
        .spacing(2)
        .width(Length::Fill)
        .push(text(e.summary()).size(13).color(c.text).font(SEMI))
        .push(common::small(c, meta));
    let mut row = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(common::avatar(c, &actor, 26.0))
        .push(col);
    let kind_label = e
        .r#type
        .as_deref()
        .unwrap_or("")
        .trim_end_matches("Event")
        .to_string();
    if !kind_label.is_empty() {
        row = row.push(common::badge(c, kind_label, BadgeKind::Neutral));
    }
    let on_press = e
        .repo
        .as_ref()
        .filter(|r| !r.name.is_empty())
        .map(|r| Message::Activity(ActivityMsg::OpenRepo(r.name.clone())));
    row_button(c, row, on_press)
}

// ---------- Issues / review requests ----------

fn issue_section<'a>(c: &Colors, title: &str, icon: &str, empty_msg: &str, load: &'a Load<Vec<Issue>>) -> El<'a> {
    let body: El<'a> = common::state(c, load, |issues| {
        if issues.is_empty() {
            return common::empty(c, icon, "Nothing here", empty_msg);
        }
        let mut col = Column::new().spacing(2).width(Length::Fill);
        for issue in issues {
            col = col.push(issue_line(c, issue));
        }
        col.into()
    });
    let trailing = load.ready().filter(|l| !l.is_empty()).map(|l| common::small(c, util::format_number(l.len() as u64)));
    common::section(c, title, trailing, body)
}

fn issue_line<'a>(c: &Colors, issue: &Issue) -> El<'a> {
    let repo = issue.repo_full_name();
    let on_press = match repo.as_deref().and_then(|full| full.split_once('/')) {
        Some((o, r)) => Some(Message::Activity(ActivityMsg::OpenIssue {
            owner: o.to_string(),
            repo: r.to_string(),
            number: issue.number,
        })),
        None => {
            if issue.html_url.is_empty() {
                None
            } else {
                Some(Message::OpenUrl(issue.html_url.clone()))
            }
        }
    };

    let mut top = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some(full) = repo.as_ref() {
        top = top.push(common::badge(c, full.clone(), BadgeKind::Accent));
    }
    top = top.push(common::mono(c, format!("#{}", issue.number), 12.0));
    top = top.push(common::badge(c, issue.state.clone(), common::state_kind(&issue.state)));
    if issue.draft == Some(true) {
        top = top.push(common::badge(c, "Draft", BadgeKind::Purple));
    }
    top = top.push(common::hfill());
    if issue.comments > 0 {
        top = top.push(common::small(c, format!("{} comments", util::format_number(issue.comments))));
    }
    if let Some(upd) = issue.updated_at.as_deref().and_then(util::parse_iso) {
        top = top.push(common::small(c, format!("Updated {}", util::relative_time_now(upd.timestamp()))));
    }

    let mut bottom = Row::new().spacing(6).align_y(Alignment::Center);
    if let Some(user) = &issue.user {
        if !user.login.is_empty() {
            bottom = bottom.push(common::small(c, format!("by {}", user.login)));
        }
    }
    for l in issue.labels.iter().take(4) {
        bottom = bottom.push(common::label_chip(c, &l.name, &l.color));
    }
    if issue.labels.len() > 4 {
        bottom = bottom.push(common::small(c, format!("+{} more", issue.labels.len() - 4)));
    }
    if let Some(ms) = &issue.milestone {
        bottom = bottom.push(common::small(c, format!("Milestone: {}", ms.title)));
    }

    let body_text = util::truncate(&issue.title.replace('\n', " "), 160);
    let col = Column::new()
        .spacing(5)
        .width(Length::Fill)
        .push(top)
        .push(text(body_text).size(13).color(c.text).font(SEMI))
        .push(bottom);
    row_button(c, col, on_press)
}

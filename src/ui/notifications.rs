//! GitHub notifications inbox: filters, read state and per-thread actions.

use crate::app::App;
use crate::github::types::NotificationThread;
use crate::message::Message;
use crate::state::{NotifFilter, NotificationsMsg};
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, text, Column, Row};
use iced::{Alignment, Length};

fn notif_icon(kind: &str) -> &'static str {
    match kind {
        "Issue" => "issue",
        "PullRequest" => "pr",
        "Commit" => "commit",
        "Release" => "package",
        "Discussion" => "message",
        "RepositoryInvitation" | "RepositoryVulnerabilityAlert" => "repo",
        "CheckSuite" => "actions",
        "SecurityAlert" => "shield",
        _ => "bell",
    }
}

fn notif_kind_label(kind: &str) -> String {
    match kind {
        "PullRequest" => "Pull request".into(),
        "RepositoryInvitation" => "Invitation".into(),
        "RepositoryVulnerabilityAlert" => "Vulnerability alert".into(),
        "CheckSuite" => "Check suite".into(),
        "SecurityAlert" => "Security alert".into(),
        other => other.replace('_', " "),
    }
}

fn reason_kind(reason: &str) -> BadgeKind {
    match reason {
        "review_requested" | "assign" | "team_mention" | "mention" => BadgeKind::Accent,
        "security_alert" | "security_advisory_credit" => BadgeKind::Danger,
        "ci_activity" => BadgeKind::Info,
        "state_change" | "manual" | "approval_requested" | "invitation" => BadgeKind::Purple,
        _ => BadgeKind::Neutral,
    }
}

fn rel(iso: &Option<String>) -> String {
    iso.as_deref()
        .and_then(crate::util::parse_iso)
        .map(|dt| crate::util::relative_time_now(dt.timestamp()))
        .unwrap_or_default()
}

pub fn view(app: &App) -> El<'_> {
    let c = app.colors;
    let n = &app.notifications;

    let signed_in = app.signed_in();
    let any_unread = n.list.ready().map(|list| list.iter().any(|t| t.unread)).unwrap_or(false);

    let actions: Vec<El<'_>> = vec![
        btn_icon(&c, "refresh", Some("Refresh"), Some(Message::Notifications(NotificationsMsg::Refresh)), ButtonKind::Secondary),
        btn_icon(
            &c,
            "check",
            Some("Mark all read"),
            if signed_in && any_unread { Some(Message::Notifications(NotificationsMsg::MarkAllRead)) } else { None },
            ButtonKind::Primary,
        ),
    ];

    let subtitle = if signed_in {
        format!("{} unread · {}", app.unread_notifications, n.filter.label().to_lowercase())
    } else {
        "GitHub notification inbox".to_string()
    };

    let mut col = Column::new().spacing(12).width(Length::Fill);

    // Filter tabs + unread counter.
    let tabs_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(tabs(
            &c,
            NotifFilter::ALL
                .iter()
                .map(|f| (f.label().to_string(), n.filter == *f, Message::Notifications(NotificationsMsg::SetFilter(*f))))
                .collect(),
        ))
        .push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(icons::icon("bell", 14.0, if app.unread_notifications > 0 { c.accent } else { c.text_muted }))
                .push(small(&c, format!("{} unread", app.unread_notifications))),
        );
    col = col.push(tabs_row);

    let body: El<'_> = if !signed_in {
        error_box(&c, "Sign in to see your GitHub notifications. Patchwork reads them from the GitHub Notifications API.", None)
    } else {
        state(&c, &n.list, |threads| {
            if threads.is_empty() {
                return empty(&c, "bell", "You're all caught up", "No notifications match this filter.");
            }
            let mut rows = Column::new().spacing(6).width(Length::Fill);
            for t in threads {
                let busy = n.busy_thread.as_deref() == Some(t.id.as_str());
                rows = rows.push(thread_row(&c, t, busy));
            }
            rows.into()
        })
    };
    col = col.push(body);

    page(&c, "Notifications", Some(&subtitle), actions, col.into())
}

fn thread_row<'a>(c: &Colors, t: &NotificationThread, busy: bool) -> El<'a> {
    let cc = *c;
    let repo = t.repo_full_name();
    let number = t.subject_number();
    let updated = rel(&t.updated_at);

    let mut title_row = Row::new().spacing(8).align_y(Alignment::Center);
    if t.unread {
        title_row = title_row.push(text("●").size(10).color(cc.accent));
    }
    title_row = title_row
        .push(icons::icon(notif_icon(t.subject.r#type.as_str()), 15.0, if t.unread { cc.accent } else { cc.text_muted }))
        .push(h3(&cc, t.subject.title.as_str()))
        .push(badge(&cc, notif_kind_label(t.subject.r#type.as_str()), BadgeKind::Neutral))
        .push(badge(&cc, t.reason.replace('_', " "), reason_kind(t.reason.as_str())));

    let mut sub_parts: Vec<String> = Vec::new();
    let mut repo_label = repo.clone();
    if let Some(num) = number {
        repo_label = format!("{repo_label}#{num}");
    }
    if !repo_label.is_empty() {
        sub_parts.push(repo_label);
    }
    if !updated.is_empty() {
        sub_parts.push(format!("updated {updated}"));
    }
    sub_parts.push(if t.unread { "unread".into() } else { "read".into() });

    let mut left = Row::new().spacing(10).align_y(Alignment::Center);
    if t.unread {
        left = left.push(icons::icon("bell", 14.0, cc.accent));
    }
    left = left
        .push(Column::new().spacing(3).push(title_row).push(small(&cc, sub_parts.join(" · "))).width(Length::Fill))
        .push(icons::icon("chevron-right", 14.0, cc.text_muted));

    let open_btn = button(left)
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |t, s| style::button_style(&cc, ButtonKind::Subtle)(t, s))
        .on_press(Message::Notifications(NotificationsMsg::Open(t.id.clone())));

    // Right-side actions.
    let (read_label, mark_read) = if t.unread { ("Mark read", true) } else { ("Mark unread", false) };
    let mut right = Row::new().spacing(6).align_y(Alignment::Center);
    if busy {
        right = right.push(icons::icon("refresh", 14.0, cc.accent));
    } else {
        right = right.push(btn_sm(
            &cc,
            read_label,
            Some(Message::Notifications(NotificationsMsg::ToggleRead(t.id.clone(), mark_read))),
            ButtonKind::Secondary,
        ));
        right = right.push(btn_sm(
            &cc,
            "Unsubscribe",
            Some(Message::Notifications(NotificationsMsg::Unsubscribe(t.id.clone()))),
            ButtonKind::Ghost,
        ));
    }

    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(container(open_btn).width(Length::Fill))
        .push(right);

    // Unread threads get a thin accent bar on the left.
    if t.unread {
        container(row)
            .width(Length::Fill)
            .style(move |_t| container::Style {
                border: iced::Border { color: cc.accent, width: 0.0, radius: 0.0.into() },
                ..Default::default()
            })
            .into()
    } else {
        row.into()
    }
}

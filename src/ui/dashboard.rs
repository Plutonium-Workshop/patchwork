//! Dashboard: personalized activity feed, pinned repositories, contribution calendar,
//! recently visited repositories, trending search and a notifications summary.

use crate::app::App;
use crate::message::Message;
use crate::state::{DashboardMsg, FeedFilter, Route};
use crate::ui::common::*;
use crate::ui::style::{BadgeKind, ButtonKind};
use crate::util;
use iced::widget::{container, scrollable, text, Column, Row};
use iced::{Alignment, Color, Length};

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let d = &app.dashboard;

    let refresh = btn_icon(c, "refresh", Some("Refresh"), Some(Message::Dashboard(DashboardMsg::Refresh)), ButtonKind::Secondary);
    let filter_tabs = tabs(
        c,
        FeedFilter::ALL
            .iter()
            .map(|f| (f.label().to_string(), *f == d.feed_filter, Message::Dashboard(DashboardMsg::SetFilter(*f))))
            .collect(),
    );

    let feed = card_pad(
        c,
        Column::new()
            .spacing(10)
            .push(Row::new().spacing(8).align_y(Alignment::Center).push(h3(c, "Activity feed")).push(hfill()).push(small(c, "Public events received by your account, refreshed from the GitHub API.")))
            .push(filter_tabs)
            .push(state(c, &d.events, |events| events_feed(app, events))),
    );

    let mut side = Column::new().spacing(16).width(Length::FillPortion(2));
    side = side.push(card_pad(
        c,
        Column::new()
            .spacing(10)
            .push(h3(c, "Contribution activity"))
            .push(state(c, &d.contributions, |cal| contributions_view(app, cal))),
    ));
    side = side.push(card_pad(
        c,
        Column::new()
            .spacing(10)
            .push(h3(c, "Pinned repositories"))
            .push(state(c, &d.pinned, |pins| pinned_view(app, pins))),
    ));
    side = side.push(card_pad(
        c,
        Column::new()
            .spacing(10)
            .push(h3(c, "Recently visited"))
            .push(recent_view(app)),
    ));
    side = side.push(card_pad(
        c,
        Column::new()
            .spacing(10)
            .push(h3(c, "Trending repositories"))
            .push(state(c, &d.trending, |repos| trending_view(app, repos))),
    ));
    side = side.push(card_pad(
        c,
        Column::new().spacing(10).push(h3(c, "Notifications")).push(notifications_summary(app)),
    ));

    let body = Row::new()
        .spacing(16)
        .align_y(Alignment::Start)
        .push(Column::new().width(Length::FillPortion(3)).push(feed))
        .push(side);

    let title = if app.signed_in() {
        format!("Welcome back, {}", app.login_name())
    } else {
        "Dashboard".to_string()
    };
    page(c, &title, Some("Your GitHub home"), vec![refresh], body.into())
}

fn events_feed<'a>(app: &'a App, events: &[crate::github::types::Event]) -> El<'a> {
    let c = &app.colors;
    let filter = app.dashboard.feed_filter;
    let visible: Vec<&crate::github::types::Event> = events
        .iter()
        .filter(|e| filter.matches(e.r#type.as_deref().unwrap_or("")))
        .collect();
    if visible.is_empty() {
        return empty(c, "activity", "No activity to show", "No events match this filter. Try another filter or refresh.");
    }
    let mut col = Column::new().spacing(0).width(Length::Fill);
    for ev in visible {
        let actor = ev.actor.as_ref().map(|a| a.login.clone()).unwrap_or_else(|| "someone".into());
        let repo_full = ev.repo.as_ref().map(|r| r.name.clone());
        let when = ev.created_at.as_deref().and_then(util::parse_iso).map(|dt| util::relative_time_now(dt.timestamp())).unwrap_or_default();
        let kind = ev.r#type.clone().unwrap_or_default();
        let mut meta = Row::new().spacing(8).align_y(Alignment::Center);
        if let Some(full) = &repo_full {
            meta = meta.push(link_btn(c, full, Some(Message::Dashboard(DashboardMsg::OpenEventRepo(full.clone())))));
        }
        if !kind.is_empty() {
            meta = meta.push(small(c, kind));
        }
        if !when.is_empty() {
            meta = meta.push(small(c, when));
        }
        let row = Row::new()
            .spacing(10)
            .align_y(Alignment::Start)
            .padding([9, 0])
            .push(avatar(c, &actor, 28.0))
            .push(
                Column::new()
                    .spacing(2)
                    .width(Length::Fill)
                    .push(para(c, ev.summary()))
                    .push(meta),
            );
        let cc = *c;
        col = col.push(row).push(iced::widget::horizontal_rule(1).style(move |_t| crate::ui::style::rule_style(&cc)));
    }
    col.into()
}

fn contributions_view<'a>(app: &'a App, cal: &crate::github::types::ContributionCalendar) -> El<'a> {
    let c = &app.colors;
    let max = cal
        .weeks
        .iter()
        .flat_map(|w| w.contribution_days.iter())
        .map(|d| d.contribution_count)
        .max()
        .unwrap_or(0)
        .max(1);
    let mut weeks_row = Row::new().spacing(3);
    for week in &cal.weeks {
        let mut wcol = Column::new().spacing(3);
        for day in &week.contribution_days {
            let intensity = (day.contribution_count as f32 / max as f32).clamp(0.0, 1.0);
            let (fill, border) = if day.contribution_count == 0 {
                (c.active, c.border)
            } else {
                (Color { a: 0.25 + 0.75 * intensity, ..c.accent }, Color::TRANSPARENT)
            };
            let cell = container(iced::widget::Space::new(Length::Fixed(11.0), Length::Fixed(11.0))).style(move |_t| {
                iced::widget::container::Style {
                    background: Some(iced::Background::Color(fill)),
                    border: iced::Border { color: border, width: 1.0, radius: 2.0.into() },
                    ..iced::widget::container::Style::default()
                }
            });
            wcol = wcol.push(cell);
        }
        weeks_row = weeks_row.push(wcol);
    }
    let cc = *c;
    let grid = scrollable(weeks_row)
        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(6.0).scroller_width(6.0)))
        .style(move |_t, _s| crate::ui::style::scrollable_style(&cc))
        .width(Length::Fill);
    Column::new()
        .spacing(8)
        .push(body(c, format!("{} contributions in the last year", util::format_number(cal.total_contributions))))
        .push(grid)
        .push(small(c, "Each square is one day. Brighter squares mean more contributions."))
        .into()
}

fn pinned_view<'a>(app: &'a App, pins: &[crate::github::types::PinnedRepo]) -> El<'a> {
    let c = &app.colors;
    if pins.is_empty() {
        return empty(c, "star", "No pinned repositories", "Pin repositories on your GitHub profile to see them here.");
    }
    let mut col = Column::new().spacing(10).width(Length::Fill);
    for p in pins {
        let route = p.name_with_owner.split_once('/').map(|(o, n)| (o.to_string(), n.to_string()));
        let mut head = Row::new().spacing(8).align_y(Alignment::Center);
        if let Some((owner, name)) = route {
            head = head.push(h2_link(c, &p.name_with_owner, Route::RemoteRepo { owner, name }));
        } else {
            head = head.push(h3(c, p.name_with_owner.clone()));
        }
        if p.is_private {
            head = head.push(badge(c, "Private", BadgeKind::Neutral));
        }
        let mut meta = Row::new().spacing(10).align_y(Alignment::Center);
        if let Some(lang) = &p.primary_language {
            let dot = hex_or(lang.color.as_deref().unwrap_or(""), c.text_secondary);
            meta = meta.push(
                Row::new()
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .push(container(iced::widget::Space::new(Length::Fixed(9.0), Length::Fixed(9.0))).style(move |_t| iced::widget::container::Style {
                        background: Some(iced::Background::Color(dot)),
                        border: iced::Border { radius: 5.0.into(), ..iced::Border::default() },
                        ..iced::widget::container::Style::default()
                    }))
                    .push(small(c, lang.name.clone())),
            );
        }
        meta = meta.push(small(c, format!("★ {}", util::format_number(p.stargazer_count))));
        let mut item = Column::new().spacing(4);
        item = item.push(head);
        if let Some(desc) = &p.description {
            if !desc.trim().is_empty() {
                item = item.push(muted(c, desc.clone()));
            }
        }
        item = item.push(meta);
        col = col.push(item);
    }
    col.into()
}

/// Repo name rendered as a link-styled button that navigates to the remote repository view.
fn h2_link<'a>(c: &crate::theme::Colors, label: &str, route: Route) -> El<'a> {
    let cc = *c;
    iced::widget::button(text(label.to_string()).size(15).color(cc.accent).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT }))
        .padding(0)
        .style(move |_t, s| crate::ui::style::button_style(&cc, ButtonKind::Link)(_t, s))
        .on_press(Message::Nav(route))
        .into()
}

fn recent_view<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    if app.dashboard.recent.is_empty() {
        return empty(c, "clock", "No recent repositories", "Repositories you open on GitHub will be listed here.");
    }
    let mut col = Column::new().spacing(8).width(Length::Fill);
    for r in &app.dashboard.recent {
        let mut row = Row::new().spacing(8).align_y(Alignment::Center).width(Length::Fill);
        let mut info = Column::new().spacing(1).width(Length::Fill);
        info = info.push(link_btn(
            c,
            &r.full_name,
            Some(Message::Nav(Route::RemoteRepo { owner: r.owner.clone(), name: r.name.clone() })),
        ));
        if !r.description.trim().is_empty() {
            info = info.push(small(c, util::truncate(&r.description, 90)));
        }
        let mut meta = format!("Visited {}", util::relative_time_now(r.visited_at));
        if !r.language.is_empty() {
            meta.push_str(&format!(" · {}", r.language));
        }
        info = info.push(small(c, meta));
        row = row.push(info);
        row = row.push(icon_btn(
            c,
            "x",
            Some(Message::Dashboard(DashboardMsg::DismissRecent(r.full_name.clone()))),
            ButtonKind::Ghost,
        ));
        col = col.push(row);
    }
    col.into()
}

fn trending_view<'a>(app: &'a App, repos: &[crate::github::types::Repo]) -> El<'a> {
    let c = &app.colors;
    if repos.is_empty() {
        return empty(c, "search", "No trending repositories", "GitHub has no public trending API; Patchwork searches recently pushed repositories with many stars. Nothing matched this time.");
    }
    let mut col = Column::new().spacing(10).width(Length::Fill);
    for repo in repos.iter().take(10) {
        let mut info = Column::new().spacing(2).width(Length::Fill);
        info = info.push(link_btn(
            c,
            &repo.full_name,
            Some(Message::Nav(Route::RemoteRepo { owner: repo.owner.login.clone(), name: repo.name.clone() })),
        ));
        if let Some(desc) = &repo.description {
            if !desc.trim().is_empty() {
                info = info.push(small(c, util::truncate(desc, 110)));
            }
        }
        let mut meta = format!("★ {}", util::format_number(repo.stargazers_count));
        if let Some(lang) = &repo.language {
            meta.push_str(&format!(" · {lang}"));
        }
        meta.push_str(&format!(" · {} forks", util::format_number(repo.forks_count)));
        info = info.push(small(c, meta));
        col = col.push(info);
    }
    col.push(small(c, "Source: GitHub repository search (pushed in the last 30 days, sorted by stars).")).into()
}

fn notifications_summary<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let (text_line, kind) = match &app.notifications.list {
        crate::state::Load::Ready(list) => {
            let unread = list.iter().filter(|t| t.unread).count();
            if unread == 0 {
                ("No unread notifications.".to_string(), BadgeKind::Success)
            } else {
                (format!("{} unread notifications", util::format_number(unread as u64)), BadgeKind::Accent)
            }
        }
        crate::state::Load::Failed(_) => ("Notifications could not be loaded. Open the notifications page to retry.".to_string(), BadgeKind::Warning),
        _ => ("Open the notifications page to load your GitHub inbox.".to_string(), BadgeKind::Neutral),
    };
    Column::new()
        .spacing(8)
        .push(Row::new().spacing(8).align_y(Alignment::Center).push(badge(c, text_line, kind)))
        .push(btn_icon(c, "bell", Some("Open notifications"), Some(Message::Nav(Route::Notifications)), ButtonKind::Secondary))
        .into()
}

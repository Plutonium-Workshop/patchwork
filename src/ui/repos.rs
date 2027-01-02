//! Repository list screen: my repositories, starred, explore (search) and recently visited.

use crate::app::App;
use crate::github::types::Repo;
use crate::message::Message;
use crate::state::{CommandId, Load, RepoSort, ReposMsg, RepoTab};
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util::{format_number, parse_iso, relative_time_now};
use iced::widget::text::Wrapping;
use iced::widget::{container, row, Column, Row};
use iced::{Alignment, Length};

/// Repository management screen.
pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let signed_in = app.signed_in();

    let mut actions: Vec<El<'_>> = vec![btn_icon(
        c,
        "refresh",
        Some("Refresh"),
        signed_in.then_some(Message::Repos(ReposMsg::Refresh)),
        ButtonKind::Secondary,
    )];
    actions.push(btn_icon(
        c,
        "plus",
        Some("New repository"),
        signed_in.then_some(Message::Repos(ReposMsg::OpenCreateRepo)),
        ButtonKind::Primary,
    ));

    let tabs_row = tabs(
        c,
        RepoTab::ALL
            .iter()
            .map(|t| (t.label().to_string(), app.repos.tab == *t, Message::Repos(ReposMsg::SetTab(*t))))
            .collect(),
    );

    let body: El<'_> = match app.repos.tab {
        RepoTab::Mine => repo_panel(
            app,
            &app.repos.mine,
            "You do not have any repositories yet.",
            "Create a repository on GitHub to see it here.",
            true,
        ),
        RepoTab::Starred => repo_panel(
            app,
            &app.repos.starred,
            "No starred repositories.",
            "Star repositories on GitHub and they will appear here.",
            false,
        ),
        RepoTab::Explore => explore_panel(app),
        RepoTab::Recent => recent_panel(app),
    };

    let cc = *c;
    let titles = Column::new()
        .spacing(4)
        .width(Length::Fill)
        .push(h1(c, "Repositories"))
        .push(text("Browse your repositories, starred projects, and recent visits.".to_string()).size(13).color(c.text_secondary));
    let head = row![titles]
        .extend(actions)
        .spacing(12)
        .align_y(Alignment::End);

    let col = Column::new()
        .spacing(0)
        .push(container(head).padding(iced::Padding { top: 22.0, right: 24.0, bottom: 16.0, left: 24.0 }).width(Length::Fill))
        .push(iced::widget::horizontal_rule(1).style(move |_t| style::rule_style(&cc)))
        .push(container(tabs_row).padding(iced::Padding { top: 12.0, right: 24.0, bottom: 6.0, left: 24.0 }).width(Length::Fill))
        .push(gap(0.0, 10.0))
        .push(scroll(c, container(body).padding(iced::Padding { top: 0.0, right: 24.0, bottom: 24.0, left: 24.0 }).width(Length::Fill)))
        .width(Length::Fill)
        .height(Length::Fill);
    container(col).width(Length::Fill).height(Length::Fill).style(move |_t| style::app_bg(&cc)).into()
}

fn matches_filter(app: &App, repo: &Repo) -> bool {
    if !app.repos.org_filter.is_empty() && !repo.owner.login.eq_ignore_ascii_case(&app.repos.org_filter) {
        return false;
    }
    let q = app.repos.filter.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = format!(
        "{} {} {} {}",
        repo.full_name,
        repo.description.as_deref().unwrap_or(""),
        repo.language.as_deref().unwrap_or(""),
        repo.topics.join(" ")
    )
    .to_lowercase();
    hay.contains(&q)
}

/// Relevance score for the filter text: name hits rank highest, then topics, language,
/// owner/full name and description; stars break ties.
fn relevance_score(repo: &Repo, q: &str) -> i64 {
    if q.is_empty() {
        return 0;
    }
    let name = repo.name.to_lowercase();
    let full = repo.full_name.to_lowercase();
    let mut score = 0i64;
    if name == q {
        score += 120;
    }
    if name.starts_with(q) {
        score += 60;
    }
    if name.contains(q) {
        score += 40;
    }
    if full.contains(q) {
        score += 20;
    }
    if repo.topics.iter().any(|t| t.to_lowercase().contains(q)) {
        score += 25;
    }
    if repo.language.as_deref().map(|l| l.to_lowercase().contains(q)).unwrap_or(false) {
        score += 15;
    }
    if repo.description.as_deref().map(|d| d.to_lowercase().contains(q)).unwrap_or(false) {
        score += 10;
    }
    score
}

/// Applies the organization filter, the text filter and the selected sort order.
fn filter_and_sort<'a>(app: &App, repos: &'a [Repo]) -> Vec<&'a Repo> {
    let q = app.repos.filter.trim().to_lowercase();
    let mut shown: Vec<&Repo> = repos.iter().filter(|r| matches_filter(app, r)).collect();
    let sort = app.repos.sort;
    shown.sort_by(|a, b| {
        match sort {
            RepoSort::Relevance => {
                let sa = relevance_score(a, &q);
                let sb = relevance_score(b, &q);
                sb.cmp(&sa)
                    .then_with(|| b.stargazers_count.cmp(&a.stargazers_count))
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
            }
            RepoSort::RecentlyUpdated => b.updated_at.cmp(&a.updated_at).then_with(|| b.stargazers_count.cmp(&a.stargazers_count)),
            RepoSort::MostStars => b.stargazers_count.cmp(&a.stargazers_count).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            RepoSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
        .then_with(|| a.full_name.cmp(&b.full_name))
    });
    shown
}

fn repo_panel<'a>(app: &'a App, load: &'a Load<Vec<Repo>>, empty_title: &str, empty_detail: &str, allow_clone: bool) -> El<'a> {
    let c = &app.colors;
    let filter = input(c, "Filter by name, description or language…", &app.repos.filter, |v| {
        Message::Repos(ReposMsg::Filter(v))
    });

    // Organization options come from the repositories that are actually loaded.
    let mut orgs: Vec<String> = Vec::new();
    if let Load::Ready(repos) = load {
        for r in repos {
            if !r.owner.login.is_empty() && !orgs.iter().any(|o| o.eq_ignore_ascii_case(&r.owner.login)) {
                orgs.push(r.owner.login.clone());
            }
        }
    }
    orgs.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    orgs.insert(0, "All organizations".to_string());
    let org_selected = if app.repos.org_filter.is_empty() { "All organizations".to_string() } else { app.repos.org_filter.clone() };
    let org_pick = pick(c, orgs, Some(org_selected), "Organization", |v| Message::Repos(ReposMsg::SetOrgFilter(v)));

    let sort_labels: Vec<String> = RepoSort::ALL.iter().map(|s| s.label().to_string()).collect();
    let sort_selected = app.repos.sort.label().to_string();
    let sort_pick = pick(c, sort_labels, Some(sort_selected), "Sort", |v| {
        let sort = RepoSort::ALL
            .iter()
            .copied()
            .find(|s| s.label() == v)
            .unwrap_or(RepoSort::Relevance);
        Message::Repos(ReposMsg::SetSort(sort))
    });

    let controls = row![container(filter).width(Length::Fill), org_pick, sort_pick]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    let list: El<'a> = match load {
        Load::Idle | Load::Loading => loading(c, "Loading repositories…"),
        Load::Failed(e) => error_box(c, e, Some(Message::Repos(ReposMsg::Refresh))),
        Load::Ready(repos) => {
            let shown: Vec<&Repo> = filter_and_sort(app, repos);
            if repos.is_empty() {
                Column::new()
                    .spacing(10)
                    .align_x(Alignment::Center)
                    .push(empty(c, "fa-folder-tree", empty_title, empty_detail))
                    .push(btn(c, "New repository", Some(Message::Repos(ReposMsg::OpenCreateRepo)), ButtonKind::Primary))
                    .into()
            } else if shown.is_empty() {
                empty(
                    c,
                    "filter",
                    "No repositories match the filter.",
                    "Change the filter text, pick another organization or reset the sort to see more repositories.",
                )
            } else {
                let mut col = Column::new().spacing(10).width(Length::Fill);
                for repo in shown {
                    col = col.push(repo_card(app, repo, allow_clone));
                }
                col.into()
            }
        }
    };
    Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(controls)
        .push(list)
        .into()
}

fn explore_panel(app: &App) -> El<'_> {
    let c = &app.colors;
    if !app.signed_in() {
        return empty(
            c,
            "globe",
            "Sign in to explore GitHub",
            "Repository search uses the GitHub Search API and needs a signed-in account.",
        );
    }
    let search_box = row![
        container(input_submit(
            c,
            "Search repositories (for example: language:rust stars:>100)",
            &app.repos.explore_query,
            |v| Message::Repos(ReposMsg::ExploreQuery(v)),
            Some(Message::Repos(ReposMsg::ExploreSearch)),
        ))
        .width(Length::Fill),
        btn_icon(c, "search", Some("Search"), Some(Message::Repos(ReposMsg::ExploreSearch)), ButtonKind::Primary),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let list: El<'_> = state(c, &app.repos.explore, |repos| {
        if repos.is_empty() {
            return empty(c, "search", "No repositories found.", "Try a broader search query.");
        }
        let mut col = Column::new().spacing(10).width(Length::Fill);
        for repo in repos {
            col = col.push(repo_card(app, repo, true));
        }
        col.into()
    });
    Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(muted(
            c,
            "Leave the query empty and press Search to list widely starred repositories that were pushed recently.",
        ))
        .push(search_box)
        .push(list)
        .into()
}

fn recent_panel(app: &App) -> El<'_> {
    let c = &app.colors;
    if app.recent_repos.is_empty() {
        return empty(
            c,
            "clock",
            "No recently visited repositories.",
            "Repositories you open in Patchwork are listed here for quick access.",
        );
    }
    let mut col = Column::new().spacing(10).width(Length::Fill);
    for recent in &app.recent_repos {
        let open = Message::Repos(ReposMsg::OpenRepo {
            owner: recent.owner.clone(),
            name: recent.name.clone(),
        });
        let mut top = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("fa-users", 16.0, c.accent))
            .push(h3(c, recent.full_name.clone()))
            .push(badge(
                c,
                if recent.is_private { "Private" } else { "Public" },
                if recent.is_private { BadgeKind::Warning } else { BadgeKind::Neutral },
            ))
            .push(hfill())
            .push(btn_sm(c, "Open", Some(open), ButtonKind::Primary))
            .push(btn_sm(
                c,
                "Remove",
                Some(Message::Repos(ReposMsg::RecentRemove(recent.full_name.clone()))),
                ButtonKind::Ghost,
            ));
        let mut card_col = Column::new().spacing(8).push(top);
        if !recent.description.is_empty() {
            card_col = card_col.push(
                text(recent.description.clone())
                    .size(13)
                    .color(c.text_secondary)
                    .wrapping(Wrapping::Word),
            );
        }
        let mut meta = Row::new().spacing(14).align_y(Alignment::Center);
        if !recent.language.is_empty() {
            meta = meta.push(small(c, recent.language.clone()));
        }
        meta = meta.push(small(c, format!("{} stars", format_number(recent.stars))));
        meta = meta.push(small(c, format!("Visited {}", relative_time_now(recent.visited_at))));
        card_col = card_col.push(meta);
        col = col.push(card_pad(c, card_col));
    }
    col.into()
}

fn updated_label(repo: &Repo) -> Option<String> {
    let ts = repo
        .pushed_at
        .as_deref()
        .or(repo.updated_at.as_deref())
        .and_then(parse_iso)?;
    Some(format!("Updated {}", relative_time_now(ts.timestamp())))
}

fn repo_card<'a>(app: &'a App, repo: &Repo, allow_clone: bool) -> El<'a> {
    let c = &app.colors;
    let owner = repo.owner_login().to_string();
    let name = repo.repo_name().to_string();
    let open = Message::Repos(ReposMsg::OpenRepo { owner, name: name.clone() });
    let html_url = repo.html_url.clone();

    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(repo_owner_mark(app, &repo.owner, 16.0, c.accent))
        .push(h3(c, repo.full_name.clone()))
        .push(badge(
            c,
            if repo.private { "Private" } else { "Public" },
            if repo.private { BadgeKind::Warning } else { BadgeKind::Neutral },
        ));
    if repo.archived {
        top = top.push(badge(c, "Archived", BadgeKind::Warning));
    }
    if repo.fork {
        top = top.push(badge(c, "Fork", BadgeKind::Neutral));
    }
    if repo.disabled {
        top = top.push(badge(c, "Disabled", BadgeKind::Danger));
    }
    top = top.push(hfill());
    top = top.push(btn_sm(c, "Open", Some(open), ButtonKind::Primary));
    if allow_clone {
        let clone_url = format!("{}.git", repo.html_url.trim_end_matches('/'));
        top = top.push(btn_sm(
            c,
            "Clone…",
            Some(Message::Repos(ReposMsg::CloneRepo { url: clone_url.clone(), name: name.clone() })),
            ButtonKind::Secondary,
        ));
        top = top.push(icon_btn(
            c,
            "copy",
            Some(Message::Command(CommandId::CopyText("clone URL".into(), clone_url))),
            ButtonKind::Ghost,
        ));
    }
    top = top.push(btn_sm(c, "Browser", Some(Message::OpenUrl(html_url)), ButtonKind::Ghost));

    let mut col = Column::new().spacing(8).push(top);
    let desc = repo.description_text();
    if !desc.is_empty() {
        col = col.push(text(desc.to_string()).size(13).color(c.text_secondary).wrapping(Wrapping::Word));
    }

    let mut meta = Row::new().spacing(14).align_y(Alignment::Center);
    if let Some(lang) = repo.language.as_deref().filter(|l| !l.trim().is_empty()) {
        meta = meta.push(small(c, lang.to_string()));
    }
    meta = meta
        .push(small(c, format!("{} stars", format_number(repo.stargazers_count))))
        .push(small(c, format!("{} forks", format_number(repo.forks_count))))
        .push(small(c, format!("{} open issues", format_number(repo.open_issues_count))));
    if let Some(updated) = updated_label(repo) {
        meta = meta.push(small(c, updated));
    }
    col = col.push(meta);

    if !repo.topics.is_empty() {
        let mut chips = Row::new().spacing(6).align_y(Alignment::Center);
        for topic in repo.topics.iter().take(8) {
            chips = chips.push(badge(c, topic.clone(), BadgeKind::Accent));
        }
        col = col.push(chips);
    }

    card_pad(c, col)
}

//! Global GitHub search: repositories, code, issues and pull requests, users and commits.

use crate::app::App;
use crate::github::types::{Commit, CodeSearchItem, Issue, Repo, User};
use crate::message::Message;
use crate::state::{Load, SearchKind, SearchMsg, SearchResults};
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, Column, Row};
use iced::{Alignment, Length};

fn rel(iso: &Option<String>) -> String {
    iso.as_deref()
        .and_then(crate::util::parse_iso)
        .map(|dt| crate::util::relative_time_now(dt.timestamp()))
        .unwrap_or_default()
}

fn rel_str(iso: &str) -> String {
    crate::util::parse_iso(iso).map(|dt| crate::util::relative_time_now(dt.timestamp())).unwrap_or_default()
}

fn row_btn<'a>(c: &Colors, content: El<'a>, msg: Message) -> El<'a> {
    let cc = *c;
    button(content)
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |t, s| style::button_style(&cc, ButtonKind::Subtle)(t, s))
        .on_press(msg)
        .into()
}

fn icon_btn_inline<'a>(c: &Colors, icon_name: &str, msg: Message, kind: ButtonKind) -> El<'a> {
    let cc = *c;
    let fg = match kind {
        ButtonKind::Primary => cc.text_on_accent,
        ButtonKind::Link => cc.accent,
        ButtonKind::Subtle => cc.text_muted,
        _ => cc.text,
    };
    button(icons::icon(icon_name, 14.0, fg))
        .padding(6)
        .style(move |t, s| style::button_style(&cc, kind)(t, s))
        .on_press(msg)
        .into()
}

pub fn view(app: &App) -> El<'_> {
    let c = app.colors;
    let s = &app.search;

    let mut actions: Vec<El<'_>> = Vec::new();
    if let Some(q) = s.results.ready().and_then(|_| Some(s.loaded_query.clone())).filter(|q| !q.is_empty()) {
        actions.push(btn_sm(
            &c,
            "Search on GitHub",
            Some(Message::Search(SearchMsg::OpenInBrowser(format!(
                "https://github.com/search?q={}&type={}",
                url_encode(&q),
                kind_slug(s.kind)
            )))),
            ButtonKind::Secondary,
        ));
    }

    // Search bar.
    let search_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(
            container(input_submit(
                &c,
                "Search GitHub (repositories, code, issues, users, commits)",
                &s.query,
                |q| Message::Search(SearchMsg::Query(q)),
                Some(Message::Search(SearchMsg::Submit)),
            ))
            .width(Length::Fill),
        )
        .push(btn_icon(&c, "search", Some("Search"), Some(Message::Search(SearchMsg::Submit)), ButtonKind::Primary));

    // Kind chips.
    let mut kinds = Row::new().spacing(6).align_y(Alignment::Center);
    for k in SearchKind::ALL {
        let active = s.kind == k;
        let cc = c;
        kinds = kinds.push(
            button(text(k.label().to_string()).size(12.5).color(if active { c.accent } else { c.text_secondary }))
                .padding([5, 12])
                .style(move |t, st| style::pill_button(&cc, active)(t, st))
                .on_press(Message::Search(SearchMsg::SetKind(k))),
        );
    }

    let mut col = Column::new().spacing(14).width(Length::Fill);
    col = col.push(
        card_pad(
            &c,
            Column::new()
                .spacing(10)
                .push(search_row)
                .push(kinds)
                .push(small(
                    &c,
                    match s.kind {
                        SearchKind::Repositories => "Search repositories by name, description, topic or language (for example: language:rust stars:>100).",
                        SearchKind::Code => "Search code across repositories you can access. Code search needs a signed-in GitHub account.",
                        SearchKind::Issues => "Search issues and pull requests with GitHub search qualifiers (for example: is:open is:issue label:bug).",
                        SearchKind::Users => "Search users and organizations by name or login.",
                        SearchKind::Commits => "Search commits by message, author or hash across GitHub.",
                    },
                )),
        ),
    );

    let body: El<'_> = match &s.results {
        Load::Idle => {
            if s.query.trim().is_empty() {
                empty(&c, "search", "Search GitHub", "Enter a query above, choose a category and press Enter. Results come straight from the GitHub Search API.")
            } else {
                empty(&c, "search", "Ready to search", "Press Enter or click Search to run this query on GitHub.")
            }
        }
        Load::Loading => loading(&c, "Searching GitHub…"),
        Load::Failed(e) => error_box(&c, e.as_str(), Some(Message::Search(SearchMsg::Submit))),
        Load::Ready(results) => results_view(&c, app, results),
    };
    col = col.push(body);

    page(&c, "Search", Some("Global GitHub search"), actions, col.into())
}

fn kind_slug(kind: SearchKind) -> &'static str {
    match kind {
        SearchKind::Repositories => "repositories",
        SearchKind::Code => "code",
        SearchKind::Issues => "issues",
        SearchKind::Users => "users",
        SearchKind::Commits => "commits",
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn results_len(results: &SearchResults) -> u64 {
    (match results {
        SearchResults::Repos(v) => v.len(),
        SearchResults::Code(v) => v.len(),
        SearchResults::Issues(v) => v.len(),
        SearchResults::Users(v) => v.len(),
        SearchResults::Commits(v) => v.len(),
    }) as u64
}

fn results_view<'a>(c: &Colors, app: &'a App, results: &SearchResults) -> El<'a> {
    let s = &app.search;
    let loaded = results_len(results);
    let total = s.total.max(loaded);

    let mut col = Column::new().spacing(8).width(Length::Fill);

    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h3(c, format!("{} results for \"{}\"", crate::util::format_number(total), s.loaded_query)))
        .push(small(c, format!("showing {}", crate::util::format_number(loaded))))
        .push(hfill());
    col = col.push(head);

    let rows: El<'a> = match results {
        SearchResults::Repos(repos) => {
            if repos.is_empty() {
                empty(c, "fa-folder-tree", "No repositories found", "Try a different query or remove qualifiers.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for r in repos {
                    list = list.push(repo_row(c, app, r));
                }
                list.into()
            }
        }
        SearchResults::Code(items) => {
            if items.is_empty() {
                empty(c, "code", "No code matches", "Try a different query. Code search only covers repositories you can access.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for it in items {
                    list = list.push(code_row(c, it));
                }
                list.into()
            }
        }
        SearchResults::Issues(items) => {
            if items.is_empty() {
                empty(c, "issue", "No issues or pull requests found", "Try a different query or qualifiers such as is:open, is:pr or repo:owner/name.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for it in items {
                    list = list.push(issue_row(c, it));
                }
                list.into()
            }
        }
        SearchResults::Users(users) => {
            if users.is_empty() {
                empty(c, "user", "No users found", "Try a different name or login.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for u in users {
                    list = list.push(user_row(c, u));
                }
                list.into()
            }
        }
        SearchResults::Commits(commits) => {
            if commits.is_empty() {
                empty(c, "commit", "No commits found", "Try a different message, author or repository qualifier.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for cm in commits {
                    list = list.push(commit_row(c, cm));
                }
                list.into()
            }
        }
    };
    col = col.push(rows);

    if loaded < total {
        col = col.push(
            container(btn(
                c,
                &format!("Load more ({} of {} loaded)", crate::util::format_number(loaded), crate::util::format_number(total)),
                Some(Message::Search(SearchMsg::LoadMore)),
                ButtonKind::Secondary,
            ))
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .padding([6, 0]),
        );
    }
    col.into()
}

fn repo_row<'a>(c: &Colors, app: &'a App, r: &Repo) -> El<'a> {
    // Show the repository owner's avatar when available, otherwise the Font Awesome users icon,
    // both at the same 15 px size as the old repository icon.
    let mut title = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(repo_owner_mark(app, &r.owner, 15.0, c.text_secondary))
        .push(h3(c, r.full_name.as_str()));
    if r.private {
        title = title.push(badge(c, "Private", BadgeKind::Neutral));
    }
    if r.archived {
        title = title.push(badge(c, "Archived", BadgeKind::Warning));
    }
    if r.fork {
        title = title.push(badge(c, "Fork", BadgeKind::Neutral));
    }

    let mut sub_parts: Vec<String> = Vec::new();
    if let Some(lang) = r.language.as_deref().filter(|l| !l.is_empty()) {
        sub_parts.push(lang.to_string());
    }
    sub_parts.push(format!("★ {}", crate::util::format_number(r.stargazers_count)));
    sub_parts.push(format!("{} forks", crate::util::format_number(r.forks_count)));
    let pushed = rel(&r.pushed_at);
    if !pushed.is_empty() {
        sub_parts.push(format!("updated {pushed}"));
    }

    let mut left = Column::new().spacing(3).width(Length::Fill).push(title).push(small(c, sub_parts.join(" · ")));
    if let Some(d) = r.description.as_deref().filter(|d| !d.trim().is_empty()) {
        left = left.push(text(crate::util::truncate(d, 180).to_string()).size(12.5).color(c.text_secondary));
    }

    let (msg, has_repo) = match r.full_name.split_once('/') {
        Some((owner, name)) if !owner.is_empty() && !name.is_empty() => (Message::Search(SearchMsg::OpenRepo(owner.to_string(), name.to_string())), true),
        _ => (Message::Search(SearchMsg::OpenInBrowser(r.html_url.clone())), false),
    };

    let inner = Row::new().spacing(8).align_y(Alignment::Center).push(left).push(icons::icon("chevron-right", 14.0, c.text_muted)).into();
    if has_repo {
        let open_browser = icon_btn_inline(c, "external", Message::Search(SearchMsg::OpenInBrowser(r.html_url.clone())), ButtonKind::Subtle);
        Row::new().spacing(4).align_y(Alignment::Center).push(row_btn(c, inner, msg)).push(open_browser).into()
    } else {
        row_btn(c, inner, msg)
    }
}

fn code_row<'a>(c: &Colors, it: &CodeSearchItem) -> El<'a> {
    let repo_full = it.repository.as_ref().map(|r| r.full_name.clone()).filter(|f| !f.is_empty()).unwrap_or_default();
    let mut head = Row::new().spacing(8).align_y(Alignment::Center).push(icons::icon("code", 15.0, c.text_secondary)).push(h3(c, it.name.as_str()));
    if !repo_full.is_empty() {
        head = head.push(badge(c, repo_full.as_str(), BadgeKind::Accent));
    }
    head = head.push(small(c, it.path.as_str()));

    let mut col = Column::new().spacing(4).width(Length::Fill).push(head);
    if let Some(matches) = &it.text_matches {
        for m in matches.iter().take(3) {
            let frag = m.fragment.trim();
            if frag.is_empty() {
                continue;
            }
            let shown: String = frag.chars().take(240).collect();
            let cc = *c;
            col = col.push(
                container(text(shown).size(11.5).color(c.text).font(MONO))
                    .width(Length::Fill)
                    .padding([4, 8])
                    .style(move |_t| container::Style {
                        background: Some(iced::Background::Color(cc.input_bg)),
                        border: iced::Border { color: cc.border, width: 1.0, radius: 4.0.into() },
                        ..Default::default()
                    }),
            );
        }
    }
    let line = Row::new().spacing(8).align_y(Alignment::Center).push(col).push(icons::icon("external", 13.0, c.text_muted));
    row_btn(c, line.into(), Message::Search(SearchMsg::OpenInBrowser(it.html_url.clone())))
}

fn issue_row<'a>(c: &Colors, it: &Issue) -> El<'a> {
    let is_pr = it.is_pr();
    let state_str = if is_pr && it.pull_request.as_ref().and_then(|p| p.get("merged_at")).map(|m| !m.is_null()).unwrap_or(false) {
        "merged".to_string()
    } else {
        it.state.clone()
    };
    let repo = it.repo_full_name().unwrap_or_default();
    let mut title_row = Row::new().spacing(8).align_y(Alignment::Center)
        .push(icons::icon(if is_pr { "pr" } else { "issue" }, 15.0, badge_fg(c, state_kind(&state_str))))
        .push(h3(c, it.title.as_str()))
        .push(badge(c, state_str.as_str(), state_kind(&state_str)));
    if it.draft == Some(true) {
        title_row = title_row.push(badge(c, "draft", BadgeKind::Neutral));
    }
    if let Some(p) = &it.pull_request {
        let _ = p;
    }

    let mut sub_parts: Vec<String> = Vec::new();
    if !repo.is_empty() {
        sub_parts.push(format!("{repo}#{}", it.number));
    }
    if let Some(u) = it.user.as_ref() {
        sub_parts.push(format!("by {}", u.login));
    }
    sub_parts.push(format!("{} comments", crate::util::format_number(it.comments)));
    let updated = rel(&it.updated_at);
    if !updated.is_empty() {
        sub_parts.push(format!("updated {updated}"));
    }

    let left = Column::new().spacing(3).width(Length::Fill).push(title_row).push(small(c, sub_parts.join(" · ")));
    let inner: El<'a> = Row::new().spacing(8).align_y(Alignment::Center).push(left).push(icons::icon("chevron-right", 14.0, c.text_muted)).into();

    let msg = match (it.repo_full_name().and_then(|f| f.split_once('/').map(|(o, r)| (o.to_string(), r.to_string()))), it.number) {
        (Some((owner, r)), number) if number > 0 => Message::Search(SearchMsg::OpenIssue { owner, repo: r, number }),
        _ => Message::Search(SearchMsg::OpenInBrowser(it.html_url.clone())),
    };
    let open_browser = icon_btn_inline(c, "external", Message::Search(SearchMsg::OpenInBrowser(it.html_url.clone())), ButtonKind::Subtle);
    Row::new().spacing(4).align_y(Alignment::Center).push(row_btn(c, inner, msg)).push(open_browser).into()
}

fn user_row<'a>(c: &Colors, u: &User) -> El<'a> {
    let kind_badge_kind = match u.r#type.as_deref() {
        Some("Organization") => BadgeKind::Purple,
        Some("Bot") => BadgeKind::Neutral,
        _ => BadgeKind::Accent,
    };
    let name = u.display_name().to_string();
    let mut title = Row::new().spacing(8).align_y(Alignment::Center).push(h3(c, name.as_str()));
    if u.login != name {
        title = title.push(small(c, format!("@{}", u.login)));
    }
    if let Some(t) = u.r#type.as_deref() {
        title = title.push(badge(c, t, kind_badge_kind));
    }

    let mut sub_parts: Vec<String> = Vec::new();
    if let Some(f) = u.followers {
        sub_parts.push(format!("{} followers", crate::util::format_number(f)));
    }
    if let Some(r) = u.public_repos {
        sub_parts.push(format!("{} repositories", crate::util::format_number(r)));
    }
    if let Some(loc) = u.location.as_deref().filter(|l| !l.is_empty()) {
        sub_parts.push(loc.to_string());
    }

    let mut col = Column::new().spacing(3).width(Length::Fill).push(title);
    if let Some(bio) = u.bio.as_deref().filter(|b| !b.trim().is_empty()) {
        col = col.push(text(crate::util::truncate(bio, 160).to_string()).size(12.5).color(c.text_secondary));
    }
    if !sub_parts.is_empty() {
        col = col.push(small(c, sub_parts.join(" · ")));
    }

    let line = Row::new().spacing(10).align_y(Alignment::Center).push(avatar(c, u.login.as_str(), 32.0)).push(col).push(icons::icon("chevron-right", 14.0, c.text_muted));
    let open_browser = icon_btn_inline(c, "external", Message::Search(SearchMsg::OpenInBrowser(u.html_url.clone())), ButtonKind::Subtle);
    Row::new().spacing(4).align_y(Alignment::Center)
        .push(row_btn(c, line.into(), Message::Search(SearchMsg::OpenUser(u.login.clone()))))
        .push(open_browser)
        .into()
}

fn commit_owner_repo(html_url: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = html_url.split('/').collect();
    if parts.len() >= 5 && parts[2].eq_ignore_ascii_case("github.com") && !parts[3].is_empty() && !parts[4].is_empty() && parts.iter().any(|p| *p == "commit") {
        Some((parts[3].to_string(), parts[4].to_string()))
    } else {
        None
    }
}

fn commit_row<'a>(c: &Colors, cm: &Commit) -> El<'a> {
    let short: String = cm.sha.chars().take(7).collect();
    let author = cm.commit.author.name.clone();
    let when = rel_str(&cm.commit.author.date);
    let mut sub_parts: Vec<String> = vec![format!("{short} · {author}")];
    if !when.is_empty() {
        sub_parts.push(when);
    }
    let mut title_row = Row::new().spacing(8).align_y(Alignment::Center)
        .push(icons::icon("commit", 15.0, c.text_secondary))
        .push(h3(c, cm.summary()))
        .push(mono(c, short.as_str(), 11.5));
    if let Some(repo) = commit_owner_repo(&cm.html_url) {
        title_row = title_row.push(badge(c, format!("{}/{}", repo.0, repo.1), BadgeKind::Accent));
    }
    let col = Column::new().spacing(3).width(Length::Fill).push(title_row).push(small(c, sub_parts.join(" · ")));
    let inner: El<'a> = Row::new().spacing(8).align_y(Alignment::Center).push(col).push(icons::icon("chevron-right", 14.0, c.text_muted)).into();

    let msg = match (commit_owner_repo(&cm.html_url), cm.sha.is_empty()) {
        (Some((owner, repo)), false) => Message::Search(SearchMsg::OpenCommit { owner, repo, sha: cm.sha.clone() }),
        _ => Message::Search(SearchMsg::OpenInBrowser(cm.html_url.clone())),
    };
    let open_browser = icon_btn_inline(c, "external", Message::Search(SearchMsg::OpenInBrowser(cm.html_url.clone())), ButtonKind::Subtle);
    Row::new().spacing(4).align_y(Alignment::Center).push(row_btn(c, inner, msg)).push(open_browser).into()
}

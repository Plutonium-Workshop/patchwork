//! Social screens: gists, organizations and user profiles.

use crate::app::App;
use crate::github::types::{ContributionCalendar, Gist, PinnedRepo, Repo, Team, User};
use crate::message::Message;
use crate::state::{ProfileData, ProfileTab, Route, SocialMsg};
use crate::theme::Colors;
use crate::ui::common::{self, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util;
use iced::widget::{button, container, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

pub fn view(app: &App) -> El<'_> {
    match &app.route {
        Route::Gists => gists(app),
        Route::Organizations => orgs(app),
        Route::Profile { login } => profile(app, login),
        _ => common::empty(
            &app.colors,
            "user",
            "Social",
            "Open Gists, Organizations or a user profile from the command palette.",
        ),
    }
}

// ---------- Shared helpers ----------

fn rel_iso(iso: Option<&str>) -> String {
    iso.and_then(util::parse_iso).map(|d| util::relative_time_now(d.timestamp())).unwrap_or_default()
}

fn row_button<'a>(c: &Colors, content: impl Into<El<'a>>, on_press: Option<Message>) -> El<'a> {
    button(content)
        .width(Length::Fill)
        .padding(10)
        .style(style::button_style(c, ButtonKind::Subtle))
        .on_press_maybe(on_press)
        .into()
}

fn code_panel<'a>(c: &Colors, content: String) -> El<'a> {
    let cc = *c;
    container(
        text(content)
            .size(12.5)
            .color(c.text)
            .font(common::MONO)
            .wrapping(iced::widget::text::Wrapping::Word),
    )
    .width(Length::Fill)
    .padding(12)
    .style(move |_t| container::Style {
        background: Some(Background::Color(cc.input_bg)),
        border: Border { color: cc.border, width: 1.0, radius: 7.0.into() },
        ..container::Style::default()
    })
    .into()
}

fn repo_line<'a>(c: &Colors, r: &Repo, on_press: Option<Message>) -> El<'a> {
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text(r.name.clone()).size(13.5).color(c.text).font(SEMI))
        .push(common::badge(
            c,
            if r.private { "Private" } else { "Public" },
            if r.private { BadgeKind::Warning } else { BadgeKind::Neutral },
        ));
    if r.fork {
        top = top.push(common::badge(c, "Fork", BadgeKind::Neutral));
    }
    if r.archived {
        top = top.push(common::badge(c, "Archived", BadgeKind::Warning));
    }
    if r.disabled {
        top = top.push(common::badge(c, "Disabled", BadgeKind::Danger));
    }
    top = top.push(common::hfill());
    if let Some(lang) = r.language.as_deref().filter(|l| !l.is_empty()) {
        top = top.push(common::small(c, lang.to_string()));
    }
    top = top.push(common::small(c, format!("★ {}", util::format_number(r.stargazers_count))));
    top = top.push(common::small(c, format!("Forks {}", util::format_number(r.forks_count))));

    let mut col = Column::new().spacing(4).width(Length::Fill).push(top);
    let desc = r.description_text();
    if !desc.is_empty() {
        col = col.push(common::muted(c, desc.to_string()));
    }
    let mut bottom = Row::new().spacing(10).align_y(Alignment::Center);
    let full = if r.full_name.is_empty() { format!("{}/{}", r.owner_login(), r.repo_name()) } else { r.full_name.clone() };
    bottom = bottom.push(common::small(c, full));
    if r.open_issues_count > 0 {
        bottom = bottom.push(common::small(c, format!("{} open issues", util::format_number(r.open_issues_count))));
    }
    let upd = rel_iso(r.pushed_at.as_deref().or(r.updated_at.as_deref()));
    if !upd.is_empty() {
        bottom = bottom.push(common::small(c, format!("Updated {upd}")));
    }
    col = col.push(bottom);
    row_button(c, col, on_press)
}

fn user_line<'a>(app: &'a App, u: &User, on_press: Option<Message>) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(2).width(Length::Fill)
        .push(text(u.display_name().to_string()).size(13).color(c.text).font(SEMI));
    let mut sub = format!("@{}", u.login);
    if let Some(bio) = u.bio.as_deref().filter(|b| !b.trim().is_empty()) {
        let short = util::truncate(&bio.replace('\n', " "), 90);
        sub.push_str(" · ");
        sub.push_str(util::first_line(&short));
    }
    col = col.push(common::small(c, sub));
    let mut row = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(common::avatar_img(app, &u.avatar_url, &u.login, 30.0))
        .push(col);
    if let Some(loc) = u.location.as_deref().filter(|s| !s.trim().is_empty()) {
        row = row.push(common::small(c, loc.to_string()));
    }
    row_button(c, row, on_press)
}

fn repo_nav_message(r: &Repo) -> Option<Message> {
    let owner = r.owner_login().to_string();
    let name = r.repo_name().to_string();
    if owner.is_empty() || name.is_empty() {
        if r.html_url.is_empty() { None } else { Some(Message::OpenUrl(r.html_url.clone())) }
    } else {
        Some(Message::Nav(Route::RemoteRepo { owner, name }))
    }
}

// =====================================================================
// Gists
// =====================================================================

fn gists(app: &App) -> El<'_> {
    let c = &app.colors;
    let actions = vec![
        common::tip(
            c,
            common::icon_btn(c, "refresh", Some(Message::Social(SocialMsg::LoadGists)), ButtonKind::Ghost),
            "Refresh gists",
        ),
        common::btn_icon_sm(c, "plus", "New gist", Some(Message::Social(SocialMsg::NewGist)), ButtonKind::Primary),
    ];
    let body = if app.social.gists.selected.is_some() { gist_detail(app) } else { gist_list(app) };
    common::page(c, "Gists", Some("Code snippets, notes and small files hosted on GitHub"), actions, body)
}

fn gist_list(app: &App) -> El<'_> {
    let c = &app.colors;
    common::state(c, &app.social.gists.list, |list| {
        if list.is_empty() {
            return common::empty(
                c,
                "file",
                "No gists yet",
                "Create a gist to share a code snippet, a set of notes or a small file. Your gists from GitHub appear here.",
            );
        }
        let mut col = Column::new().spacing(10).width(Length::Fill);
        for g in list {
            col = col.push(gist_card(c, g));
        }
        col.into()
    })
}

fn gist_card<'a>(c: &Colors, g: &Gist) -> El<'a> {
    let mut names: Vec<&str> = g.files.keys().map(|s| s.as_str()).collect();
    names.sort();
    let title = g
        .description
        .clone()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| match names.first() {
            Some(n) => format!("Untitled gist · {n}"),
            None => "Untitled gist".into(),
        });
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text(title).size(13.5).color(c.text).font(SEMI))
        .push(common::badge(
            c,
            if g.public { "Public" } else { "Secret" },
            if g.public { BadgeKind::Accent } else { BadgeKind::Neutral },
        ));
    if g.starred == Some(true) {
        top = top.push(common::badge(c, "Starred", BadgeKind::Warning));
    }
    top = top.push(common::hfill());
    if g.comments > 0 {
        top = top.push(common::small(c, format!("{} comments", g.comments)));
    }
    let upd = rel_iso(g.updated_at.as_deref());
    if !upd.is_empty() {
        top = top.push(common::small(c, format!("Updated {upd}")));
    }
    let files_line = if names.is_empty() {
        "No files".to_string()
    } else {
        let shown: Vec<&str> = names.iter().take(4).copied().collect();
        let mut s = shown.join(", ");
        if names.len() > 4 {
            s.push_str(&format!(" +{} more", names.len() - 4));
        }
        format!("{}: {s}", util::pluralize(names.len(), "file", "files"))
    };
    let mut bottom = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::mono(c, g.id.clone(), 11.5));
    if let Some(o) = &g.owner {
        bottom = bottom.push(common::small(c, format!("by {}", o.login)));
    }
    let col = Column::new()
        .spacing(5)
        .width(Length::Fill)
        .push(top)
        .push(common::muted(c, files_line))
        .push(bottom);
    row_button(c, col, Some(Message::Social(SocialMsg::OpenGist(g.id.clone()))))
}

fn gist_detail(app: &App) -> El<'_> {
    let c = &app.colors;
    let gs = &app.social.gists;
    let starred = gs.starred.unwrap_or(false);

    let mut bar = Row::new().spacing(8).align_y(Alignment::Center);
    bar = bar.push(common::btn_icon(
        c,
        "chevron-left",
        Some("All gists"),
        Some(Message::Social(SocialMsg::CloseGist)),
        ButtonKind::Ghost,
    ));
    if let Some(id) = &gs.selected {
        bar = bar.push(common::mono(c, id.clone(), 12.0));
    }
    bar = bar.push(common::hfill());
    if let Some(g) = gs.detail.ready() {
        bar = bar.push(common::btn_icon(
            c,
            "star",
            Some(if starred { "Unstar" } else { "Star" }),
            Some(Message::Social(SocialMsg::ToggleGistStar)),
            if starred { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
        bar = bar.push(common::btn_icon(
            c,
            "edit",
            Some("Edit"),
            Some(Message::Social(SocialMsg::EditGist)),
            ButtonKind::Secondary,
        ));
        bar = bar.push(common::btn_icon(
            c,
            "external",
            Some("Open on GitHub"),
            Some(Message::Social(SocialMsg::OpenInBrowser(g.html_url.clone()))),
            ButtonKind::Secondary,
        ));
        bar = bar.push(common::btn_icon(
            c,
            "trash",
            Some("Delete"),
            Some(Message::Social(SocialMsg::DeleteGist)),
            ButtonKind::Danger,
        ));
    }

    let mut col = Column::new().spacing(14).width(Length::Fill).push(bar);
    col = col.push(common::state(c, &gs.detail, |g| gist_body(c, g)));
    col = col.push(comments_panel(app));
    col.into()
}

fn gist_body<'a>(c: &Colors, g: &Gist) -> El<'a> {
    let mut col = Column::new().spacing(12).width(Length::Fill);
    let desc = g
        .description
        .clone()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| "Untitled gist".into());
    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::h2(c, desc))
        .push(common::badge(
            c,
            if g.public { "Public" } else { "Secret" },
            if g.public { BadgeKind::Accent } else { BadgeKind::Neutral },
        ));
    col = col.push(head);

    let mut meta = Row::new().spacing(12).align_y(Alignment::Center);
    if let Some(o) = &g.owner {
        meta = meta.push(common::small(c, format!("Owner: {}", o.login)));
    }
    let created = rel_iso(g.created_at.as_deref());
    if !created.is_empty() {
        meta = meta.push(common::small(c, format!("Created {created}")));
    }
    let upd = rel_iso(g.updated_at.as_deref());
    if !upd.is_empty() {
        meta = meta.push(common::small(c, format!("Updated {upd}")));
    }
    meta = meta.push(common::small(c, format!("{}", util::pluralize(g.files.len(), "file", "files"))));
    col = col.push(meta);

    let mut names: Vec<&String> = g.files.keys().collect();
    names.sort();
    if names.is_empty() {
        col = col.push(common::empty(c, "file", "No files", "This gist has no files."));
    }
    for name in names {
        let f = &g.files[name];
        let mut trailing = Row::new().spacing(8).align_y(Alignment::Center);
        if let Some(lang) = f.language.as_deref().filter(|l| !l.is_empty()) {
            trailing = trailing.push(common::small(c, lang.to_string()));
        }
        if let Some(sz) = f.size {
            trailing = trailing.push(common::small(c, util::format_bytes(sz)));
        }
        if let Some(raw) = f.raw_url.as_deref().filter(|u| !u.is_empty()) {
            trailing = trailing.push(common::link_btn(
                c,
                "Raw",
                Some(Message::Social(SocialMsg::OpenInBrowser(raw.to_string()))),
            ));
        }
        let content: El<'a> = match f.content.as_deref() {
            Some(txt) => code_panel(c, txt.to_string()),
            None => common::muted(c, "This file is too large to show inline. Use Raw to open it on GitHub."),
        };
        col = col.push(common::section(c, name, Some(trailing.into()), content));
    }
    col.into()
}

fn comments_panel(app: &App) -> El<'_> {
    let c = &app.colors;
    let gs = &app.social.gists;
    let mut col = Column::new().spacing(10).width(Length::Fill);
    if gs.selected.is_none() {
        return col.into();
    }
    let body = common::state(c, &gs.comments, |comments| {
        if comments.is_empty() {
            return common::muted(c, "No comments yet.");
        }
        let mut list = Column::new().spacing(8).width(Length::Fill);
        for cm in comments {
            let login = cm.user.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "ghost".into());
            let name = cm.user.as_ref().map(|u| u.display_name().to_string()).unwrap_or_else(|| login.clone());
            let mut head = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(common::avatar(c, &login, 22.0))
                .push(text(name).size(12.5).color(c.text).font(SEMI))
                .push(common::small(c, format!("@{login}")));
            let t = rel_iso(cm.created_at.as_deref());
            if !t.is_empty() {
                head = head.push(common::small(c, t));
            }
            list = list.push(common::card_pad(
                c,
                Column::new()
                    .spacing(6)
                    .width(Length::Fill)
                    .push(head)
                    .push(common::markdown_view(c, &cm.body)),
            ));
        }
        list.into()
    });
    col = col.push(common::section(c, "Comments", None, body));

    let can_post = app.signed_in() && !gs.new_comment.trim().is_empty();
    let field = common::input_submit(
        c,
        "Write a comment…",
        &gs.new_comment,
        |v| Message::Social(SocialMsg::GistComment(v)),
        if can_post { Some(Message::Social(SocialMsg::SubmitGistComment)) } else { None },
    );
    col = col.push(common::card_pad(
        c,
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(common::h3(c, "Add a comment"))
            .push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(container(field).width(Length::Fill))
                    .push(common::btn(
                        c,
                        "Comment",
                        if can_post { Some(Message::Social(SocialMsg::SubmitGistComment)) } else { None },
                        ButtonKind::Primary,
                    )),
            ),
    ));
    col.into()
}

// =====================================================================
// Organizations
// =====================================================================

fn orgs(app: &App) -> El<'_> {
    let c = &app.colors;
    let actions = vec![common::tip(
        c,
        common::icon_btn(c, "refresh", Some(Message::Social(SocialMsg::LoadOrgs)), ButtonKind::Ghost),
        "Refresh organizations",
    )];
    let os = &app.social.orgs;
    let list: El<'_> = common::state(c, &os.list, |orgs| {
        if orgs.is_empty() {
            return common::empty(c, "building", "No organizations", "You are not a member of any GitHub organizations.");
        }
        let sel = os.selected.as_deref();
        let mut col = Column::new().spacing(4).width(Length::Fill);
        for o in orgs {
            let active = sel == Some(o.login.as_str());
            let row = Row::new()
                .spacing(9)
                .align_y(Alignment::Center)
                .push(common::avatar_img(app, &o.avatar_url, &o.login, 26.0))
                .push(text(o.login.clone()).size(13).color(c.text).font(SEMI))
                .push(common::hfill())
                .pipe_active(active, c);
            col = col.push(
                button(row)
                    .width(Length::Fill)
                    .padding(8)
                    .style(style::button_style(c, if active { ButtonKind::Secondary } else { ButtonKind::Subtle }))
                    .on_press(Message::Social(SocialMsg::SelectOrg(o.login.clone()))),
            );
        }
        col.into()
    });

    let right: El<'_> = match &os.selected {
        None => {
            let list_empty = os.list.ready().map(|l| l.is_empty()).unwrap_or(false);
            if list_empty {
                common::empty(c, "building", "No organization selected", "Select an organization from the list to view its details.")
            } else {
                common::loading(c, "Loading organization details…")
            }
        }
        Some(name) => match &os.detail {
            crate::state::Load::Ready(d) if d.org.login == *name => org_detail(app, d),
            _ => common::state(c, &os.detail, |d| org_detail(app, d)),
        },
    };

    let body = Row::new()
        .spacing(18)
        .align_y(Alignment::Start)
        .push(container(list).width(Length::Fixed(270.0)))
        .push(container(right).width(Length::Fill))
        .into();
    common::page(
        c,
        "Organizations",
        Some("Your GitHub organizations, members, teams and repositories"),
        actions,
        body,
    )
}

/// Tiny row helper so the org list can add an "active" marker when needed.
trait RowExt<'a> {
    fn pipe_active(self, active: bool, c: &Colors) -> Self;
}

impl<'a> RowExt<'a> for Row<'a, Message> {
    fn pipe_active(self, active: bool, c: &Colors) -> Self {
        if active {
            self.push(common::badge(c, "Viewing", BadgeKind::Accent))
        } else {
            self
        }
    }
}

fn org_detail<'a>(app: &'a App, d: &crate::state::OrgDetail) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(14).width(Length::Fill);

    let mut titles = Column::new().spacing(3).width(Length::Fill).push(common::h2(c, d.org.login.clone()));
    if let Some(desc) = d.org.description.as_deref().filter(|s| !s.trim().is_empty()) {
        titles = titles.push(common::para(c, desc.to_string()));
    }
    let mut head = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(common::avatar_img(app, &d.org.avatar_url, &d.org.login, 46.0))
        .push(titles);
    if !d.org.html_url.is_empty() {
        head = head.push(common::btn_icon(
            c,
            "external",
            Some("Open on GitHub"),
            Some(Message::Social(SocialMsg::OpenInBrowser(d.org.html_url.clone()))),
            ButtonKind::Secondary,
        ));
    }
    col = col.push(common::card_pad(c, head));

    col = col.push(
        Row::new()
            .spacing(22)
            .push(common::kv(c, "Repositories", util::format_number(d.repos.len() as u64)))
            .push(common::kv(c, "Members", util::format_number(d.members.len() as u64)))
            .push(common::kv(c, "Teams", util::format_number(d.teams.len() as u64))),
    );

    // Repositories
    let repo_body: El<'a> = if d.repos.is_empty() {
        common::muted(c, "No repositories are visible for this organization.")
    } else {
        let mut rc = Column::new().spacing(4).width(Length::Fill);
        for r in &d.repos {
            rc = rc.push(repo_line(
                c,
                r,
                Some(Message::Social(SocialMsg::OpenOrgRepo { owner: d.org.login.clone(), repo: r.name.clone() })),
            ));
        }
        rc.into()
    };
    col = col.push(common::section(
        c,
        "Repositories",
        Some(common::small(c, util::format_number(d.repos.len() as u64))),
        repo_body,
    ));

    // Members
    let member_body: El<'a> = if d.members.is_empty() {
        common::muted(c, "No public members are visible.")
    } else {
        let mut mc = Column::new().spacing(4).width(Length::Fill);
        for u in &d.members {
            mc = mc.push(user_line(
                app,
                u,
                Some(Message::Nav(Route::Profile { login: u.login.clone() })),
            ));
        }
        mc.into()
    };
    col = col.push(common::section(
        c,
        "Members",
        Some(common::small(c, util::format_number(d.members.len() as u64))),
        member_body,
    ));

    // Teams
    let team_body: El<'a> = if d.teams.is_empty() {
        common::muted(c, "No teams are visible for your account in this organization.")
    } else {
        let mut tc = Column::new().spacing(8).width(Length::Fill);
        for t in &d.teams {
            tc = tc.push(team_card(c, t));
        }
        tc.into()
    };
    col = col.push(common::section(
        c,
        "Teams",
        Some(common::small(c, util::format_number(d.teams.len() as u64))),
        team_body,
    ));

    col.into()
}

fn team_card<'a>(c: &Colors, t: &Team) -> El<'a> {
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text(t.name.clone()).size(13.5).color(c.text).font(SEMI));
    if let Some(privacy) = t.privacy.as_deref().filter(|p| !p.is_empty()) {
        top = top.push(common::badge(
            c,
            privacy.to_string(),
            if privacy.eq_ignore_ascii_case("secret") { BadgeKind::Warning } else { BadgeKind::Neutral },
        ));
    }
    top = top.push(common::hfill());
    if let Some(m) = t.members_count {
        top = top.push(common::small(c, format!("{} members", util::format_number(m))));
    }
    if let Some(rc) = t.repos_count {
        top = top.push(common::small(c, format!("{} repos", util::format_number(rc))));
    }
    if let Some(perm) = t.permission.as_deref().filter(|p| !p.is_empty()) {
        top = top.push(common::small(c, format!("Permission: {perm}")));
    }
    let mut col = Column::new().spacing(4).width(Length::Fill).push(top);
    if let Some(desc) = t.description.as_deref().filter(|s| !s.trim().is_empty()) {
        col = col.push(common::muted(c, desc.to_string()));
    }
    if !t.html_url.is_empty() {
        col = col.push(common::link_btn(
            c,
            "Open team on GitHub",
            Some(Message::Social(SocialMsg::OpenInBrowser(t.html_url.clone()))),
        ));
    }
    common::card_pad(c, col)
}

// =====================================================================
// Profile
// =====================================================================

fn profile<'a>(app: &'a App, login: &str) -> El<'a> {
    let c = &app.colors;
    let p = &app.social.profile;
    let actions = vec![common::tip(
        c,
        common::icon_btn(c, "refresh", Some(Message::Social(SocialMsg::LoadProfile(login.to_string()))), ButtonKind::Ghost),
        "Refresh profile",
    )];
    let tab = p.tab;
    let signed_in = app.signed_in();
    let busy = p.follow_busy;
    let content = common::state(c, &p.data, |d| profile_body(app, d, tab, signed_in, busy));
    let title = format!("@{login}");
    common::page(c, &title, Some("GitHub user profile"), actions, content)
}

fn stat_kv<'a>(c: &Colors, label: &str, value: Option<u64>) -> El<'a> {
    common::kv(
        c,
        label,
        value.map(util::format_number).unwrap_or_else(|| "—".to_string()),
    )
}

fn profile_body<'a>(app: &'a App, d: &ProfileData, tab: ProfileTab, signed_in: bool, follow_busy: bool) -> El<'a> {
    let c = &app.colors;
    let u = &d.user;
    let mut col = Column::new().spacing(14).width(Length::Fill);

    // ----- Header card -----
    let mut name_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::h1(c, u.display_name().to_string()));
    if d.is_self {
        name_row = name_row.push(common::badge(c, "You", BadgeKind::Accent));
    }
    if u.is_org() {
        name_row = name_row.push(common::badge(c, "Organization", BadgeKind::Purple));
    }
    name_row = name_row.push(text(format!("@{}", u.login)).size(13).color(c.text_secondary).font(SEMI));

    let mut info = Column::new().spacing(5).width(Length::Fill).push(name_row);
    if let Some(bio) = u.bio.as_deref().filter(|b| !b.trim().is_empty()) {
        info = info.push(common::para(c, bio.to_string()));
    }
    let mut meta = Row::new().spacing(12).align_y(Alignment::Center);
    let mut has_meta = false;
    if let Some(co) = u.company.as_deref().filter(|s| !s.trim().is_empty()) {
        meta = meta.push(common::small(c, co.to_string()));
        has_meta = true;
    }
    if let Some(loc) = u.location.as_deref().filter(|s| !s.trim().is_empty()) {
        meta = meta.push(common::small(c, loc.to_string()));
        has_meta = true;
    }
    if let Some(blog) = u.blog.as_deref().filter(|s| !s.trim().is_empty()) {
        let url = if blog.starts_with("http://") || blog.starts_with("https://") {
            blog.to_string()
        } else {
            format!("https://{blog}")
        };
        meta = meta.push(common::link_btn(c, blog, Some(Message::OpenUrl(url))));
        has_meta = true;
    }
    if let Some(tw) = u.twitter_username.as_deref().filter(|s| !s.trim().is_empty()) {
        meta = meta.push(common::link_btn(
            c,
            &format!("@{tw}"),
            Some(Message::OpenUrl(format!("https://x.com/{tw}"))),
        ));
        has_meta = true;
    }
    if let Some(at) = u.created_at.as_deref().and_then(util::parse_iso) {
        meta = meta.push(common::small(c, format!("Joined {}", at.format("%B %Y"))));
        has_meta = true;
    }
    if has_meta {
        info = info.push(meta);
    }

    let stats = Row::new()
        .spacing(22)
        .align_y(Alignment::Start)
        .push(stat_kv(c, "Followers", u.followers))
        .push(stat_kv(c, "Following", u.following))
        .push(stat_kv(c, "Public repositories", u.public_repos))
        .push(stat_kv(c, "Public gists", u.public_gists))
        .push(stat_kv(c, "Repositories loaded", Some(d.repos.len() as u64)));
    info = info.push(stats);

    let mut btns = Row::new().spacing(8).align_y(Alignment::Center);
    if !d.is_self {
        let label = if d.is_following { "Unfollow" } else { "Follow" };
        let kind = if d.is_following { ButtonKind::Secondary } else { ButtonKind::Primary };
        let msg = if signed_in && !follow_busy {
            Some(Message::Social(SocialMsg::ToggleFollow))
        } else {
            None
        };
        btns = btns.push(common::btn(c, label, msg, kind));
    }
    if !u.html_url.is_empty() {
        btns = btns.push(common::btn_icon(
            c,
            "external",
            Some("Open on GitHub"),
            Some(Message::Social(SocialMsg::OpenInBrowser(u.html_url.clone()))),
            ButtonKind::Secondary,
        ));
    }
    btns = btns.push(common::btn_icon(
        c,
        "activity",
        Some("Activity"),
        Some(Message::Nav(Route::Activity)),
        ButtonKind::Ghost,
    ));
    info = info.push(btns);

    let head_card = Row::new()
        .spacing(14)
        .align_y(Alignment::Start)
        .push(common::avatar_img(app, &u.avatar_url, &u.login, 64.0))
        .push(info);
    col = col.push(common::card_pad(c, head_card));

    // ----- Tabs -----
    let tab_items: Vec<(String, bool, Message)> = ProfileTab::ALL
        .iter()
        .map(|t| (t.label().to_string(), *t == tab, Message::Social(SocialMsg::SetProfileTab(*t))))
        .collect();
    col = col.push(common::tabs(c, tab_items));

    // ----- Tab body -----
    let body: El<'a> = match tab {
        ProfileTab::Overview => profile_overview(app, d),
        ProfileTab::Repositories => {
            if d.repos.is_empty() {
                common::empty(c, "repo", "No repositories", "This user has no public repositories.")
            } else {
                let mut rc = Column::new().spacing(4).width(Length::Fill);
                for r in &d.repos {
                    rc = rc.push(repo_line(c, r, repo_nav_message(r)));
                }
                rc.into()
            }
        }
        ProfileTab::Followers => user_list(app, &d.followers, "followers", "No followers to show."),
        ProfileTab::Following => user_list(app, &d.following, "following", "This user is not following anyone yet."),
    };
    col = col.push(body);
    col.into()
}

fn user_list<'a>(app: &'a App, users: &[User], what: &str, empty_msg: &str) -> El<'a> {
    let c = &app.colors;
    if users.is_empty() {
        return common::empty(c, "users", &format!("No {what}"), empty_msg);
    }
    let mut col = Column::new().spacing(4).width(Length::Fill);
    for u in users {
        let msg = if u.login.is_empty() {
            if u.html_url.is_empty() { None } else { Some(Message::OpenUrl(u.html_url.clone())) }
        } else {
            Some(Message::Nav(Route::Profile { login: u.login.clone() }))
        };
        col = col.push(user_line(app, u, msg));
    }
    col.into()
}

fn profile_overview<'a>(app: &'a App, d: &ProfileData) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(14).width(Length::Fill);

    // GitHub profile README (from the special `{login}/{login}` repository), rendered as Markdown.
    if let Some((name, md)) = &d.readme {
        if !md.trim().is_empty() {
            let login = &d.user.login;
            let base = format!("https://github.com/{login}/{login}/blob/HEAD/");
            let body: El<'a> = common::markdown_view_with_base(c, md, Some(&base));
            col = col.push(common::section(
                c,
                &format!("@{login} / {name}"),
                Some(common::small(c, "Profile README")),
                body,
            ));
        }
    }

    match &d.pinned {
        Ok(pinned) if !pinned.is_empty() => {
            let mut grid = Column::new().spacing(10).width(Length::Fill);
            for chunk in pinned.chunks(2) {
                let mut row = Row::new().spacing(10).align_y(Alignment::Start);
                let single = chunk.len() == 1;
                for p in chunk {
                    row = row.push(container(pinned_card(c, p)).width(Length::Fill));
                }
                if single {
                    row = row.push(common::hfill());
                }
                grid = grid.push(row);
            }
            col = col.push(common::section(
                c,
                "Pinned repositories",
                Some(common::small(c, util::format_number(pinned.len() as u64))),
                grid.into(),
            ));
        }
        Ok(_) if !d.repos.is_empty() => {
            let mut top: Vec<&Repo> = d.repos.iter().collect();
            top.sort_by(|a, b| b.stargazers_count.cmp(&a.stargazers_count));
            let mut rc = Column::new().spacing(4).width(Length::Fill);
            for r in top.into_iter().take(6) {
                rc = rc.push(repo_line(c, r, repo_nav_message(r)));
            }
            col = col.push(common::section(
                c,
                "Popular repositories",
                Some(common::small(c, util::format_number(d.repos.len() as u64))),
                rc.into(),
            ));
        }
        Ok(_) => {}
        Err(e) => {
            col = col.push(common::section(
                c,
                "Pinned repositories",
                None,
                common::error_box(c, &format!("Pinned repositories could not be loaded: {e}"), None),
            ));
        }
    }

    match &d.contributions {
        Some(Ok(cal)) => col = col.push(contributions(c, cal)),
        Some(Err(e)) => {
            col = col.push(common::section(
                c,
                "Contribution activity",
                None,
                common::error_box(c, &format!("Contribution activity could not be loaded: {e}"), None),
            ));
        }
        None => {
            if d.pinned.as_ref().map(|p| p.is_empty()).unwrap_or(false) && d.repos.is_empty() {
                col = col.push(common::empty(
                    c,
                    "user",
                    "Nothing to show",
                    "This profile has no pinned repositories, public repositories or visible contribution data.",
                ));
            }
        }
    }
    col.into()
}

fn pinned_card<'a>(c: &Colors, p: &PinnedRepo) -> El<'a> {
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(text(p.name_with_owner.clone()).size(13.5).color(c.text).font(SEMI));
    if p.is_private {
        top = top.push(common::badge(c, "Private", BadgeKind::Warning));
    }
    top = top.push(common::hfill());
    let (owner, name) = p
        .name_with_owner
        .split_once('/')
        .map(|(o, n)| (Some(o.to_string()), Some(n.to_string())))
        .unwrap_or((None, None));
    let open_msg = match (owner, name) {
        (Some(owner), Some(name)) => Some(Message::Nav(Route::RemoteRepo { owner, name })),
        _ => if p.url.is_empty() { None } else { Some(Message::OpenUrl(p.url.clone())) },
    };
    top = top.push(common::btn_sm(c, "Open", open_msg, ButtonKind::Secondary));

    let mut col = Column::new().spacing(5).width(Length::Fill).push(top);
    if let Some(desc) = p.description.as_deref().filter(|s| !s.trim().is_empty()) {
        col = col.push(common::muted(c, desc.to_string()));
    }
    let mut meta = Row::new().spacing(10).align_y(Alignment::Center);
    if let Some(lang) = &p.primary_language {
        if !lang.name.is_empty() {
            meta = meta.push(common::small(c, lang.name.clone()));
        }
    }
    meta = meta.push(common::small(c, format!("★ {}", util::format_number(p.stargazer_count))));
    if !p.url.is_empty() {
        meta = meta.push(common::link_btn(c, "GitHub", Some(Message::OpenUrl(p.url.clone()))));
    }
    col = col.push(meta);
    common::card(c, col)
}

fn contributions<'a>(c: &Colors, cal: &ContributionCalendar) -> El<'a> {
    let cc = *c;
    let mut grid = Row::new().spacing(2).align_y(Alignment::Start);
    let mut any = false;
    for week in &cal.weeks {
        let mut wcol = Column::new().spacing(2);
        for day in &week.contribution_days {
            any = true;
            let color = if day.contribution_count == 0 {
                cc.active
            } else {
                common::hex_or(&day.color, cc.accent)
            };
            let cell = container(Space::new(Length::Fixed(11.0), Length::Fixed(11.0))).style(move |_t| {
                container::Style {
                    background: Some(Background::Color(color)),
                    border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 2.0.into() },
                    ..container::Style::default()
                }
            });
            wcol = wcol.push(cell);
        }
        grid = grid.push(wcol);
    }
    let body: El<'a> = if !any {
        common::muted(c, "No contribution data is available for this user.")
    } else {
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(grid)
            .push(common::small(c, "Each square is one day. Brighter squares have more contributions."))
            .into()
    };
    common::section(
        c,
        "Contribution activity",
        Some(common::small(
            c,
            format!("{} in the last year", util::format_number(cal.total_contributions)),
        )),
        body,
    )
}

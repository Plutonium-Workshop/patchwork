//! Remote GitHub repository screen: header, tab bar, every repository tab and the
//! file / commit detail overlays.

use crate::app::App;
use crate::git::{DiffLineKind, FileDiff};
use crate::github::types::{Commit, ContentItem, ProjectFieldDef, ProjectV2, Repo};
use crate::message::Message;
use crate::state::{
    CommandId, IssueMsg, IssuesMsg, Load, ProjectAddState, ProjectFieldEdit, PullMsg, PullsMsg, RemoteCommitDetail,
    RemoteFileContent, RemoteFileView, RemoteMsg, RemoteTab,
};
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util::{format_bytes, format_number, format_timestamp, parse_iso, relative_time_now};
use iced::widget::image::Handle;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, image, row, Column, Row};
use iced::{Alignment, Background, Border, Color, ContentFit, Font, Length};

const BOLD: Font = Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT };

fn short(sha: &str) -> String {
    sha.chars().take(7).collect()
}

fn clip(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn ensure_url(url: &str) -> String {
    let t = url.trim();
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("mailto:") {
        t.to_string()
    } else {
        format!("https://{t}")
    }
}

fn time_label(iso: Option<&str>) -> String {
    match iso.and_then(parse_iso) {
        Some(dt) => relative_time_now(dt.timestamp()),
        None => String::new(),
    }
}

fn issue_time(iso: Option<&str>) -> String {
    match iso.and_then(parse_iso) {
        Some(dt) => relative_time_now(dt.timestamp()),
        None => iso.map(|s| format_timestamp(parse_iso(s).map(|d| d.timestamp()).unwrap_or(0))).unwrap_or_default(),
    }
}

fn row_button<'a>(c: &Colors, content: Row<'a, Message>, msg: Message) -> El<'a> {
    let cc = *c;
    button(content)
        .width(Length::Fill)
        .padding([7, 10])
        .style(move |t, s| style::button_style(&cc, ButtonKind::Ghost)(t, s))
        .on_press(msg)
        .into()
}

fn field<'a>(c: &Colors, label: &str, control: El<'a>) -> El<'a> {
    Column::new().spacing(4).width(Length::Fill).push(small(c, label.to_string())).push(control).into()
}

fn toggle_row<'a>(c: &Colors, label: &str, value: bool, on_toggle: impl Fn(bool) -> Message + 'a) -> El<'a> {
    Row::new().spacing(10).align_y(Alignment::Center).push(toggle(c, value, on_toggle)).push(body(c, label.to_string())).into()
}

fn help<'a>(c: &Colors, text_value: &str) -> El<'a> {
    text(text_value.to_string()).size(12).color(c.text_secondary).wrapping(Wrapping::Word).into()
}

// =========================================================================
// Screen
// =========================================================================

/// Main remote repository view.
pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;

    let header = header(app);
    let body: El<'_> = match &r.repo {
        Load::Idle | Load::Loading => loading(c, "Loading repository…"),
        Load::Failed(e) => container(error_box(c, e, Some(Message::Remote(RemoteMsg::Refresh)))).padding(22).into(),
        Load::Ready(_) => Column::new()
            .spacing(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .push(container(tab_bar(app)).padding(iced::Padding { top: 2.0, right: 24.0, bottom: 6.0, left: 24.0 }).width(Length::Fill))
            .push(scroll(
                c,
                container(tab_content(app))
                    .padding(iced::Padding { top: 8.0, right: 24.0, bottom: 24.0, left: 24.0 })
                    .width(Length::Fill),
            ))
            .into(),
    };

    Column::new()
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(header)
        .push(body)
        .into()
}

fn header(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let repo = r.repo.ready();
    let signed_in = app.signed_in();
    let has_repo = repo.is_some();

    // Title row.
    let mut title = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h1(c, format!("{}/{}", r.owner, r.name)));
    if let Some(repo) = repo {
        title = title.push(badge(
            c,
            if repo.private { "Private" } else { "Public" },
            if repo.private { BadgeKind::Warning } else { BadgeKind::Neutral },
        ));
        if repo.archived {
            title = title.push(badge(c, "Archived", BadgeKind::Warning));
        }
        if repo.fork {
            title = title.push(badge(c, "Fork", BadgeKind::Neutral));
        }
        if repo.disabled {
            title = title.push(badge(c, "Disabled", BadgeKind::Danger));
        }
    }
    title = title.push(hfill());

    let starred = r.starred.unwrap_or(false);
    let star_label = match (starred, repo) {
        (true, Some(repo)) if repo.stargazers_count > 0 => format!("Starred · {}", format_number(repo.stargazers_count)),
        (true, _) => "Starred".into(),
        (false, Some(repo)) if repo.stargazers_count > 0 => format!("Star · {}", format_number(repo.stargazers_count)),
        _ => "Star".into(),
    };
    // Repository actions sit in their own row below the title, so long repository names,
    // badges and pill buttons do not fight for the same line.
    let mut actions = Row::new().spacing(6).align_y(Alignment::Center);
    actions = actions.push(btn_icon_sm(
        c,
        "star",
        &star_label,
        (signed_in && has_repo).then_some(Message::Remote(RemoteMsg::ToggleStar)),
        if starred { ButtonKind::Primary } else { ButtonKind::Secondary },
    ));

    let watch_label = match r.watching {
        Some((true, _)) => "Watching",
        Some((false, true)) => "Ignoring",
        _ => "Watch",
    };
    let watch_msg = r
        .watching
        .map(|(subscribed, _)| Message::Remote(RemoteMsg::SetWatch { subscribed: !subscribed, ignored: false }));
    actions = actions.push(btn_icon_sm(c, "eye", watch_label, if signed_in { watch_msg } else { None }, ButtonKind::Secondary));
    actions = actions.push(btn_icon_sm(
        c,
        "fork",
        "Fork",
        (signed_in && has_repo).then_some(Message::Remote(RemoteMsg::Fork)),
        ButtonKind::Secondary,
    ));
    actions = actions.push(btn_icon_sm(
        c,
        "download",
        if r.clone_busy { "Cloning…" } else { "Clone" },
        (signed_in && has_repo && !r.clone_busy).then_some(Message::Remote(RemoteMsg::Clone)),
        ButtonKind::Primary,
    ));
    actions = actions.push(tip(
        c,
        icon_btn(
            c,
            "external",
            has_repo.then_some(Message::Remote(RemoteMsg::OpenInBrowser)),
            ButtonKind::Ghost,
        ),
        "Open on GitHub",
    ));
    actions = actions.push(tip(c, icon_btn(c, "refresh", Some(Message::Remote(RemoteMsg::Refresh)), ButtonKind::Ghost), "Refresh repository"));

    let mut info = Column::new().spacing(6).width(Length::Fill);
    if let Some(repo) = repo {
        let desc = repo.description_text();
        if !desc.trim().is_empty() {
            info = info.push(para(c, desc.to_string()));
        }
        let mut meta = Row::new().spacing(14).align_y(Alignment::Center);
        if let Some(lang) = repo.language.as_deref().filter(|l| !l.trim().is_empty()) {
            meta = meta.push(small(c, lang.to_string()));
        }
        meta = meta.push(small(c, format!("{} stars", format_number(repo.stargazers_count))));
        meta = meta.push(small(c, format!("{} forks", format_number(repo.forks_count))));
        meta = meta.push(small(
            c,
            format!("{} watchers", format_number(repo.subscribers_count.unwrap_or(repo.watchers_count))),
        ));
        meta = meta.push(small(c, format!("{} open issues", format_number(repo.open_issues_count))));
        if let Some(lic) = &repo.license {
            let lname = lic
                .spdx_id
                .clone()
                .filter(|s| !s.is_empty() && s != "NOASSERTION")
                .unwrap_or_else(|| lic.name.clone());
            if !lname.is_empty() {
                meta = meta.push(small(c, lname));
            }
        }
        if let Some(home) = repo.homepage.as_deref().filter(|h| !h.trim().is_empty()) {
            meta = meta.push(link_btn(c, home.trim(), Some(Message::OpenUrl(ensure_url(home)))));
        }
        info = info.push(meta);
    }
    if let Some(err) = &r.error {
        info = info.push(error_box(c, err, None));
    }

    Column::new()
        .spacing(0)
        .width(Length::Fill)
        .push(container(title).padding(iced::Padding { top: 16.0, right: 24.0, bottom: 0.0, left: 24.0 }).width(Length::Fill))
        .push(container(actions).padding(iced::Padding { top: 8.0, right: 24.0, bottom: 0.0, left: 24.0 }).width(Length::Fill))
        .push(container(info).padding(iced::Padding { top: 8.0, right: 24.0, bottom: 10.0, left: 24.0 }).width(Length::Fill))
        .into()
}

fn tab_label(app: &App, tab: RemoteTab) -> String {
    let r = &app.remote;
    let count = match tab {
        RemoteTab::Commits => r.commits.ready().map(|v| v.len()),
        RemoteTab::Branches => r.branches.ready().map(|v| v.len()),
        RemoteTab::Tags => r.tags.ready().map(|v| v.len()),
        RemoteTab::Issues => r.issues.ready().map(|v| v.len()),
        RemoteTab::Pulls => r.pulls.ready().map(|v| v.len()),
        RemoteTab::Releases => r.releases.ready().map(|v| v.len()),
        RemoteTab::Projects => r.projects.ready().map(|v| v.len()),
        _ => None,
    };
    match count {
        Some(n) => format!("{} ({n})", tab.label()),
        None => tab.label().to_string(),
    }
}

fn tab_bar(app: &App) -> El<'_> {
    tabs(
        &app.colors,
        RemoteTab::ALL
            .iter()
            .map(|t| (tab_label(app, *t), app.remote.tab == *t, Message::Remote(RemoteMsg::OpenTab(*t))))
            .collect(),
    )
}

fn tab_content(app: &App) -> El<'_> {
    match app.remote.tab {
        RemoteTab::Code => tab_code(app),
        RemoteTab::Commits => tab_commits(app),
        RemoteTab::Branches => tab_branches(app),
        RemoteTab::Tags => tab_tags(app),
        RemoteTab::Issues => tab_issues(app),
        RemoteTab::Pulls => tab_pulls(app),
        RemoteTab::Actions => tab_actions(app),
        RemoteTab::Releases => tab_releases(app),
        RemoteTab::Projects => tab_projects(app),
        RemoteTab::Settings => tab_settings(app),
    }
}

fn ref_picker<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let r = &app.remote;
    if let Some(list) = r.branches.ready() {
        if !list.is_empty() {
            let options: Vec<String> = list.iter().map(|b| b.name.clone()).collect();
            let selected = r.current_ref.clone().filter(|cur| options.contains(cur));
            return pick(c, options, selected, "Select branch", |name| Message::Remote(RemoteMsg::SelectRef(name)));
        }
    }
    let label = r
        .current_ref
        .clone()
        .or_else(|| r.repo.ready().map(|repo| repo.default_branch.clone()))
        .unwrap_or_else(|| "default branch".into());
    badge(c, label, BadgeKind::Accent)
}

// =========================================================================
// Tabs
// =========================================================================

fn tab_code(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();

    let bar = row![ref_picker(app), hfill()]
        .spacing(8)
        .align_y(Alignment::Center)
        .push(btn_sm(
            c,
            "Branches",
            Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Branches))),
            ButtonKind::Ghost,
        ))
        .push(btn_icon(
            c,
            "plus",
            Some("New file"),
            signed_in.then_some(Message::Remote(RemoteMsg::NewFile)),
            ButtonKind::Secondary,
        ))
        .push(btn_icon(
            c,
            "upload",
            Some("Upload"),
            signed_in.then_some(Message::Remote(RemoteMsg::UploadFile)),
            ButtonKind::Secondary,
        ))
        .push(icon_btn(c, "refresh", Some(Message::Remote(RemoteMsg::Refresh)), ButtonKind::Ghost));

    // Breadcrumb trail.
    let path = r.path.trim_matches('/').to_string();
    let mut crumbs = Row::new().spacing(4).align_y(Alignment::Center);
    let root_label = if path.is_empty() { format!("{}/{}", r.owner, r.name) } else { "root".to_string() };
    crumbs = crumbs.push(btn_sm(
        c,
        &root_label,
        (!path.is_empty()).then_some(Message::Remote(RemoteMsg::OpenDir(String::new()))),
        if path.is_empty() { ButtonKind::Link } else { ButtonKind::Ghost },
    ));
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let mut acc = String::new();
    for (idx, part) in parts.iter().enumerate() {
        acc.push('/');
        acc.push_str(part);
        let target = acc.trim_start_matches('/').to_string();
        let is_last = idx + 1 == parts.len();
        crumbs = crumbs.push(icons::icon("chevron-right", 12.0, c.text_muted));
        crumbs = crumbs.push(btn_sm(
            c,
            part,
            (!is_last).then_some(Message::Remote(RemoteMsg::OpenDir(target))),
            if is_last { ButtonKind::Link } else { ButtonKind::Ghost },
        ));
    }
    if !path.is_empty() {
        crumbs = crumbs.push(gap(6.0, 0.0));
        crumbs = crumbs.push(btn_icon(c, "chevron-up", Some("Up"), Some(Message::Remote(RemoteMsg::UpDir)), ButtonKind::Secondary));
    }

    let cc = *c;
    let listing: El<'_> = state(c, &r.contents, |items| {
        if items.is_empty() {
            return empty(
                c,
                "folder",
                "This folder is empty.",
                "Use New file or Upload to add content to this repository.",
            );
        }
        let mut dirs: Vec<&ContentItem> = items.iter().filter(|i| i.r#type == "dir").collect();
        let mut files: Vec<&ContentItem> = items.iter().filter(|i| i.r#type != "dir").collect();
        dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        let mut list = Column::new().spacing(2).width(Length::Fill);
        for item in dirs.into_iter().chain(files.into_iter()) {
            let is_dir = item.r#type == "dir";
            let is_link = item.r#type == "symlink";
            let (icon_name, icon_color) = if is_dir {
                ("folder", cc.accent)
            } else if is_link {
                ("link", cc.info)
            } else {
                ("file", cc.text_secondary)
            };
            let name: El<'_> = if is_dir {
                text(item.name.clone()).size(13).color(cc.text).font(BOLD).into()
            } else {
                text(item.name.clone()).size(13).color(cc.text).into()
            };
            let mut right = Row::new().spacing(8).align_y(Alignment::Center);
            if !is_dir {
                right = right.push(small(c, format_bytes(item.size)));
            }
            if is_link {
                right = right.push(badge(c, "symlink", BadgeKind::Neutral));
            }
            right = right.push(icons::icon("chevron-right", 13.0, cc.text_muted));
            let content = Row::new()
                .spacing(9)
                .align_y(Alignment::Center)
                .push(icons::icon(icon_name, 15.0, icon_color))
                .push(name)
                .push(hfill())
                .push(right);
            let msg = if is_dir {
                Message::Remote(RemoteMsg::OpenDir(item.path.clone()))
            } else {
                Message::Remote(RemoteMsg::OpenFile {
                    path: item.path.clone(),
                    sha: item.sha.clone(),
                    size: item.size,
                    from_commit: None,
                })
            };
            list = list.push(row_button(c, content, msg));
        }
        card(c, list)
    });

    let mut col = Column::new().spacing(12).width(Length::Fill).push(bar).push(crumbs).push(listing);
    if let Load::Ready(Some((name, md))) = &r.readme {
        col = col.push(card_pad(
            c,
            Column::new()
                .spacing(10)
                .push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(icons::icon("book", 15.0, c.text_secondary))
                        .push(h3(c, name.clone())),
                )
                .push(markdown_view_with_base(
                    c,
                    md,
                    Some(&format!(
                        "https://github.com/{}/{}/blob/{}/",
                        r.owner,
                        r.name,
                        r.current_ref.as_deref().unwrap_or("HEAD")
                    )),
                )),
        ));
    } else if let Load::Failed(e) = &r.readme {
        col = col.push(error_box(c, &format!("README could not be loaded: {e}"), None));
    }
    if r.loading_contents {
        col = col.push(loading(c, "Loading folder…"));
    }
    col.into()
}

fn commit_content<'a>(c: &Colors, commit: &Commit) -> Row<'a, Message> {
    let author = commit
        .author
        .as_ref()
        .map(|u| u.login.clone())
        .unwrap_or_else(|| commit.commit.author.name.clone());
    let when = time_label(Some(&commit.commit.author.date));
    let mut right = Row::new().spacing(10).align_y(Alignment::Center).push(small(c, author));
    if !when.is_empty() {
        right = right.push(small(c, when));
    }
    Row::new()
        .spacing(9)
        .align_y(Alignment::Center)
        .push(icons::icon("commit", 15.0, c.accent))
        .push(text(short(&commit.sha)).size(12.5).color(c.accent).font(MONO))
        .push(text(commit.summary().to_string()).size(13).color(c.text))
        .push(hfill())
        .push(right)
}

fn tab_commits(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let bar = row![ref_picker(app), hfill()]
        .spacing(8)
        .align_y(Alignment::Center)
        .push(btn_icon(c, "refresh", Some("Refresh"), Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Commits))), ButtonKind::Ghost));

    let list: El<'_> = state(c, &r.commits, |commits| {
        if commits.is_empty() {
            return empty(c, "commit", "No commits found.", "This branch does not contain any commits yet.");
        }
        let mut col = Column::new().spacing(2).width(Length::Fill);
        for commit in commits {
            let content = commit_content(c, commit);
            col = col.push(row_button(c, content, Message::Remote(RemoteMsg::OpenCommit(commit.sha.clone()))));
        }
        card(
            c,
            Column::new().spacing(8).width(Length::Fill).push(col).push(
                Row::new().push(hfill()).push(btn_sm(
                    c,
                    "Load more commits",
                    Some(Message::Remote(RemoteMsg::LoadMoreCommits)),
                    ButtonKind::Secondary,
                )),
            ),
        )
    });

    Column::new().spacing(12).width(Length::Fill).push(bar).push(list).into()
}

fn tab_branches(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let bar = row![hfill()]
        .spacing(8)
        .align_y(Alignment::Center)
        .push(btn_icon(
            c,
            "plus",
            Some("New branch"),
            signed_in.then_some(Message::Remote(RemoteMsg::NewBranch)),
            ButtonKind::Primary,
        ))
        .push(btn_icon(
            c,
            "refresh",
            Some("Refresh"),
            Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Branches))),
            ButtonKind::Ghost,
        ));

    let default_branch = r.repo.ready().map(|repo| repo.default_branch.clone()).unwrap_or_default();
    let list: El<'_> = state(c, &r.branches, |branches| {
        if branches.is_empty() {
            return empty(c, "branch", "No branches found.", "Push a commit to create the first branch.");
        }
        let mut col = Column::new().spacing(8).width(Length::Fill);
        for b in branches {
            let is_default = b.name == default_branch;
            let mut content = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("branch", 15.0, c.accent))
                .push(text(b.name.clone()).size(13).color(c.text).font(MONO));
            if is_default {
                content = content.push(badge(c, "default", BadgeKind::Accent));
            }
            if b.protected {
                content = content.push(badge(c, "protected", BadgeKind::Warning));
            }
            content = content
                .push(text(short(&b.commit.sha)).size(12).color(c.text_muted).font(MONO))
                .push(hfill())
                .push(btn_sm(
                    c,
                    "Select",
                    Some(Message::Remote(RemoteMsg::SelectRef(b.name.clone()))),
                    ButtonKind::Secondary,
                ))
                .push(btn_sm(
                    c,
                    "Rename",
                    signed_in.then_some(Message::Remote(RemoteMsg::RenameBranch(b.name.clone()))),
                    ButtonKind::Ghost,
                ))
                .push(btn_sm(
                    c,
                    "Delete",
                    (signed_in && !is_default).then_some(Message::Remote(RemoteMsg::DeleteBranch(b.name.clone()))),
                    ButtonKind::Danger,
                ));
            col = col.push(card(c, content));
        }
        col.into()
    });

    Column::new().spacing(12).width(Length::Fill).push(bar).push(list).into()
}

fn tab_tags(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let bar = row![hfill()]
        .spacing(8)
        .align_y(Alignment::Center)
        .push(btn_icon(
            c,
            "plus",
            Some("New tag"),
            signed_in.then_some(Message::Remote(RemoteMsg::NewTag)),
            ButtonKind::Primary,
        ))
        .push(btn_icon(
            c,
            "refresh",
            Some("Refresh"),
            Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Tags))),
            ButtonKind::Ghost,
        ));

    let list: El<'_> = state(c, &r.tags, |tags| {
        if tags.is_empty() {
            return empty(c, "package", "No tags yet.", "Create a tag to mark a release or a version.");
        }
        let mut col = Column::new().spacing(8).width(Length::Fill);
        for tag in tags {
            let content = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("package", 15.0, c.accent))
                .push(text(tag.name.clone()).size(13).color(c.text).font(MONO))
                .push(text(short(&tag.commit.sha)).size(12).color(c.text_muted).font(MONO))
                .push(hfill())
                .push(btn_sm(
                    c,
                    "Copy name",
                    Some(Message::Command(CommandId::CopyText("tag name".into(), tag.name.clone()))),
                    ButtonKind::Ghost,
                ))
                .push(btn_sm(
                    c,
                    "Delete",
                    signed_in.then_some(Message::Remote(RemoteMsg::DeleteTag(tag.name.clone()))),
                    ButtonKind::Danger,
                ));
            col = col.push(card(c, content));
        }
        col.into()
    });

    Column::new().spacing(12).width(Length::Fill).push(bar).push(list).into()
}

fn state_switch<'a>(
    c: &Colors,
    current: &str,
    open_msg: Message,
    closed_msg: Message,
) -> El<'a> {
    let current = current.to_ascii_lowercase();
    Row::new()
        .spacing(4)
        .align_y(Alignment::Center)
        .push(btn_sm(
            c,
            "Open",
            Some(open_msg),
            if current == "open" { ButtonKind::Primary } else { ButtonKind::Ghost },
        ))
        .push(btn_sm(
            c,
            "Closed",
            Some(closed_msg),
            if current == "closed" { ButtonKind::Primary } else { ButtonKind::Ghost },
        ))
        .into()
}

fn tab_issues(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let (owner, repo) = (r.owner.clone(), r.name.clone());
    let bar = row![
        state_switch(
            c,
            &r.issues_state,
            Message::Remote(RemoteMsg::SetIssuesState("open".into())),
            Message::Remote(RemoteMsg::SetIssuesState("closed".into())),
        ),
        hfill()
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .push(btn_icon(
        c,
        "plus",
        Some("New issue"),
        signed_in.then_some(Message::Issues(IssuesMsg::NewIssue { owner: owner.clone(), repo: repo.clone() })),
        ButtonKind::Primary,
    ))
    .push(btn_icon(
        c,
        "refresh",
        Some("Refresh"),
        Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Issues))),
        ButtonKind::Ghost,
    ));

    let list: El<'_> = state(c, &r.issues, |issues| {
        if issues.is_empty() {
            return empty(c, "issue", "No issues found.", "Change the state filter or create a new issue.");
        }
        let mut col = Column::new().spacing(2).width(Length::Fill);
        for issue in issues {
            let open = issue.state.eq_ignore_ascii_case("open");
            let mut right = Row::new().spacing(8).align_y(Alignment::Center);
            for lbl in issue.labels.iter().take(3) {
                right = right.push(label_chip(c, &lbl.name, &lbl.color));
            }
            if issue.comments > 0 {
                right = right.push(small(c, format!("{} comments", issue.comments)));
            }
            let author = issue.user.as_ref().map(|u| u.login.clone()).unwrap_or_default();
            if !author.is_empty() {
                right = right.push(small(c, author));
            }
            let when = issue_time(issue.updated_at.as_deref().or(issue.created_at.as_deref()));
            if !when.is_empty() {
                right = right.push(small(c, when));
            }
            let content = Row::new()
                .spacing(9)
                .align_y(Alignment::Center)
                .push(icons::icon("issue", 15.0, if open { c.success } else { c.purple }))
                .push(text(format!("#{}", issue.number)).size(12.5).color(c.text_muted).font(MONO))
                .push(text(issue.title.clone()).size(13).color(c.text))
                .push(hfill())
                .push(right);
            let msg = Message::Issue(IssueMsg::Open { owner: owner.clone(), repo: repo.clone(), number: issue.number });
            col = col.push(row_button(c, content, msg));
        }
        card(c, col)
    });

    Column::new().spacing(12).width(Length::Fill).push(bar).push(list).into()
}

fn tab_pulls(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let (owner, repo) = (r.owner.clone(), r.name.clone());
    let bar = row![
        state_switch(
            c,
            &r.pulls_state,
            Message::Remote(RemoteMsg::SetPullsState("open".into())),
            Message::Remote(RemoteMsg::SetPullsState("closed".into())),
        ),
        hfill()
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .push(btn_icon(
        c,
        "plus",
        Some("New pull request"),
        signed_in.then_some(Message::Pulls(PullsMsg::NewPull { owner: owner.clone(), repo: repo.clone() })),
        ButtonKind::Primary,
    ))
    .push(btn_icon(
        c,
        "refresh",
        Some("Refresh"),
        Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Pulls))),
        ButtonKind::Ghost,
    ));

    let list: El<'_> = state(c, &r.pulls, |pulls| {
        if pulls.is_empty() {
            return empty(
                c,
                "pr",
                "No pull requests found.",
                "Change the state filter or open a new pull request.",
            );
        }
        let mut col = Column::new().spacing(2).width(Length::Fill);
        for pr in pulls {
            let merged = pr.is_merged();
            let open = pr.state.eq_ignore_ascii_case("open");
            let (icon_color, icon_name) = if merged { (c.purple, "merge") } else if open { (c.success, "pr") } else { (c.danger, "pr") };
            let mut content = Row::new()
                .spacing(9)
                .align_y(Alignment::Center)
                .push(icons::icon(icon_name, 15.0, icon_color))
                .push(text(format!("#{}", pr.number)).size(12.5).color(c.text_muted).font(MONO))
                .push(text(pr.title.clone()).size(13).color(c.text));
            if pr.is_draft() && open {
                content = content.push(badge(c, "Draft", BadgeKind::Neutral));
            }
            content = content.push(small(c, format!("{} → {}", pr.head.label, pr.base.label)));
            let mut right = Row::new().spacing(8).align_y(Alignment::Center);
            if pr.comments > 0 {
                right = right.push(small(c, format!("{} comments", pr.comments)));
            }
            let author = pr.user.as_ref().map(|u| u.login.clone()).unwrap_or_default();
            if !author.is_empty() {
                right = right.push(small(c, author));
            }
            let when = issue_time(pr.updated_at.as_deref().or(pr.created_at.as_deref()));
            if !when.is_empty() {
                right = right.push(small(c, when));
            }
            content = content.push(hfill()).push(right);
            let msg = Message::Pull(PullMsg::Open { owner: owner.clone(), repo: repo.clone(), number: pr.number });
            col = col.push(row_button(c, content, msg));
        }
        card(c, col)
    });

    Column::new().spacing(12).width(Length::Fill).push(bar).push(list).into()
}

fn tab_actions(app: &App) -> El<'_> {
    let c = &app.colors;
    card_pad(
        c,
        Column::new()
            .spacing(10)
            .align_x(Alignment::Center)
            .push(icons::icon("workflow", 28.0, c.text_muted))
            .push(h3(c, "Actions for this repository"))
            .push(muted(
                c,
                "Workflows, runs, jobs and logs open in the Actions area for this repository.",
            ))
            .push(btn_icon(
                c,
                "workflow",
                Some("Open Actions"),
                Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Actions))),
                ButtonKind::Primary,
            )),
    )
}

fn tab_releases(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let busy = r.release_action_busy;
    let mut bar = row![hfill()]
        .spacing(8)
        .align_y(Alignment::Center);
    if busy {
        bar = bar.push(small(c, "Working on release assets…"));
    }
    let bar = bar
        .push(btn_icon(
            c,
            "plus",
            Some("New release"),
            (signed_in && !busy).then_some(Message::Remote(RemoteMsg::NewRelease)),
            ButtonKind::Primary,
        ))
        .push(btn_icon(
            c,
            "refresh",
            Some("Refresh"),
            Some(Message::Remote(RemoteMsg::OpenTab(RemoteTab::Releases))),
            ButtonKind::Ghost,
        ));

    let list: El<'_> = state(c, &r.releases, |releases| {
        if releases.is_empty() {
            return empty(
                c,
                "archive",
                "No releases yet.",
                "Create a release to publish a tagged version with notes and assets.",
            );
        }
        let mut col = Column::new().spacing(10).width(Length::Fill);
        for rel in releases {
            let mut head = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("archive", 15.0, c.accent))
                .push(h3(c, rel.title().to_string()))
                .push(badge(c, rel.tag_name.clone(), BadgeKind::Neutral));
            if rel.draft {
                head = head.push(badge(c, "Draft", BadgeKind::Warning));
            }
            if rel.prerelease {
                head = head.push(badge(c, "Pre-release", BadgeKind::Info));
            }
            head = head.push(hfill());
            if signed_in {
                head = head.push(btn_sm(
                    c,
                    "Upload asset",
                    (!busy).then_some(Message::Remote(RemoteMsg::UploadReleaseAsset(rel.id))),
                    ButtonKind::Secondary,
                ));
                head = head.push(btn_sm(
                    c,
                    "Edit",
                    (!busy).then_some(Message::Remote(RemoteMsg::EditRelease(rel.id))),
                    ButtonKind::Secondary,
                ));
                head = head.push(btn_sm(
                    c,
                    "Delete",
                    (!busy).then_some(Message::Remote(RemoteMsg::DeleteRelease(rel.id))),
                    ButtonKind::Danger,
                ));
            }
            let mut inner = Column::new().spacing(8).width(Length::Fill).push(head);
            let mut meta = Row::new().spacing(12).align_y(Alignment::Center);
            if let Some(author) = &rel.author {
                meta = meta.push(small(c, format!("by {}", author.login)));
            }
            let when = time_label(rel.published_at.as_deref().or(rel.created_at.as_deref()));
            if !when.is_empty() {
                meta = meta.push(small(c, when));
            }
            meta = meta.push(link_btn(c, "Open on GitHub", Some(Message::OpenUrl(rel.html_url.clone()))));
            inner = inner.push(meta);
            if let Some(body_text) = rel.body.as_deref().filter(|b| !b.trim().is_empty()) {
                let clipped = clip(body_text, 1800);
                inner = inner.push(markdown_view(c, clipped));
                if clipped.len() < body_text.len() {
                    inner = inner.push(small(c, "Release notes are shortened. Open the release on GitHub for the full text."));
                }
            }
            if rel.assets.is_empty() {
                if signed_in {
                    inner = inner.push(small(c, "No assets attached yet. Use Upload asset to attach a file to this release."));
                }
            } else {
                let mut assets = Column::new().spacing(4).width(Length::Fill);
                for asset in &rel.assets {
                    let mut asset_row = Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(icons::icon("download", 13.0, c.text_secondary))
                        .push(body(c, asset.name.clone()));
                    if asset.state != "uploaded" && !asset.state.is_empty() {
                        asset_row = asset_row.push(badge(c, asset.state.clone(), BadgeKind::Warning));
                    }
                    asset_row = asset_row
                        .push(small(c, format_bytes(asset.size)))
                        .push(small(c, format!("{} downloads", format_number(asset.download_count))))
                        .push(hfill());
                    if signed_in {
                        asset_row = asset_row.push(btn_sm(
                            c,
                            "Download",
                            (!busy).then_some(Message::Remote(RemoteMsg::DownloadReleaseAsset { url: asset.url.clone(), name: asset.name.clone() })),
                            ButtonKind::Secondary,
                        ));
                        asset_row = asset_row.push(btn_sm(
                            c,
                            "Delete",
                            (!busy).then_some(Message::Remote(RemoteMsg::DeleteReleaseAsset { release_id: rel.id, asset_id: asset.id })),
                            ButtonKind::Ghost,
                        ));
                    }
                    asset_row = asset_row.push(link_btn(c, "Open on GitHub", Some(Message::OpenUrl(asset.browser_download_url.clone()))));
                    assets = assets.push(asset_row);
                }
                inner = inner.push(h3(c, "Assets"));
                inner = inner.push(assets);
                if signed_in {
                    inner = inner.push(small(c, "Download saves the asset through your GitHub authentication. Delete asks for confirmation. Assets larger than 1.5 GiB must be uploaded on GitHub."));
                }
            }
            col = col.push(card_pad(c, inner));
        }
        col.into()
    });

    Column::new().spacing(12).width(Length::Fill).push(bar).push(list).into()
}

fn project_field_value(item: &crate::github::types::ProjectItem, field: &ProjectFieldDef) -> String {
    let matched = item.field_values.iter().find(|fv| {
        fv.field_id.as_deref() == Some(field.id.as_str()) || fv.name.as_deref() == Some(field.name.as_str())
    });
    let Some(fv) = matched else { return String::new() };
    if let Some(sel) = &fv.single_select {
        return sel.name.clone().unwrap_or_default();
    }
    if let Some(text) = &fv.text {
        return text.clone();
    }
    if let Some(date) = &fv.date {
        return date.clone();
    }
    if let Some(number) = fv.number {
        return if number.fract() == 0.0 { format!("{number:.0}") } else { format!("{number}") };
    }
    if let Some(iter) = &fv.iteration {
        return iter.title.clone().unwrap_or_default();
    }
    String::new()
}

fn project_status_field(project: &ProjectV2) -> Option<&ProjectFieldDef> {
    project
        .fields
        .iter()
        .find(|f| f.data_type == "SINGLE_SELECT" && f.name.eq_ignore_ascii_case("Status"))
        .or_else(|| project.fields.iter().find(|f| f.data_type == "SINGLE_SELECT"))
}

fn project_field_editable(field: &ProjectFieldDef) -> bool {
    matches!(field.data_type.as_str(), "TEXT" | "NUMBER" | "DATE" | "SINGLE_SELECT")
}

#[derive(Clone, PartialEq)]
struct ProjectCandidateOpt {
    node_id: String,
    label: String,
}

impl std::fmt::Display for ProjectCandidateOpt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn tab_projects(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let list: El<'_> = state(c, &r.projects, |projects| {
        if projects.is_empty() {
            return empty(
                c,
                "layers",
                "No linked projects.",
                "Projects V2 linked to this repository appear here. Classic projects are not available through the GitHub API.",
            );
        }
        let mut col = Column::new().spacing(10).width(Length::Fill);
        for project in projects {
            let status_field = project_status_field(project);
            let mut head = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("layers", 15.0, c.accent))
                .push(h3(c, project.title.clone()))
                .push(badge(
                    c,
                    if project.closed { "Closed" } else { "Open" },
                    if project.closed { BadgeKind::Purple } else { BadgeKind::Success },
                ))
                .push(hfill());
            if signed_in && !project.closed {
                head = head.push(btn_sm(
                    c,
                    "Add item",
                    Some(Message::Remote(RemoteMsg::ProjectAddStart(project.id.clone()))),
                    ButtonKind::Secondary,
                ));
            }
            head = head.push(link_btn(c, "Open project", Some(Message::OpenUrl(project.url.clone()))));
            let mut inner = Column::new().spacing(8).width(Length::Fill).push(head);
            if let Some(desc) = project.short_description.as_deref().filter(|d| !d.trim().is_empty()) {
                inner = inner.push(muted(c, desc.to_string()));
            }
            if let Some(readme) = project.readme.as_deref().filter(|d| !d.trim().is_empty()) {
                inner = inner.push(markdown_view(c, clip(readme, 1200)));
            }
            if !signed_in {
                inner = inner.push(small(c, "Sign in to add items, move columns and edit project fields."));
            }
            if r.project_busy {
                inner = inner.push(small(c, "Updating project…"));
            }
            if let Some(edit) = r.project_edit.as_ref().filter(|e| e.project_id == project.id) {
                inner = inner.push(project_edit_panel(c, edit));
            }
            if let Some(add) = r.project_add.as_ref().filter(|a| a.project_id == project.id) {
                inner = inner.push(project_add_panel(c, add));
            }
            inner = inner.push(h3(c, format!("Items ({})", project.items.len())));
            if project.items.is_empty() {
                inner = inner.push(small(c, "This project has no items."));
            } else {
                let mut items = Column::new().spacing(8).width(Length::Fill);
                for item in &project.items {
                    let mut rowc = Row::new().spacing(8).align_y(Alignment::Center);
                    if let Some(content) = &item.content {
                        rowc = rowc.push(icons::icon("issue", 13.0, c.text_secondary));
                        if let Some(t) = &content.title {
                            rowc = rowc.push(text(t.clone()).size(13).color(c.text));
                        }
                        if let Some(num) = content.number {
                            rowc = rowc.push(small(c, format!("#{num}")));
                        }
                        if let Some(repo_name) = content.repository.as_ref().map(|x| x.name_with_owner.clone()) {
                            rowc = rowc.push(small(c, repo_name));
                        }
                        if let Some(state_val) = &content.state {
                            rowc = rowc.push(badge(c, state_val.clone(), state_kind(state_val)));
                        }
                        if let Some(url) = &content.url {
                            rowc = rowc.push(hfill());
                            rowc = rowc.push(link_btn(c, "Open", Some(Message::OpenUrl(url.clone()))));
                        }
                    } else {
                        rowc = rowc.push(small(c, "Draft item without linked content"));
                    }
                    let mut item_col = Column::new().spacing(4).width(Length::Fill).push(rowc);
                    // Field values with inline edit controls.
                    let mut field_rows = Column::new().spacing(3).width(Length::Fill);
                    let mut has_fields = false;
                    for field in &project.fields {
                        if field.name.is_empty() {
                            continue;
                        }
                        let editable = signed_in && project_field_editable(field);
                        let value = project_field_value(item, field);
                        if !editable && value.is_empty() {
                            continue;
                        }
                        let mut field_row = Row::new()
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .push(container(small(c, format!("{}: {}", field.name, if value.is_empty() { "—" } else { value.as_str() }))).width(Length::Fill));
                        if editable && !project.closed {
                            let edit = ProjectFieldEdit {
                                project_id: project.id.clone(),
                                item_id: item.id.clone(),
                                field_id: field.id.clone(),
                                field_name: field.name.clone(),
                                data_type: field.data_type.clone(),
                                options: field.options.clone(),
                                value,
                                busy: false,
                                error: None,
                            };
                            field_row = field_row.push(btn_sm(
                                c,
                                "Edit",
                                Some(Message::Remote(RemoteMsg::ProjectEditField(edit))),
                                ButtonKind::Ghost,
                            ));
                        }
                        field_rows = field_rows.push(field_row);
                        has_fields = true;
                    }
                    if has_fields {
                        item_col = item_col.push(field_rows);
                    }
                    // Column/status quick move controls.
                    if signed_in && !project.closed {
                        if let Some(status) = status_field {
                            if !status.options.is_empty() {
                                let current = project_field_value(item, status);
                                let mut move_row = Row::new().spacing(6).align_y(Alignment::Center).push(small(c, "Move:"));
                                for option in &status.options {
                                    if option.name == current || option.id == current {
                                        move_row = move_row.push(badge(c, format!("● {}", option.name), BadgeKind::Accent));
                                    } else {
                                        let msg = if r.project_busy {
                                            None
                                        } else {
                                            Some(Message::Remote(RemoteMsg::ProjectMoveStatus {
                                                project_id: project.id.clone(),
                                                item_id: item.id.clone(),
                                                option_id: option.id.clone(),
                                            }))
                                        };
                                        move_row = move_row.push(btn_sm(c, option.name.as_str(), msg, ButtonKind::Ghost));
                                    }
                                }
                                item_col = item_col.push(move_row);
                            }
                        }
                    }
                    let cc = *c;
                    items = items.push(
                        container(item_col)
                            .padding([6, 8])
                            .width(Length::Fill)
                            .style(move |_t| iced::widget::container::Style {
                                background: Some(Background::Color(cc.input_bg)),
                                border: Border { color: cc.border, width: 1.0, radius: 10.0.into() },
                                ..Default::default()
                            }),
                    );
                }
                inner = inner.push(items);
            }
            col = col.push(card_pad(c, inner));
        }
        col.into()
    });

    let mut outer = Column::new().spacing(12).width(Length::Fill);
    if let Some(err) = &r.project_error {
        outer = outer.push(error_box(c, err.as_str(), None));
    }
    outer.push(list).into()
}

fn project_add_panel<'a>(c: &Colors, add: &'a ProjectAddState) -> El<'a> {
    let cc = *c;
    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("plus", 14.0, c.accent))
        .push(h3(c, "Add item from this repository"))
        .push(hfill())
        .push(btn_sm(
            c,
            "Cancel",
            (!add.busy).then_some(Message::Remote(RemoteMsg::ProjectAddCancel)),
            ButtonKind::Ghost,
        ));
    let mut col = Column::new().spacing(8).width(Length::Fill).push(head);
    if let Some(err) = &add.error {
        col = col.push(error_box(c, err.as_str(), None));
    }
    match &add.candidates {
        Load::Idle | Load::Loading => col = col.push(loading(c, "Loading issues and pull requests…")),
        Load::Failed(e) => col = col.push(error_box(c, e.as_str(), None)),
        Load::Ready(list) => {
            if list.is_empty() {
                col = col.push(small(c, "This repository has no open issues or pull requests to add."));
            } else {
                let options: Vec<ProjectCandidateOpt> = list
                    .iter()
                    .map(|cand| ProjectCandidateOpt {
                        node_id: cand.node_id.clone(),
                        label: format!("{} #{} · {}", if cand.kind == "PullRequest" { "PR" } else { "Issue" }, cand.number, cand.title),
                    })
                    .collect();
                let selected = add
                    .selected
                    .as_ref()
                    .and_then(|id| options.iter().find(|o| &o.node_id == id).cloned());
                let picker = pick(c, options, selected, "Choose an issue or pull request", |o: ProjectCandidateOpt| {
                    Message::Remote(RemoteMsg::ProjectAddSelect(o.node_id))
                });
                let row = Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(container(picker).width(Length::Fill))
                    .push(btn_sm(
                        c,
                        if add.busy { "Adding…" } else { "Add to project" },
                        (!add.busy && add.selected.is_some()).then_some(Message::Remote(RemoteMsg::ProjectAddSubmit)),
                        ButtonKind::Primary,
                    ));
                col = col.push(row);
            }
        }
    }
    container(col)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_t| iced::widget::container::Style {
            background: Some(Background::Color(cc.elevated)),
            border: Border { color: cc.border, width: 1.0, radius: 12.0.into() },
            ..Default::default()
        })
        .into()
}

fn project_edit_panel<'a>(c: &Colors, edit: &'a ProjectFieldEdit) -> El<'a> {
    let cc = *c;
    let kind_label = edit.data_type.replace('_', " ").to_ascii_lowercase();
    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("edit", 14.0, c.accent))
        .push(h3(c, format!("Edit {}", edit.field_name)))
        .push(badge(c, kind_label, BadgeKind::Neutral))
        .push(hfill())
        .push(btn_sm(
            c,
            "Cancel",
            (!edit.busy).then_some(Message::Remote(RemoteMsg::ProjectEditCancel)),
            ButtonKind::Ghost,
        ));
    let mut col = Column::new().spacing(8).width(Length::Fill).push(head);
    if let Some(err) = &edit.error {
        col = col.push(error_box(c, err.as_str(), None));
    }
    let control: El<'a> = match edit.data_type.as_str() {
        "SINGLE_SELECT" => {
            let options: Vec<String> = edit.options.iter().map(|o| o.name.clone()).collect();
            let selected = edit
                .options
                .iter()
                .find(|o| o.id == edit.value || o.name == edit.value)
                .map(|o| o.name.clone())
                .or_else(|| if edit.value.trim().is_empty() { None } else { Some(edit.value.clone()) });
            container(pick(c, options, selected, "Choose an option", |v: String| {
                Message::Remote(RemoteMsg::ProjectEditValue(v))
            }))
            .width(Length::Fixed(280.0))
            .into()
        }
        _ => {
            let placeholder = match edit.data_type.as_str() {
                "NUMBER" => "Number",
                "DATE" => "YYYY-MM-DD",
                _ => "Value",
            };
            container(input(c, placeholder, &edit.value, |v| Message::Remote(RemoteMsg::ProjectEditValue(v))))
                .width(Length::Fixed(320.0))
                .into()
        }
    };
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(control)
        .push(btn_sm(
            c,
            if edit.busy { "Saving…" } else { "Save field" },
            (!edit.busy).then_some(Message::Remote(RemoteMsg::ProjectEditSubmit)),
            ButtonKind::Primary,
        ));
    col = col.push(row);
    col = col.push(small(c, "The field is updated in GitHub with the Projects v2 GraphQL API."));
    container(col)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_t| iced::widget::container::Style {
            background: Some(Background::Color(cc.elevated)),
            border: Border { color: cc.border, width: 1.0, radius: 12.0.into() },
            ..Default::default()
        })
        .into()
}

fn error_row<'a>(c: &Colors, prefix: &str, e: &str) -> El<'a> {
    small(c, format!("{prefix}: {e}"))
}

fn card_state<'a, T, F>(c: &Colors, title: &str, trailing: Option<El<'a>>, load: &'a Load<T>, f: F) -> El<'a>
where
    F: FnOnce(&T) -> El<'a>,
{
    let body: El<'a> = match load {
        Load::Idle => loading(c, "Loading…"),
        Load::Loading => loading(c, "Loading…"),
        Load::Failed(e) => error_row(c, "Could not load", e),
        Load::Ready(v) => f(v),
    };
    section(c, title, trailing, body)
}

fn tab_settings(app: &App) -> El<'_> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let e = &r.edit;
    let repo = r.repo.ready();
    let mut col = Column::new().spacing(14).width(Length::Fill);

    // General settings form (initialized from the loaded repository).
    if e.initialized {
        let form = Column::new()
            .spacing(10)
            .width(Length::Fill)
            .push(field(
                c,
                "Description",
                input(c, "Repository description", &e.description, |v| Message::Remote(RemoteMsg::EditField(v))),
            ))
            .push(field(
                c,
                "Homepage",
                input(c, "https://example.com", &e.homepage, |v| Message::Remote(RemoteMsg::EditHomepage(v))),
            ))
            .push(field(
                c,
                "Topics (comma separated)",
                input(c, "rust, github, desktop", &e.topics, |v| Message::Remote(RemoteMsg::EditTopics(v))),
            ))
            .push(field(
                c,
                "Default branch",
                input(c, "main", &e.default_branch, |v| Message::Remote(RemoteMsg::EditDefaultBranch(v))),
            ))
            .push(h3(c, "Features"))
            .push(toggle_row(c, "Issues", e.has_issues, |b| Message::Remote(RemoteMsg::EditHasIssues(b))))
            .push(toggle_row(c, "Wiki", e.has_wiki, |b| Message::Remote(RemoteMsg::EditHasWiki(b))))
            .push(toggle_row(c, "Projects", e.has_projects, |b| Message::Remote(RemoteMsg::EditHasProjects(b))))
            .push(toggle_row(c, "Discussions", e.has_discussions, |b| Message::Remote(RemoteMsg::EditHasDiscussions(b))))
            .push(h3(c, "Merge options"))
            .push(toggle_row(c, "Allow squash merging", e.allow_squash_merge, |b| Message::Remote(RemoteMsg::EditAllowSquash(b))))
            .push(toggle_row(c, "Allow merge commits", e.allow_merge_commit, |b| Message::Remote(RemoteMsg::EditAllowMerge(b))))
            .push(toggle_row(c, "Allow rebase merging", e.allow_rebase_merge, |b| Message::Remote(RemoteMsg::EditAllowRebase(b))))
            .push(toggle_row(c, "Delete head branches after merge", e.delete_branch_on_merge, |b| {
                Message::Remote(RemoteMsg::EditDeleteBranchOnMerge(b))
            }))
            .push(
                Row::new().align_y(Alignment::Center).push(btn_icon(
                    c,
                    "save",
                    Some(if r.saving { "Saving…" } else { "Save changes" }),
                    (signed_in && !r.saving).then_some(Message::Remote(RemoteMsg::SaveRepo)),
                    ButtonKind::Primary,
                )),
            );
        col = col.push(section(c, "General", None, form.into()));
    } else {
        col = col.push(section(c, "General", None, loading(c, "Loading repository settings…")));
    }

    // Danger zone.
    let archived = repo.map(|x| x.archived).unwrap_or(false);
    let danger = Column::new()
        .spacing(8)
        .width(Length::Fill)
        .push(muted(
            c,
            "Archiving makes the repository read-only. Transferring moves it to another owner. Deleting removes it permanently.",
        ))
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(btn(
                    c,
                    if archived { "Unarchive repository" } else { "Archive repository" },
                    (signed_in && repo.is_some()).then_some(Message::Remote(RemoteMsg::ArchiveToggle)),
                    ButtonKind::Secondary,
                ))
                .push(btn(
                    c,
                    "Transfer…",
                    signed_in.then_some(Message::Remote(RemoteMsg::TransferRepo)),
                    ButtonKind::Secondary,
                ))
                .push(btn(
                    c,
                    "Delete repository",
                    signed_in.then_some(Message::Remote(RemoteMsg::DeleteRepo)),
                    ButtonKind::Danger,
                )),
        );
    col = col.push(section(c, "Danger zone", None, danger.into()));

    // Collaborators.
    col = col.push(card_state(c, "Collaborators", None, &r.collaborators, |list| {
        if list.is_empty() {
            return small(c, "No collaborators were returned for this repository.");
        }
        let mut rows = Column::new().spacing(6).width(Length::Fill);
        for collab in list {
            let role = collab.role_name.clone().unwrap_or_else(|| "collaborator".into());
            let rowc = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(avatar(c, &collab.login, 24.0))
                .push(body(c, collab.login.clone()))
                .push(badge(c, role, BadgeKind::Accent))
                .push(hfill())
                .push(link_btn(c, "Profile", Some(Message::OpenUrl(collab.html_url.clone()))));
            rows = rows.push(rowc);
        }
        rows.into()
    }));

    // Webhooks.
    let new_webhook = signed_in.then(|| {
        btn_sm(
            c,
            "New webhook",
            Some(Message::Remote(RemoteMsg::NewWebhook)),
            ButtonKind::Secondary,
        )
    });
    col = col.push(card_state(c, "Webhooks", new_webhook, &r.webhooks, |list| {
        if list.is_empty() {
            return small(c, "No webhooks are configured for this repository.");
        }
        let mut rows = Column::new().spacing(6).width(Length::Fill);
        for hook in list {
            let url = hook.config.url.clone().unwrap_or_else(|| "(no URL)".into());
            let mut content = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("link", 14.0, c.accent))
                .push(text(url).size(12.5).color(c.text).font(MONO))
                .push(badge(
                    c,
                    if hook.active { "Active" } else { "Inactive" },
                    if hook.active { BadgeKind::Success } else { BadgeKind::Neutral },
                ));
            if !hook.events.is_empty() {
                content = content.push(small(c, hook.events.join(", ")));
            }
            content = content.push(hfill());
            if signed_in {
                content = content.push(btn_sm(
                    c,
                    "Ping",
                    Some(Message::Remote(RemoteMsg::PingWebhook(hook.id))),
                    ButtonKind::Ghost,
                ));
                content = content.push(btn_sm(
                    c,
                    "Delete",
                    Some(Message::Remote(RemoteMsg::DeleteWebhook(hook.id))),
                    ButtonKind::Danger,
                ));
            }
            rows = rows.push(content);
        }
        rows.into()
    }));

    // Deploy keys.
    let new_key = signed_in.then(|| {
        btn_sm(
            c,
            "Add deploy key",
            Some(Message::Remote(RemoteMsg::NewDeployKey)),
            ButtonKind::Secondary,
        )
    });
    col = col.push(card_state(c, "Deploy keys", new_key, &r.deploy_keys, |list| {
        if list.is_empty() {
            return small(c, "No deploy keys are configured for this repository.");
        }
        let mut rows = Column::new().spacing(6).width(Length::Fill);
        for key in list {
            let fp = clip(key.key.trim(), 48).to_string();
            let content = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("key", 14.0, c.accent))
                .push(body(c, key.title.clone()))
                .push(text(format!("{fp}…")).size(12).color(c.text_muted).font(MONO))
                .push(badge(
                    c,
                    if key.read_only { "Read-only" } else { "Read/write" },
                    if key.read_only { BadgeKind::Neutral } else { BadgeKind::Warning },
                ))
                .push(hfill())
                .push(btn_sm(
                    c,
                    "Delete",
                    signed_in.then_some(Message::Remote(RemoteMsg::DeleteDeployKey(key.id))),
                    ButtonKind::Danger,
                ));
            rows = rows.push(content);
        }
        rows.into()
    }));

    // Actions secrets.
    let new_secret = signed_in.then(|| {
        btn_sm(
            c,
            "New secret",
            Some(Message::Remote(RemoteMsg::NewSecret)),
            ButtonKind::Secondary,
        )
    });
    col = col.push(card_state(
        c,
        "Actions secrets",
        new_secret,
        &r.secrets,
        |list| {
            if list.is_empty() {
                return small(c, "No Actions secrets are stored for this repository.");
            }
            let mut rows = Column::new().spacing(6).width(Length::Fill);
            for secret in list {
                let updated = time_label(secret.updated_at.as_deref().or(secret.created_at.as_deref()));
                let mut content = Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon("lock", 14.0, c.accent))
                    .push(text(secret.name.clone()).size(12.5).color(c.text).font(MONO));
                if !updated.is_empty() {
                    content = content.push(small(c, format!("Updated {updated}")));
                }
                content = content.push(hfill());
                content = content.push(btn_sm(
                    c,
                    "Delete",
                    signed_in.then_some(Message::Remote(RemoteMsg::DeleteSecret(secret.name.clone()))),
                    ButtonKind::Danger,
                ));
                rows = rows.push(content);
            }
            rows.into()
        },
    ));

    // Actions variables.
    let new_variable = signed_in.then(|| {
        btn_sm(
            c,
            "New variable",
            Some(Message::Remote(RemoteMsg::NewVariable)),
            ButtonKind::Secondary,
        )
    });
    col = col.push(card_state(
        c,
        "Actions variables",
        new_variable,
        &r.variables,
        |list| {
            if list.is_empty() {
                return small(c, "No Actions variables are stored for this repository.");
            }
            let mut rows = Column::new().spacing(6).width(Length::Fill);
            for var in list {
                let updated = time_label(var.updated_at.as_deref().or(var.created_at.as_deref()));
                let mut content = Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon("command", 14.0, c.accent))
                    .push(text(var.name.clone()).size(12.5).color(c.text).font(MONO))
                    .push(text(clip(var.value.trim(), 60).to_string()).size(12.5).color(c.text_secondary).font(MONO));
                if !updated.is_empty() {
                    content = content.push(small(c, format!("Updated {updated}")));
                }
                content = content.push(hfill());
                if signed_in {
                    content = content.push(btn_sm(
                        c,
                        "Edit",
                        Some(Message::Remote(RemoteMsg::EditVariable(var.name.clone(), var.value.clone()))),
                        ButtonKind::Ghost,
                    ));
                    content = content.push(btn_sm(
                        c,
                        "Delete",
                        Some(Message::Remote(RemoteMsg::DeleteVariable(var.name.clone()))),
                        ButtonKind::Danger,
                    ));
                }
                rows = rows.push(content);
            }
            rows.into()
        },
    ));

    col.into()
}

// =========================================================================
// Overlays: file view / editor and commit detail
// =========================================================================

/// Returns the active file or commit detail overlay, if any.
pub fn overlay(app: &App) -> Option<El<'_>> {
    if let Some(cd) = &app.remote.commit_detail {
        return Some(commit_overlay(app, cd));
    }
    if let Some(fv) = &app.remote.file_view {
        return Some(file_overlay(app, fv));
    }
    None
}

fn full_page<'a>(c: &Colors, head: El<'a>, body: El<'a>) -> El<'a> {
    let cc = *c;
    container(
        Column::new()
            .spacing(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .push(container(head).padding(iced::Padding { top: 18.0, right: 24.0, bottom: 10.0, left: 24.0 }).width(Length::Fill))
            .push(scroll(
                c,
                container(body).padding(iced::Padding { top: 8.0, right: 24.0, bottom: 24.0, left: 24.0 }).width(Length::Fill),
            )),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_t| style::app_bg(&cc))
    .into()
}

fn raw_url(repo: &Repo, git_ref: &str, path: &str) -> String {
    format!("{}/raw/{}/{}", repo.html_url.trim_end_matches('/'), git_ref, path)
}

fn blob_url(repo: &Repo, git_ref: &str, path: &str) -> String {
    format!("{}/blob/{}/{}", repo.html_url.trim_end_matches('/'), git_ref, path)
}

fn file_overlay<'a>(app: &'a App, fv: &'a RemoteFileView) -> El<'a> {
    let c = &app.colors;
    let r = &app.remote;
    let signed_in = app.signed_in();
    let repo = r.repo.ready();
    let git_ref = fv
        .from_commit
        .clone()
        .or_else(|| r.current_ref.clone())
        .or_else(|| repo.map(|x| x.default_branch.clone()))
        .unwrap_or_else(|| "HEAD".into());
    let is_text = matches!(fv.content, RemoteFileContent::Text { .. });

    // Header.
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icon_btn(c, "chevron-left", Some(Message::Remote(RemoteMsg::CloseFile)), ButtonKind::Ghost))
        .push(icons::icon("file", 17.0, c.accent))
        .push(h2(c, fv.path.clone()));
    if !fv.language.is_empty() {
        head = head.push(badge(c, fv.language.clone(), BadgeKind::Accent));
    }
    head = head.push(badge(c, short(&fv.sha), BadgeKind::Neutral));
    head = head.push(small(c, format_bytes(fv.size)));
    if let Some(fc) = &fv.from_commit {
        head = head.push(badge(c, format!("at {}", short(fc)), BadgeKind::Info));
    }
    head = head.push(hfill());
    if let Some(repo) = repo {
        head = head.push(btn_icon(
            c,
            "external",
            Some("GitHub"),
            Some(Message::OpenUrl(blob_url(
                repo,
                fv.from_commit.as_deref().unwrap_or(&git_ref),
                &fv.path,
            ))),
            ButtonKind::Ghost,
        ));
        head = head.push(btn_icon(
            c,
            "download",
            Some("Raw"),
            Some(Message::OpenUrl(raw_url(repo, fv.from_commit.as_deref().unwrap_or(&git_ref), &fv.path))),
            ButtonKind::Ghost,
        ));
    }
    if let RemoteFileContent::Text { raw, .. } = &fv.content {
        head = head.push(btn_icon(
            c,
            "copy",
            Some("Copy"),
            Some(Message::Command(CommandId::CopyText(format!("contents of {}", fv.path), raw.clone()))),
            ButtonKind::Ghost,
        ));
    }
    head = head.push(btn_icon(
        c,
        "clock",
        Some("History"),
        Some(Message::Remote(RemoteMsg::ToggleHistory)),
        if fv.show_history { ButtonKind::Primary } else { ButtonKind::Secondary },
    ));

    // Action bar: view actions or edit controls.
    let actions_row: Option<El<'a>> = if fv.editing {
        Some(
            Column::new()
                .spacing(8)
                .width(Length::Fill)
                .push(field(
                    c,
                    "Commit message",
                    input(
                        c,
                        "Update file",
                        &fv.commit_message,
                        |v| Message::Remote(RemoteMsg::EditCommitMessage(v)),
                    ),
                ))
                .push(field(
                    c,
                    "File contents (quick edit)",
                    input(c, "File contents", &fv.edit_buffer, |v| Message::Remote(RemoteMsg::EditBuffer(v))),
                ))
                .push(help(
                    c,
                    "Quick edit treats the file as one line of text. For large or multi-line source files, clone the repository and edit it with the local editor, then push the commit.",
                ))
                .push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(btn_icon(
                            c,
                            "save",
                            Some(if fv.saving { "Committing…" } else { "Commit changes" }),
                            (signed_in && !fv.saving).then_some(Message::Remote(RemoteMsg::SaveRemoteFile)),
                            ButtonKind::Primary,
                        ))
                        .push(btn(
                            c,
                            "Cancel",
                            Some(Message::Remote(RemoteMsg::CancelEditFile)),
                            ButtonKind::Secondary,
                        )),
                )
                .into(),
        )
    } else if is_text {
        let mut rowc = Row::new().spacing(8).align_y(Alignment::Center);
        rowc = rowc.push(btn_icon(
            c,
            "edit",
            Some("Edit"),
            signed_in.then_some(Message::Remote(RemoteMsg::StartEditFile)),
            ButtonKind::Secondary,
        ));
        rowc = rowc.push(btn_icon(
            c,
            "trash",
            Some("Delete file"),
            signed_in.then_some(Message::Remote(RemoteMsg::DeleteFile)),
            ButtonKind::Danger,
        ));
        Some(rowc.into())
    } else {
        None
    };

    // Content body.
    let content: El<'a> = match &fv.content {
        RemoteFileContent::Loading => loading(c, "Loading file contents…"),
        RemoteFileContent::Failed(e) => error_box(
            c,
            e,
            Some(Message::Remote(RemoteMsg::OpenFile {
                path: fv.path.clone(),
                sha: fv.sha.clone(),
                size: fv.size,
                from_commit: fv.from_commit.clone(),
            })),
        ),
        RemoteFileContent::Binary { size } => empty(
            c,
            "file",
            "Binary file",
            &format!("This file is {} and cannot be shown as text.", format_bytes(*size)),
        ),
        RemoteFileContent::Image { data, mime } => {
            let viewer = image(Handle::from_bytes(data.clone()))
                .content_fit(ContentFit::Contain)
                .width(Length::Fill)
                .height(Length::Fixed(520.0));
            Column::new()
                .spacing(8)
                .align_x(Alignment::Center)
                .push(badge(c, mime.clone(), BadgeKind::Neutral))
                .push(viewer)
                .into()
        }
        RemoteFileContent::Text { lines, .. } => {
            let mut col = Column::new().spacing(12).width(Length::Fill);
            if let Some(rowc) = actions_row {
                col = col.push(rowc);
            }
            col = col.push(code_view(c, lines));
            col.into()
        }
    };

    let mut body = Column::new().spacing(12).width(Length::Fill);
    if let Some(err) = &fv.error {
        body = body.push(error_box(c, err, None));
    }
    body = body.push(content);

    if fv.show_history {
        body = body.push(section(
            c,
            "File history",
            None,
            state(c, &fv.history, |commits| {
                if commits.is_empty() {
                    return small(c, "No commits found for this file.");
                }
                let mut col = Column::new().spacing(2).width(Length::Fill);
                for commit in commits {
                    let rowc = commit_content(c, commit);
                    col = col.push(row_button(c, rowc, Message::Remote(RemoteMsg::OpenCommit(commit.sha.clone()))));
                }
                col.into()
            }),
        ));
    }

    full_page(c, head.into(), body.into())
}

fn code_view<'a>(c: &Colors, lines: &'a [Vec<crate::syntax::StyledSpan>]) -> El<'a> {
    let cc = *c;
    if lines.is_empty() {
        return card_pad(c, small(c, "This file is empty."));
    }
    let mut col = Column::new().spacing(0).width(Length::Fill);
    for (idx, spans) in lines.iter().enumerate() {
        let mut line = Row::new().spacing(0).align_y(Alignment::Center);
        line = line.push(
            container(text(format!("{:>5}", idx + 1)).size(12).color(cc.text_muted).font(MONO))
                .padding(iced::Padding { top: 0.0, right: 14.0, bottom: 0.0, left: 10.0 }),
        );
        if spans.is_empty() {
            line = line.push(text(" ".to_string()).size(12.5).font(MONO));
        } else {
            for span in spans {
                line = line.push(text(span.text.clone()).size(12.5).color(span.color).font(MONO));
            }
        }
        col = col.push(line);
    }
    container(col)
        .width(Length::Fill)
        .padding([8, 0])
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(cc.input_bg)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 12.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn diff_line<'a>(s: String, fg: Color, bg: Option<Color>) -> El<'a> {
    container(text(s).size(12).color(fg).font(MONO))
        .width(Length::Fill)
        .padding([0, 10])
        .style(move |_t| container::Style {
            background: bg.map(iced::Background::Color),
            ..container::Style::default()
        })
        .into()
}

fn diff_view<'a>(c: &Colors, diff: &'a FileDiff) -> El<'a> {
    let cc = *c;
    if diff.binary {
        return small(c, "Binary file: no text diff is available.");
    }
    if diff.hunks.is_empty() {
        return small(c, "No textual changes in this file.");
    }
    let mut col = Column::new().spacing(0).width(Length::Fill);
    for hunk in &diff.hunks {
        let hdr = format!(
            "@@ -{},{} +{},{} @@ {}",
            hunk.old_start, hunk.old_count, hunk.new_start, hunk.new_count, hunk.header
        );
        col = col.push(diff_line(hdr, c.hunk_fg, Some(c.hunk_bg)));
        for line in &hunk.lines {
            let (prefix, fg, bg) = match line.kind {
                DiffLineKind::Add => ("+", c.add_fg, Some(c.add_bg)),
                DiffLineKind::Del => ("-", c.del_fg, Some(c.del_bg)),
                DiffLineKind::Context => (" ", c.text, None),
                DiffLineKind::NoNewline => ("\\", c.text_muted, None),
            };
            col = col.push(diff_line(format!("{prefix}{}", line.content), fg, bg));
        }
    }
    container(col)
        .width(Length::Fill)
        .padding([6, 0])
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(cc.input_bg)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 12.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn commit_overlay<'a>(app: &'a App, cd: &'a RemoteCommitDetail) -> El<'a> {
    let c = &app.colors;
    let repo = app.remote.repo.ready();

    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icon_btn(c, "chevron-left", Some(Message::Remote(RemoteMsg::CloseCommit)), ButtonKind::Ghost))
        .push(icons::icon("commit", 17.0, c.accent))
        .push(h2(c, format!("Commit {}", short(&cd.sha))));
    if let Some(commit) = &cd.commit {
        if commit.parents.len() > 1 {
            head = head.push(badge(c, "merge commit", BadgeKind::Purple));
        }
        head = head.push(hfill());
        head = head.push(btn_icon(
            c,
            "external",
            Some("GitHub"),
            Some(Message::OpenUrl(commit.html_url.clone())),
            ButtonKind::Ghost,
        ));
    } else {
        head = head.push(hfill());
    }
    let _ = repo;
    head = head.push(icon_btn(c, "x", Some(Message::Remote(RemoteMsg::CloseCommit)), ButtonKind::Ghost));

    let mut details = Column::new().spacing(12).width(Length::Fill);
    if cd.loading {
        details = details.push(loading(c, "Loading commit…"));
    } else if let Some(e) = &cd.error {
        details = details.push(error_box(c, e, None));
    }
    if let Some(commit) = &cd.commit {
        let mut info = Column::new().spacing(8).width(Length::Fill);
        info = info.push(h2(c, commit.summary().to_string()));
        let extra = commit.body();
        if !extra.is_empty() {
            info = info.push(para(c, extra));
        }
        let author_name = commit.commit.author.name.clone();
        let author_when = time_label(Some(&commit.commit.author.date));
        let mut meta = Row::new().spacing(8).align_y(Alignment::Center);
        meta = meta.push(avatar(c, &author_name, 26.0));
        meta = meta.push(body(c, author_name.clone()));
        if !commit.commit.author.email.is_empty() {
            meta = meta.push(small(c, format!("<{}>", commit.commit.author.email)));
        }
        if !author_when.is_empty() {
            meta = meta.push(small(c, author_when));
        }
        if let Some(stats) = &commit.stats {
            meta = meta.push(badge(c, format!("+{}", stats.additions), BadgeKind::Success));
            meta = meta.push(badge(c, format!("-{}", stats.deletions), BadgeKind::Danger));
        }
        info = info.push(meta);
        if commit.commit.committer.name != author_name || commit.commit.committer.email != commit.commit.author.email {
            let cwhen = time_label(Some(&commit.commit.committer.date));
            let mut line = format!("Committed by {}", commit.commit.committer.name);
            if !commit.commit.committer.email.is_empty() {
                line.push_str(&format!(" <{}>", commit.commit.committer.email));
            }
            if !cwhen.is_empty() {
                line.push_str(&format!(" · {cwhen}"));
            }
            info = info.push(small(c, line));
        }
        if !commit.sha.is_empty() {
            info = info.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(small(c, "SHA"))
                    .push(text(commit.sha.clone()).size(12).color(c.text_secondary).font(MONO))
                    .push(btn_sm(
                        c,
                        "Copy SHA",
                        Some(Message::Command(CommandId::CopyText("commit SHA".into(), commit.sha.clone()))),
                        ButtonKind::Ghost,
                    )),
            );
        }
        details = details.push(card_pad(c, info));
    }

    if !cd.diffs.is_empty() {
        for diff in &cd.diffs {
            let path = diff.display_path().to_string();
            let mut head_row = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("file", 14.0, c.accent))
                .push(text(path).size(12.5).color(c.text).font(MONO));
            if diff.is_new() {
                head_row = head_row.push(badge(c, "added", BadgeKind::Success));
            }
            if diff.is_deleted() {
                head_row = head_row.push(badge(c, "deleted", BadgeKind::Danger));
            }
            if let Some(old) = diff.old_path.as_deref() {
                if diff.new_path.as_deref() != Some(old) {
                    head_row = head_row.push(small(c, format!("renamed from {old}")));
                }
            }
            if !diff.binary {
                head_row = head_row.push(small(c, format!("+{}", diff.additions)));
                head_row = head_row.push(small(c, format!("-{}", diff.deletions)));
            }
            let card_body = Column::new().spacing(8).width(Length::Fill).push(head_row).push(diff_view(c, diff));
            details = details.push(card_pad(c, card_body));
        }
    } else if !cd.loading && cd.error.is_none() && cd.commit.is_some() {
        details = details.push(small(c, "This commit reports no file changes."));
    }

    full_page(c, head.into(), details.into())
}

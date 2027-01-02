//! Application shell: in-app header (the window uses native Windows decorations and
//! controls), sidebar navigation, status bar, toast layer and screen dispatch. Every screen
//! is rendered by its own module and composed here.

use crate::app::App;
use crate::github;
use crate::message::Message;
use crate::state::{LoginMsg, PaletteMsg, Route, SettingsMsg};
use crate::theme::Colors;
use crate::ui::common::{self, hfill, icon_btn, icons, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::ui::{
    actions, activity, branches, cloudflare, compare, dashboard, editor, git_history, history, issues, local, login, modals,
    notifications, palette, ports, pulls, remote, repos, search, settings, social, stashes, templates, terminal, tutorial,
    workspace,
};
use iced::widget::{button, container, opaque, row, stack, Column, Row, Space};
use iced::{Alignment, Color, Length, Padding};

const TITLEBAR_H: f32 = 52.0;
const STATUSBAR_H: f32 = 24.0;

/// Root view: main window layers plus overlays (palette, modal, toasts).
pub fn view(app: &App) -> El<'_> {
    // Drives subtle motion (loading dots) without any extra subscriptions.
    common::set_tick(app.tick_count);
    // Overlay visibility for this frame: backdrop fade + panel slide while opening or closing.
    let modal_vis = app.anim.modal_visibility(app.modal.is_some());
    let palette_vis = app.anim.palette_visibility(app.palette.open);
    common::set_overlay_visibility(modal_vis, palette_vis);

    let mut layers: Vec<El<'_>> = vec![main(app)];
    if let Some(p) = palette::view(app) {
        layers.push(p);
    }
    if let Some(m) = modals::view(app) {
        layers.push(m);
    }
    if let Some(t) = tutorial::view(app) {
        layers.push(t);
    }
    if !app.toasts.is_empty() {
        layers.push(toasts(app));
    }
    stack(layers).width(Length::Fill).height(Length::Fill).into()
}

fn main(app: &App) -> El<'_> {
    // The sign-in screen is a quiet, full-window canvas like the website, with no in-app
    // header or status bar around it. The native Windows title bar stays for window controls.
    if !app.signed_in() && !app.login.guest {
        return container(login::view(app))
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    }
    let content = screen(app);
    let body: El<'_> = if app.sidebar_visible {
        row(vec![sidebar(app), container(faded_screen(app, content)).width(Length::Fill).height(Length::Fill).into()])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        faded_screen(app, content)
    };
    let mut column = Column::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(titlebar(app));
    if let Some(progress) = &app.chain_push {
        column = column.push(chain_push_bar(app, progress));
    }
    column.push(body).push(statusbar(app)).into()
}

/// Slim progress strip shown under the header while chain pushing uploads a giant commit.
fn chain_push_bar<'a>(app: &'a App, progress: &'a crate::git::ChainPushProgress) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let pct = progress.percent();
    let bar = iced::widget::progress_bar(0.0..=1.0, progress.fraction())
        .height(Length::Fixed(8.0))
        .style(move |_t| style::progress_style(&cc));
    container(
        Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(icons::icon("upload", 14.0, c.accent))
            .push(text(progress.label()).size(12.0).color(c.text).font(common_bold()))
            .push(container(bar).width(Length::Fill))
            .push(text(format!("{pct}%")).size(12.0).color(c.text_secondary).font(common_bold())),
    )
    .width(Length::Fill)
    .padding([7, 14])
    .style(move |_t| container::Style {
        background: Some(iced::Background::Color(cc.surface)),
        border: iced::Border { color: cc.border, width: 1.0, radius: 0.0.into() },
        ..container::Style::default()
    })
    .into()
}

/// Puts a short background-coloured veil over newly opened screen content so it fades in.
/// The veil has no interactive widget, so it never blocks clicks.
fn faded_screen<'a>(app: &'a App, content: El<'a>) -> El<'a> {
    let fade = 1.0 - crate::anim::opening(app.anim.route_enter, crate::anim::DUR_SCREEN_FADE);
    if fade <= 0.01 {
        return content;
    }
    let cc = app.colors;
    let veil = container(Space::new(Length::Fill, Length::Fill)).style(move |_t| container::Style {
        background: Some(iced::Background::Color(Color { a: fade * 0.9, ..cc.bg })),
        ..container::Style::default()
    });
    stack(vec![content, veil.into()]).width(Length::Fill).height(Length::Fill).into()
}

// ---------- In-app header (native Windows title bar is used for window controls) ----------

/// Material 3-style top app bar: a clickable brand home button, history back, a pill
/// search field, a tonal Commands button, and round utility icons.
fn titlebar<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let home_active = matches!(app.route, Route::Dashboard);

    let mut bar = Row::new()
        .height(TITLEBAR_H)
        .align_y(Alignment::Center)
        .spacing(6)
        .padding([0, 12]);

    let mut brand = Row::new().spacing(8).align_y(Alignment::Center).push(common::brand_logo_for(c.is_dark, 24.0));
    if app.sidebar_visible {
        brand = brand.push(text("Patchwork".to_string()).size(14.5).color(c.text).font(common_bold()));
    }
    bar = bar.push(
        button(brand)
            .padding([6, if app.sidebar_visible { 10 } else { 8 }])
            .style(move |t, s| style::titlebar_icon_button(&cc, home_active)(t, s))
            .on_press(Message::Nav(Route::Dashboard)),
    );

    // With the sidebar hidden the top bar keeps the layout compact: the brand collapses to
    // its logo, the sidebar button restores navigation, then Back, then the screen name.
    if !app.sidebar_visible && !matches!(app.route, Route::Dashboard) {
        bar = bar.push(common::icon_btn_tip(
            c,
            "fa-table-columns",
            "Show sidebar (Ctrl+B)",
            Some(Message::SidebarToggle),
            ButtonKind::Ghost,
        ));
    }

    if !app.route_history.is_empty() {
        bar = bar.push(common::icon_btn_tip(
            c,
            "chevron-left",
            "Back (Alt+Left)",
            Some(Message::NavBack),
            ButtonKind::Ghost,
        ));
    }

    if !app.sidebar_visible && !matches!(app.route, Route::Dashboard) {
        let title = truncate_label(&app.route.title(), 20);
        bar = bar.push(icons::icon("chevron-right", 14.0, c.text_muted));
        bar = bar.push(text(title).size(13.5).color(c.text).font(common_bold()));
    }

    bar = bar.push(container(Space::new(Length::Fill, Length::Shrink)).width(Length::Fill));

    if app.signed_in() {
        bar = bar.push(
            container(common::search_bar(
                c,
                "Search GitHub…",
                &app.global_search,
                Message::GlobalSearchChanged,
                Some(Message::GlobalSearchSubmit),
            ))
            .width(Length::Fixed(260.0)),
        );
    }

    bar = bar.push(common::btn_icon(
        c,
        "command",
        Some("Commands"),
        Some(Message::Palette(PaletteMsg::Open)),
        ButtonKind::Secondary,
    ));

    if let Some(info) = app.update.available_update() {
        let version = info.version.clone();
        let busy = app.update.downloading || app.update.installing;
        let label = if app.update.downloading {
            "Downloading update…".to_string()
        } else if app.update.installing {
            "Installing update…".to_string()
        } else {
            format!("Update {version}")
        };
        let cc = *c;
        let inner = Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(icons::icon("download", 14.0, cc.accent))
            .push(text(label).size(12.5).color(cc.text).font(common_bold()))
            .push(common::badge(c, "New", BadgeKind::Accent));
        let update_btn: El<'_> = button(inner)
            .padding([5, 10])
            .style(move |t, s| style::button_style(&cc, ButtonKind::Secondary)(t, s))
            .on_press_maybe(if busy { None } else { Some(Message::SettingsUi(SettingsMsg::InstallUpdate)) })
            .into();
        bar = bar.push(common::tip(
            c,
            update_btn,
            format!("Patchwork {version} is available. Click to install the update."),
        ));
    }

    if app.signed_in() {
        bar = bar.push(common::icon_btn_tip(
            c,
            "fa-bell",
            "Notifications",
            Some(Message::Nav(Route::Notifications)),
            ButtonKind::Ghost,
        ));
        if app.unread_notifications > 0 {
            bar = bar.push(common::badge(c, app.unread_notifications.to_string(), BadgeKind::Accent));
        }
        if let Some(acc) = &app.active_account {
            let login = acc.login.clone();
            let profile_btn: El<'_> = button(common::avatar_img(app, &acc.avatar_url, &acc.login, 26.0))
                .padding(3)
                .style(move |t, s| style::pill_button(&cc, false)(t, s))
                .on_press(Message::Nav(Route::Profile { login: login.clone() }))
                .into();
            bar = bar.push(common::tip(c, profile_btn, format!("@{} · Open profile", acc.login)));
        }
    } else {
        // Guest mode: show the current mode and a direct way back to the sign-in screen.
        bar = bar.push(common::badge(c, "Guest", BadgeKind::Neutral));
        bar = bar.push(common::btn_icon(
            c,
            "fa-user",
            Some("Sign in"),
            Some(Message::Login(LoginMsg::BackToLogin)),
            ButtonKind::Secondary,
        ));
    }

    container(bar)
        .width(Length::Fill)
        .height(TITLEBAR_H)
        .style(move |_t| style::titlebar(&cc))
        .into()
}

fn common_bold() -> iced::Font {
    iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT }
}

fn truncate_label(label: &str, max_chars: usize) -> String {
    if label.chars().count() > max_chars {
        let mut out: String = label.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    } else {
        label.to_string()
    }
}

// ---------- Sidebar ----------

fn sidebar<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let width = app.settings.sidebar_width.clamp(180.0, 420.0);

    let mut nav = Column::new().spacing(2).padding([8, 10]).width(Length::Fill);
    // Navigation drawer: related screens share one destination and switch with the tab strip
    // above the screen. Secondary routes stay reachable from the palette and shortcuts.
    nav = nav.push(nav_item(app, "Home", "fa-house", Route::Dashboard, None));
    nav = nav.push(sidebar_label(c, "GitHub"));
    nav = nav.push(nav_item_group(app, "Repositories", "fa-folder-tree", Route::Repositories, "repos", None));
    nav = nav.push(nav_item_group(app, "Issues & PRs", "fa-code-pull-request", Route::Issues, "issues", None));
    nav = nav.push(nav_item(app, "Actions", "fa-play", Route::Actions, None));
    nav = nav.push(nav_item(app, "Notifications", "fa-bell", Route::Notifications, Some(app.unread_notifications)));

    nav = nav.push(sidebar_label(c, "Local"));
    nav = nav.push(nav_item_group(app, "Changes", "fa-code-commit", Route::Local, "changes", None));
    nav = nav.push(nav_item_group(app, "History", "fa-clock-rotate-left", Route::History, "history", None));
    nav = nav.push(nav_item(app, "Workspace", "fa-table-columns", Route::Workspace, None));

    nav = nav.push(sidebar_label(c, "Tools"));
    nav = nav.push(nav_item(app, "Editor", "fa-pen-to-square", Route::Editor, None));
    nav = nav.push(nav_item(app, "Terminal", "fa-terminal", Route::Terminal, None));
    nav = nav.push(nav_item(app, "Ports & tunnels", "fa-network-wired", Route::Ports, None));
    nav = nav.push(nav_item(app, "Cloudflare", "fa-cloud", Route::Cloudflare, None));

    let scroll = iced::widget::scrollable(nav)
        .style(move |_t, _s| style::scrollable_style(&cc))
        .height(Length::Fill);

    // The footer keeps Settings and a compact sidebar toggle in one predictable place.
    let collapse = common::tip(
        c,
        icon_btn(c, "fa-table-columns", Some(Message::SidebarToggle), ButtonKind::Ghost),
        "Hide sidebar (Ctrl+B)",
    );
    let footer = Column::new()
        .spacing(4)
        .padding(Padding { top: 6.0, bottom: 8.0, left: 10.0, right: 10.0 })
        .push(container(Space::new(Length::Fill, Length::Fixed(1.0))).width(Length::Fill).style(move |_t| style::divider(&cc)))
        .push(
            Row::new()
                .spacing(4)
                .align_y(Alignment::Center)
                .push(container(nav_item(app, "Settings", "fa-gear", Route::Settings, None)).width(Length::Fill))
                .push(collapse),
        );

    container(
        Column::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .push(container(scroll).height(Length::Fill))
            .push(footer),
    )
    .width(Length::Fixed(width))
    .height(Length::Fill)
    .style(move |_t| style::sidebar(&cc))
    .into()
}

fn sidebar_label<'a>(c: &Colors, label: &str) -> El<'a> {
    container(text(label.to_uppercase()).size(10.5).color(c.text_muted).font(common_bold()))
        .padding(Padding { top: 8.0, bottom: 3.0, left: 12.0, right: 8.0 })
        .width(Length::Fill)
        .into()
}

/// Groups routes under one sidebar destination. The tab strip in `screen` switches between
/// the routes in a group, so the sidebar stays short without removing any screen.
fn route_group(route: &Route) -> Option<&'static str> {
    match route {
        Route::Repositories | Route::Templates | Route::RemoteRepo { .. } => Some("repos"),
        Route::Issues | Route::Pulls => Some("issues"),
        Route::Local | Route::Branches | Route::Stashes => Some("changes"),
        Route::History | Route::Compare | Route::GitHistory => Some("history"),
        _ => None,
    }
}

fn nav_item_group<'a>(app: &'a App, label: &str, icon_name: &str, route: Route, group: &'static str, badge: Option<usize>) -> El<'a> {
    nav_item_inner(app, label, icon_name, route, Some(group), badge)
}

fn nav_item<'a>(app: &'a App, label: &str, icon_name: &str, route: Route, badge: Option<usize>) -> El<'a> {
    nav_item_inner(app, label, icon_name, route, None, badge)
}

fn nav_item_inner<'a>(app: &'a App, label: &str, icon_name: &str, route: Route, group: Option<&'static str>, badge: Option<usize>) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let active = match group {
        Some(g) => route_group(&app.route) == Some(g),
        None => app.route == route,
    };
    let fg = if active { c.accent } else { c.text_secondary };
    let mut content = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(icons::icon(icon_name, 17.0, fg))
        .push(
            text(label.to_string())
                .size(13.0)
                .color(if active { c.accent } else { c.text_secondary })
                .font(if active { common_bold() } else { iced::Font::DEFAULT }),
        )
        .push(hfill());
    if let Some(n) = badge {
        if n > 0 {
            content = content.push(common::badge(c, n.to_string(), BadgeKind::Accent));
        }
    }
    button(content)
        .width(Length::Fill)
        .padding([6, 10])
        .style(move |t, s| style::nav_item(&cc, active)(t, s))
        .on_press(Message::Nav(route))
        .into()
}

// ---------- Status bar ----------

fn statusbar<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let mut left = Row::new().spacing(10).align_y(Alignment::Center);
    if let Some(repo) = &app.local.current {
        left = left.push(text(repo.name.clone()).size(11.0).color(c.text_secondary));
        if let Some(st) = app.local.status.ready() {
            left = left.push(text(format!("branch {}", st.branch)).size(11.0).color(c.text_muted));
            let changed = st.files.len();
            left = left.push(
                text(format!("{changed} changed"))
                    .size(11.0)
                    .color(if changed > 0 { c.warning } else { c.text_muted }),
            );
            if st.ahead > 0 || st.behind > 0 {
                left = left.push(text(format!("↑{} ↓{}", st.ahead, st.behind)).size(11.0).color(c.text_muted));
            }
        }
    } else {
        left = left.push(text("No local repository open".to_string()).size(11.0).color(c.text_muted));
    }

    // Secondary readouts (theme, version) live in Settings. The status bar only warns when
    // the GitHub API quota is low, so normal runs stay quiet.
    let rate = github::current_rate();
    let low = rate.limit > 0 && rate.remaining.saturating_mul(5) < rate.limit;
    let mut right = Row::new().spacing(10).align_y(Alignment::Center);
    if low {
        right = right.push(text(format!("GitHub API low: {}/{} left", rate.remaining, rate.limit)).size(11.0).color(c.warning));
    }

    container(row(vec![left.into(), hfill(), right.into()]).align_y(Alignment::Center).padding([0, 12]))
        .width(Length::Fill)
        .height(STATUSBAR_H)
        .style(move |_t| style::statusbar(&cc))
        .into()
}

// ---------- Screen dispatch ----------

/// Tab strip for grouped sidebar destinations, or `None` for standalone routes.
fn hub_tabs<'a>(app: &'a App) -> Option<El<'a>> {
    let c = &app.colors;
    let cc = *c;
    let tabs: Vec<(&str, Route)> = match &app.route {
        Route::Repositories | Route::Templates | Route::RemoteRepo { .. } => vec![
            ("Repositories", Route::Repositories),
            ("Templates", Route::Templates),
        ],
        Route::Issues | Route::Pulls => vec![
            ("Issues", Route::Issues),
            ("Pull requests", Route::Pulls),
        ],
        Route::Local | Route::Branches | Route::Stashes => vec![
            ("Local changes", Route::Local),
            ("Branches", Route::Branches),
            ("Stashes", Route::Stashes),
        ],
        Route::History | Route::Compare | Route::GitHistory => vec![
            ("History", Route::History),
            ("Compare", Route::Compare),
            ("Command history", Route::GitHistory),
        ],
        _ => return None,
    };
    let items = tabs
        .into_iter()
        .map(|(label, route)| {
            let active = app.route == route || (route == Route::Repositories && matches!(app.route, Route::RemoteRepo { .. }));
            (label.to_string(), active, Message::Nav(route))
        })
        .collect();
    let strip = container(common::tabs(c, items))
        .padding(Padding { top: 10.0, right: 24.0, bottom: 0.0, left: 24.0 })
        .width(Length::Fill)
        .style(move |_t| style::app_bg(&cc));
    Some(strip.into())
}

fn screen<'a>(app: &'a App) -> El<'a> {
    if let Some(overlay) = issues::overlay(app) {
        return overlay;
    }
    if let Some(overlay) = pulls::overlay(app) {
        return overlay;
    }
    let body = match &app.route {
        Route::Dashboard => dashboard::view(app),
        Route::Activity => activity::view(app),
        Route::Notifications => notifications::view(app),
        Route::Search => search::view(app),
        Route::Repositories => repos::view(app),
        Route::Templates => templates::view(app),
        Route::Cloudflare => cloudflare::view(app),
        Route::RemoteRepo { .. } => match remote::overlay(app) {
            Some(overlay) => stack(vec![remote::view(app), overlay])
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
            None => remote::view(app),
        },
        Route::Issues => issues::view(app),
        Route::Pulls => pulls::view(app),
        Route::Actions => actions::view(app),
        Route::Gists | Route::Organizations | Route::Profile { .. } => social::view(app),
        Route::Local => local::view(app),
        Route::Branches => branches::view(app),
        Route::Stashes => stashes::view(app),
        Route::GitHistory => git_history::view(app),
        Route::History => history::view(app),
        Route::Compare => compare::view(app),
        Route::Workspace => workspace::view(app),
        Route::Terminal => terminal::view(app),
        Route::Ports => ports::view(app),
        Route::Editor => editor::view(app),
        Route::Settings => settings::view(app),
    };
    if let Some(tabs) = hub_tabs(app) {
        Column::new()
            .width(Length::Fill)
            .height(Length::Fill)
            .push(tabs)
            .push(container(body).width(Length::Fill).height(Length::Fill))
            .into()
    } else {
        body
    }
}

// ---------- Toasts ----------

fn toasts<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(8).align_x(Alignment::End);
    for t in app.toasts.iter().rev().take(5) {
        let cc = *c;
        let kind = t.kind;
        let icon_name = match kind {
            BadgeKind::Success => "check",
            BadgeKind::Danger | BadgeKind::Warning => "alert",
            _ => "info",
        };
        let card = container(
            Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(icons::icon(icon_name, 15.0, common::badge_fg(c, kind)))
                .push(text(t.text.clone()).size(12.5).color(c.text))
                .push(hfill())
                .push(common::icon_btn(c, "x", Some(Message::ToastDismiss(t.id)), ButtonKind::Ghost)),
        )
        .padding([8, 12])
        .width(Length::Fixed(390.0))
        .style(move |_t| style::toast_style(&cc, kind));
        col = col.push(opaque(card));
    }
    // Subtle motion: the toast stack rises ~9 px into place when a toast arrives.
    let newest = app.toasts.iter().map(|t| t.created).max().unwrap_or_else(std::time::Instant::now);
    let enter = crate::anim::opening(newest, crate::anim::DUR_TOAST_IN);
    let bottom = 16.0 - (1.0 - enter) * 9.0;
    container(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(Padding { top: 16.0, left: 16.0, right: 16.0, bottom })
        .into()
}

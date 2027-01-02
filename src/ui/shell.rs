//! Application shell: in-app header (the window uses native Windows decorations and
//! controls), sidebar navigation, status bar, toast layer and screen dispatch. Every screen
//! is rendered by its own module and composed here.

use crate::app::App;
use crate::github;
use crate::message::Message;
use crate::state::{LoginMsg, PaletteMsg, Route};
use crate::theme::Colors;
use crate::ui::common::{self, hfill, icons, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::ui::{
    actions, activity, branches, cloudflare, compare, dashboard, editor, git_history, history, issues, local, login, modals,
    notifications, palette, ports, pulls, remote, repos, search, settings, social, stashes, templates, terminal, tutorial,
    workspace,
};
use iced::widget::{button, container, opaque, row, stack, Column, Row, Space};
use iced::{Alignment, Color, Length, Padding};

const TITLEBAR_H: f32 = 56.0;
const STATUSBAR_H: f32 = 28.0;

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
    Column::new()
        .width(Length::Fill)
        .height(Length::Fill)
        .push(titlebar(app))
        .push(body)
        .push(statusbar(app))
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
        .spacing(8)
        .padding([0, 14]);

    let mut brand = Row::new().spacing(9).align_y(Alignment::Center).push(common::brand_logo(26.0));
    if app.sidebar_visible {
        brand = brand.push(text("Patchwork".to_string()).size(15).color(c.text).font(common_bold()));
    }
    bar = bar.push(
        button(brand)
            .padding([7, if app.sidebar_visible { 12 } else { 10 }])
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
                "Search GitHub…  (Enter)",
                &app.global_search,
                Message::GlobalSearchChanged,
                Some(Message::GlobalSearchSubmit),
            ))
            .width(Length::Fixed(280.0)),
        );
        bar = bar.push(common::gap(4.0, 0.0));
    }

    bar = bar.push(common::btn_icon(
        c,
        "command",
        Some("Commands"),
        Some(Message::Palette(PaletteMsg::Open)),
        ButtonKind::Secondary,
    ));
    bar = bar.push(common::icon_btn_tip(
        c,
        "fa-circle-question",
        "Keyboard shortcuts (Ctrl+/)",
        Some(Message::Command(crate::state::CommandId::OpenSettingsSection(crate::state::SettingsSection::Shortcuts))),
        ButtonKind::Ghost,
    ));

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
            let raw_label = if acc.name.trim().is_empty() { acc.login.clone() } else { acc.name.clone() };
            let label = truncate_label(&raw_label, 12);
            bar = bar.push(common::gap(2.0, 0.0));
            bar = bar.push(
                button(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(common::avatar_img(app, &acc.avatar_url, &acc.login, 26.0))
                        .push(text(label).size(13).color(c.text))
                        .push(common::icons::icon("chevron-down", 14.0, c.text_muted)),
                )
                .padding([5, 12])
                .style(move |t, s| style::pill_button(&cc, false)(t, s))
                .on_press(Message::Nav(Route::Profile { login })),
            );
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

    let mut nav = Column::new().spacing(3).padding([10, 12]).width(Length::Fill);
    // Navigation drawer: one short destination per row with clear grouped labels. Secondary
    // screens remain reachable from Profile, Settings or the command palette.
    nav = nav.push(nav_item(app, "Home", "fa-house", Route::Dashboard, None));
    nav = nav.push(sidebar_label(c, "GitHub"));
    nav = nav.push(nav_item(app, "Repositories", "fa-folder-tree", Route::Repositories, None));
    nav = nav.push(nav_item(app, "Templates", "fa-cubes", Route::Templates, None));
    nav = nav.push(nav_item(app, "Issues", "fa-circle-dot", Route::Issues, None));
    nav = nav.push(nav_item(app, "Pull requests", "fa-code-pull-request", Route::Pulls, None));
    nav = nav.push(nav_item(app, "Actions", "fa-play", Route::Actions, None));
    nav = nav.push(nav_item(app, "Notifications", "fa-bell", Route::Notifications, Some(app.unread_notifications)));

    nav = nav.push(sidebar_label(c, "Local"));
    if let Some(repo) = &app.local.current {
        let short = if repo.name.len() > 22 { format!("{}…", &repo.name[..21]) } else { repo.name.clone() };
        let chip = container(
            Row::new()
                .spacing(7)
                .align_y(Alignment::Center)
                .push(icons::icon("fa-folder-open", 13.0, c.text_muted))
                .push(text(short).size(12).color(c.text_secondary).font(common::MONO)),
        )
        .padding([5, 10])
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(cc.input_bg)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 8.0.into() },
            ..container::Style::default()
        });
        nav = nav.push(container(chip).padding(Padding { top: 2.0, bottom: 4.0, left: 0.0, right: 0.0 }).width(Length::Fill));
    }
    nav = nav.push(nav_item(app, "Local changes", "fa-code-commit", Route::Local, None));
    nav = nav.push(nav_item(app, "Branches", "fa-code-branch", Route::Branches, None));
    nav = nav.push(nav_item(app, "Stashes", "fa-box-archive", Route::Stashes, None));
    nav = nav.push(nav_item(app, "History", "fa-clock-rotate-left", Route::History, None));
    nav = nav.push(nav_item(app, "Compare", "fa-code-compare", Route::Compare, None));

    nav = nav.push(sidebar_label(c, "Tools"));
    nav = nav.push(nav_item(app, "Workspace", "fa-table-columns", Route::Workspace, None));
    nav = nav.push(nav_item(app, "Editor", "fa-pen-to-square", Route::Editor, None));
    nav = nav.push(nav_item(app, "Terminal", "fa-terminal", Route::Terminal, None));
    nav = nav.push(nav_item(app, "Ports & tunnels", "fa-network-wired", Route::Ports, None));
    nav = nav.push(nav_item(app, "Command history", "fa-clock", Route::GitHistory, None));

    nav = nav.push(sidebar_label(c, "Cloudflare"));
    nav = nav.push(nav_item(app, "Cloudflare", "fa-cloud", Route::Cloudflare, None));

    let scroll = iced::widget::scrollable(nav)
        .style(move |_t, _s| style::scrollable_style(&cc))
        .height(Length::Fill);

    // The footer keeps Settings and the sidebar toggle in one predictable place. The whole
    // toggle row is clickable, not only its icon.
    let footer = Column::new()
        .spacing(4)
        .padding(Padding { top: 0.0, bottom: 8.0, left: 12.0, right: 12.0 })
        .push(container(Space::new(Length::Fill, Length::Fixed(1.0))).width(Length::Fill).style(move |_t| style::divider(&cc)))
        .push(container(nav_item(app, "Settings", "fa-gear", Route::Settings, None)).padding(Padding { top: 6.0, bottom: 0.0, left: 0.0, right: 0.0 }))
        .push(
            button(
                Row::new()
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(icons::icon("fa-table-columns", 16.0, c.text_muted))
                    .push(text("Hide sidebar".to_string()).size(13).color(c.text_secondary))
                    .push(hfill())
                    .push(
                        container(text("Ctrl+B".to_string()).size(10.5).color(c.text_muted).font(common::MONO))
                            .padding([3, 7])
                            .style(move |_t| container::Style {
                                background: Some(iced::Background::Color(cc.input_bg)),
                                border: iced::Border { color: cc.border, width: 1.0, radius: 6.0.into() },
                                ..container::Style::default()
                            }),
                    ),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(move |t, s| style::button_style(&cc, ButtonKind::Subtle)(t, s))
            .on_press(Message::SidebarToggle),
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
    container(text(label.to_uppercase()).size(11).color(c.text_muted).font(common_bold()))
        .padding(Padding { top: 14.0, bottom: 5.0, left: 14.0, right: 10.0 })
        .width(Length::Fill)
        .into()
}

fn nav_item<'a>(app: &'a App, label: &str, icon_name: &str, route: Route, badge: Option<usize>) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let active = match (&app.route, &route) {
        (Route::RemoteRepo { .. }, Route::Repositories) => true,
        (a, b) => a == b,
    };
    let fg = if active { c.accent } else { c.text_secondary };
    let mut content = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(icons::icon(icon_name, 18.0, fg))
        .push(
            text(label.to_string())
                .size(13.5)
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
        .padding([10, 12])
        .style(move |t, s| style::nav_item(&cc, active)(t, s))
        .on_press(Message::Nav(route))
        .into()
}

// ---------- Status bar ----------

fn statusbar<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let mut left = Row::new().spacing(12).align_y(Alignment::Center);
    if let Some(repo) = &app.local.current {
        left = left.push(text(repo.name.clone()).size(11.5).color(c.text_secondary));
        match app.local.status.ready() {
            Some(st) => {
                left = left.push(text(format!("branch {}", st.branch)).size(11.5).color(c.text_muted));
                let changed = st.files.len();
                left = left.push(
                    text(format!("{changed} changed"))
                        .size(11.5)
                        .color(if changed > 0 { c.warning } else { c.text_muted }),
                );
                if st.ahead > 0 || st.behind > 0 {
                    left = left.push(text(format!("↑{} ↓{}", st.ahead, st.behind)).size(11.5).color(c.text_muted));
                }
            }
            None => {
                left = left.push(text(repo.path.display().to_string()).size(11.5).color(c.text_muted));
            }
        }
    } else {
        left = left.push(text("No local repository open".to_string()).size(11.5).color(c.text_muted));
    }

    let rate = github::current_rate();
    let low = rate.limit > 0 && rate.remaining.saturating_mul(5) < rate.limit;
    let right = Row::new()
        .spacing(14)
        .align_y(Alignment::Center)
        .push(
            text(format!("API {}/{}", rate.remaining, rate.limit))
                .size(11.5)
                .color(if low { c.warning } else { c.text_muted }),
        )
        .push(text(format!("{} · {}", app.settings.theme.label(), app.settings.accent.label())).size(11.5).color(c.text_muted))
        .push(text(format!("v{}", env!("CARGO_PKG_VERSION"))).size(11.5).color(c.text_muted));

    container(row(vec![left.into(), hfill(), right.into()]).align_y(Alignment::Center).padding([0, 14]))
        .width(Length::Fill)
        .height(STATUSBAR_H)
        .style(move |_t| style::statusbar(&cc))
        .into()
}

// ---------- Screen dispatch ----------

fn screen<'a>(app: &'a App) -> El<'a> {
    if let Some(overlay) = issues::overlay(app) {
        return overlay;
    }
    if let Some(overlay) = pulls::overlay(app) {
        return overlay;
    }
    match &app.route {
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

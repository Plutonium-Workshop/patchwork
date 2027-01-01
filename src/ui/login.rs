//! Sign-in screen: personal access token, OAuth device flow and saved accounts.

use crate::app::App;
use crate::message::Message;
use crate::state::{CommandId, LoginMethod, LoginMsg, SettingsMsg};
use crate::ui::common::*;
use crate::ui::style::{BadgeKind, ButtonKind};
use crate::util;
use iced::widget::{container, text, Column, Row};
use iced::{Alignment, Length};

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let l = &app.login;

    let mut col = Column::new().spacing(16).width(Length::Fixed(500.0)).align_x(Alignment::Start);

    // Brand header
    let brand = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(brand_logo(38.0))
        .push(
            Column::new()
                .spacing(2)
                .push(text("Patchwork").size(26).color(c.text).font(iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT }))
                .push(text("GitHub and Git, together on your desktop").size(13).color(c.text_secondary)),
        );
    col = col.push(brand);
    col = col.push(small(c, "Sign in to manage repositories, issues, pull requests, Actions, notifications and local Git in one place. Tokens are stored only in Windows Credential Manager and never written to disk by Patchwork."));

    if let Some(banner) = &app.auth_banner {
        col = col.push(notice_box(app, banner, Some(Message::Command(CommandId::DismissAuthExpired))));
    }

    // Method tabs
    let method = l.method;
    let token_active = method == LoginMethod::Token;
    let oauth_active = method == LoginMethod::OAuth;
    let tabs = Row::new().spacing(4).push(
        crate::ui::common::tabs(
            c,
            vec![
                ("Personal access token".to_string(), token_active, Message::Login(LoginMsg::SetMethod(LoginMethod::Token))),
                ("OAuth device flow".to_string(), oauth_active, Message::Login(LoginMsg::SetMethod(LoginMethod::OAuth))),
            ],
        ),
    );
    col = col.push(tabs);

    if token_active {
        col = col.push(token_panel(app));
    } else {
        col = col.push(oauth_panel(app));
    }

    if l.busy || !l.status.is_empty() {
        if l.busy {
            col = col.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon("refresh", 16.0, c.accent))
                    .push(text(if l.status.is_empty() { "Working…".to_string() } else { l.status.clone() }).size(13).color(c.text_secondary)),
            );
        } else {
            col = col.push(text(l.status.clone()).size(13).color(c.text_secondary));
        }
    }

    if let Some(err) = &l.error {
        col = col.push(
            Column::new()
                .spacing(6)
                .push(error_box(c, err, None))
                .push(btn_sm(c, "Dismiss", Some(Message::Login(LoginMsg::DismissError)), ButtonKind::Ghost)),
        );
    }

    if !app.accounts.is_empty() {
        col = col.push(iced::widget::horizontal_rule(1).style({
            let cc = *c;
            move |_t| crate::ui::style::rule_style(&cc)
        }));
        col = col.push(h3(c, "Saved accounts"));
        col = col.push(saved_accounts(app));
    }

    if !l.guest {
        col = col.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(btn_sm(c, "Continue as guest", Some(Message::Login(LoginMsg::ContinueAsGuest)), ButtonKind::Ghost))
                .push(small(c, "Guest mode shows public repositories and local Git features only.")),
        );
    }

    let panel = card_pad(c, col);
    container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style({
            let cc = *c;
            move |_t| crate::ui::style::app_bg(&cc)
        })
        .into()
}

fn notice_box<'a>(app: &'a App, msg: &str, dismiss: Option<Message>) -> El<'a> {
    let c = &app.colors;
    let mut r = Row::new().spacing(8).align_y(Alignment::Center).push(icons::icon("alert", 16.0, c.warning)).push(body(c, msg));
    r = r.push(hfill());
    if let Some(d) = dismiss {
        r = r.push(icon_btn(c, "x", Some(d), ButtonKind::Ghost));
    }
    let cc = *c;
    container(r)
        .width(Length::Fill)
        .padding(10)
        .style(move |_t| iced::widget::container::Style {
            background: Some(iced::Background::Color(iced::Color { a: 0.12, ..cc.warning })),
            border: iced::Border { color: iced::Color { a: 0.5, ..cc.warning }, width: 1.0, radius: 7.0.into() },
            ..iced::widget::container::Style::default()
        })
        .into()
}

fn token_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let l = &app.login;
    let field: El<'a> = if l.show_token {
        input(c, "ghp_… or github_pat_…", &l.token_input, |v| Message::Login(LoginMsg::TokenInput(v)))
    } else {
        input_secret(c, "ghp_… or github_pat_…", &l.token_input, |v| Message::Login(LoginMsg::TokenInput(v)))
    };
    let eye_icon = if l.show_token { "eye-off" } else { "eye" };
    let field_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(container(field).width(Length::Fill))
        .push(icon_btn(c, eye_icon, Some(Message::Login(LoginMsg::ToggleShowToken)), ButtonKind::Secondary));
    let submit = if l.busy || l.token_input.trim().is_empty() {
        None
    } else {
        Some(Message::Login(LoginMsg::SubmitToken))
    };
    let actions = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(btn_icon(c, "login", Some("Sign in with token"), submit, ButtonKind::Primary))
        .push(btn_icon(
            c,
            "external",
            Some("Create a token on GitHub"),
            Some(Message::OpenUrl("https://github.com/settings/tokens".into())),
            ButtonKind::Secondary,
        ));
    Column::new()
        .spacing(10)
        .width(Length::Fill)
        .push(text("Paste a personal access token (classic or fine-grained).").size(13).color(c.text))
        .push(field_row)
        .push(actions)
        .push(small(
            c,
            "Classic tokens need the repo, read:org, gist, notifications, workflow, read:user and user:email scopes for full functionality. Fine-grained tokens work for the repositories and permissions you grant them.",
        ))
        .into()
}

fn oauth_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let l = &app.login;
    let mut col = Column::new().spacing(10).width(Length::Fill);

    col = col.push(text("Sign in with GitHub OAuth device flow").size(13).color(c.text));
    col = col.push(small(
        c,
        "Patchwork is a desktop app, so it uses GitHub's OAuth device flow and ships no client secret. Create your own GitHub OAuth App (Settings → Developer settings → OAuth Apps), enable Device Flow, and paste its public Client ID here. It is saved in your settings.",
    ));
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(container(input(c, "OAuth App Client ID (Iv1.… or Ov23li…)", &l.client_id_input, |v| Message::Login(LoginMsg::ClientIdInput(v)))).width(Length::Fill)),
    );

    if let Some(device) = &l.device {
        let code_box = container(
            Column::new()
                .spacing(8)
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .push(small(c, "Enter this code on GitHub to authorize Patchwork:"))
                .push(text(device.user_code.clone()).size(26).color(c.accent).font(MONO))
                .push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(btn_icon(c, "copy", Some("Copy code"), Some(Message::Command(CommandId::CopyText("device code".into(), device.user_code.clone()))), ButtonKind::Secondary))
                        .push(btn_icon(c, "external", Some("Open GitHub"), Some(Message::Login(LoginMsg::DeviceFlowOpenBrowser)), ButtonKind::Primary)),
                )
                .push(small(c, format!("Waiting for authorization at {} — the code expires at {}. Patchwork polls automatically.", device.verification_uri, util::format_timestamp_time(device.expires_at)))),
        )
        .width(Length::Fill)
        .padding(14)
        .style({
            let cc = *c;
            move |_t| iced::widget::container::Style {
                background: Some(iced::Background::Color(cc.elevated)),
                border: iced::Border { color: cc.border, width: 1.0, radius: 7.0.into() },
                ..iced::widget::container::Style::default()
            }
        });
        col = col.push(code_box);
        col = col.push(
            Row::new()
                .spacing(8)
                .push(btn_icon(c, "x", Some("Cancel sign-in"), Some(Message::Login(LoginMsg::DeviceFlowCancel)), ButtonKind::Danger)),
        );
    } else {
        let start = if l.busy {
            None
        } else {
            Some(Message::Login(LoginMsg::StartDeviceFlow))
        };
        col = col.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(btn_icon(c, "login", Some("Start device flow"), start, ButtonKind::Primary))
                .push(icon_btn(c, "external", Some(Message::OpenUrl("https://github.com/settings/developers".into())), ButtonKind::Secondary))
                .push(small(c, "Opens GitHub's OAuth Apps page")),
        );
    }
    col.into()
}

fn saved_accounts<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut col = Column::new().spacing(8).width(Length::Fill);
    for acc in &app.accounts {
        let is_active = app.active_account.as_ref().map(|a| a.id) == Some(acc.id);
        let mut r = Row::new().spacing(10).align_y(Alignment::Center);
        r = r.push(avatar(c, &acc.login, 30.0));
        let mut info = Column::new().spacing(1).width(Length::Fill);
        info = info.push(text(acc.login.clone()).size(13).color(c.text).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT }));
        if !acc.name.is_empty() && acc.name != acc.login {
            info = info.push(small(c, acc.name.clone()));
        }
        r = r.push(info);
        if is_active {
            r = r.push(badge(c, "Active", BadgeKind::Accent));
        } else {
            r = r.push(btn_sm(c, "Switch", Some(Message::SettingsUi(SettingsMsg::SwitchAccount(acc.id))), ButtonKind::Secondary));
        }
        col = col.push(r);
    }
    col.into()
}

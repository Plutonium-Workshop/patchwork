//! Sign-in screen: Sign in with GitHub button, personal access token fallback and saved accounts.
//!
//! The layout follows the Patchwork website: a quiet full-window canvas, the brand
//! wordmark by itself, and a small centred form with mint (accent) actions.

use crate::app::App;
use crate::message::Message;
use crate::state::{CommandId, LoginMethod, LoginMsg, SettingsMsg};
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util;
use iced::widget::{button, container, scrollable, text_input, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Font, Length, Padding, Shadow};

const FORM_WIDTH: f32 = 380.0;

const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let l = &app.login;
    let dark = c.is_dark;

    let mut col = Column::new().width(Length::Fixed(FORM_WIDTH)).align_x(Alignment::Center);
    col = col.push(wordmark(dark, 300.0));
    col = col.push(Space::new(Length::Shrink, Length::Fixed(12.0)));
    col = col.push(centered("GitHub and Git, together on your desktop.", 13.0, c.text_secondary, Font::DEFAULT));
    col = col.push(Space::new(Length::Shrink, Length::Fixed(28.0)));

    if let Some(banner) = &app.auth_banner {
        col = col.push(notice_box(app, banner, Some(Message::Command(CommandId::DismissAuthExpired))));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(14.0)));
    }

    if l.method == LoginMethod::Token {
        col = col.push(token_panel(app));
    } else {
        col = col.push(oauth_panel(app));
    }

    // While a device code is shown, polls run in the background: do not flash "Working…"
    // on every poll. Show the row for other progress text or actions only.
    let show_busy = l.busy && l.device.is_none();
    if show_busy || !l.status.is_empty() {
        col = col.push(Space::new(Length::Shrink, Length::Fixed(12.0)));
        let label = if l.status.is_empty() { "Working…".to_string() } else { l.status.clone() };
        let spinning = show_busy && l.status.is_empty();
        let row = Row::new()
            .spacing(7)
            .align_y(Alignment::Center)
            .push(icons::icon(if spinning { "refresh" } else { "info" }, 14.0, if spinning { c.accent } else { c.text_muted }))
            .push(text(label).size(12.5).color(c.text_secondary));
        col = col.push(center_row(row.into()));
    }

    if let Some(err) = &l.error {
        col = col.push(Space::new(Length::Shrink, Length::Fixed(14.0)));
        col = col.push(error_box(c, err, None));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(4.0)));
        col = col.push(center_row(quiet_action(c, "Dismiss", Message::Login(LoginMsg::DismissError))));
    }

    if !app.accounts.is_empty() {
        col = col.push(Space::new(Length::Shrink, Length::Fixed(26.0)));
        col = col.push(divider(c));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(16.0)));
        col = col.push(centered("SAVED ACCOUNTS", 10.5, c.text_muted, SEMIBOLD));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(10.0)));
        col = col.push(saved_accounts(app));
    }

    if !l.guest {
        col = col.push(Space::new(Length::Shrink, Length::Fixed(22.0)));
        col = col.push(center_row(quiet_action(c, "Continue as guest", Message::Login(LoginMsg::ContinueAsGuest))));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(4.0)));
        col = col.push(centered(
            "Public repositories and local Git features only.",
            11.5,
            c.text_muted,
            Font::DEFAULT,
        ));
    }

    let bg = if dark { Color::from_rgb8(0, 0, 0) } else { c.bg };
    let cc = *c;
    let content = container(col)
        .width(Length::Fill)
        .center_x(Length::Fill)
        .padding(Padding { top: 140.0, bottom: 44.0, left: 24.0, right: 24.0 });
    let body = scrollable(content)
        .style(move |_t, _s| style::scrollable_style(&cc))
        .width(Length::Fill)
        .height(Length::Fill);
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(cc.text),
            ..container::Style::default()
        })
        .into()
}

fn centered<'a>(s: impl Into<String>, size: f32, color: Color, font: Font) -> El<'a> {
    text(s.into())
        .size(size)
        .color(color)
        .font(font)
        .align_x(Alignment::Center)
        .wrapping(iced::widget::text::Wrapping::Word)
        .width(Length::Fill)
        .into()
}

fn center_row<'a>(el: El<'a>) -> El<'a> {
    Row::new()
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .push(hfill())
        .push(el)
        .push(hfill())
        .into()
}

fn divider<'a>(c: &Colors) -> El<'a> {
    let cc = *c;
    container(Space::new(Length::Fill, Length::Fixed(1.0)))
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.border)),
            ..container::Style::default()
        })
        .into()
}

// ---------- Controls ----------

fn login_input<'a>(
    c: &Colors,
    placeholder: &str,
    value: &str,
    secure: bool,
    on_input: impl Fn(String) -> Message + 'a,
    on_submit: Option<Message>,
) -> El<'a> {
    let cc = *c;
    let mut input = text_input(placeholder, value)
        .on_input(on_input)
        .padding([11, 12])
        .size(14)
        .style(move |_t, status| {
            let mut st = style::input(&cc);
            let (border_color, width) = match status {
                text_input::Status::Focused => (cc.accent, 2.0),
                text_input::Status::Hovered => (cc.border_strong, 1.0),
                _ => (cc.border, 1.0),
            };
            st.border = Border { color: border_color, width, radius: 12.0.into() };
            st
        });
    if secure {
        input = input.secure(true);
    }
    if on_submit.is_some() {
        input = input.on_submit_maybe(on_submit);
    }
    input.into()
}

fn primary_button<'a>(c: &Colors, label: &str, icon_name: Option<&str>, msg: Option<Message>) -> El<'a> {
    let cc = *c;
    let enabled = msg.is_some();
    let fg = if enabled { cc.text_on_accent } else { cc.text_secondary };
    let mut content = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some(ic) = icon_name {
        content = content.push(icons::icon(ic, 15.0, fg));
    }
    content = content.push(text(label.to_string()).size(14).color(fg).font(SEMIBOLD));
    button(container(content).width(Length::Fill).align_x(Alignment::Center))
        .width(Length::Fill)
        .padding([12, 16])
        .style(move |_t, status| {
            let bg = if !enabled {
                cc.alpha(cc.text_muted, 0.10)
            } else {
                match status {
                    button::Status::Hovered => cc.accent_hover,
                    button::Status::Pressed => style::press_shade(cc.accent),
                    _ => cc.accent,
                }
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border { radius: 24.0.into(), ..Border::default() },
                shadow: Shadow::default(),
            }
        })
        .on_press_maybe(msg)
        .into()
}

fn secondary_button<'a>(c: &Colors, label: &str, icon_name: Option<&str>, msg: Option<Message>) -> El<'a> {
    let cc = *c;
    let enabled = msg.is_some();
    let fg = if enabled { cc.accent } else { cc.text_secondary };
    let mut content = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some(ic) = icon_name {
        content = content.push(icons::icon(ic, 15.0, fg));
    }
    content = content.push(text(label.to_string()).size(13.5).color(fg).font(SEMIBOLD));
    button(container(content).width(Length::Fill).align_x(Alignment::Center))
        .width(Length::Fill)
        .padding([11, 14])
        .style(move |_t, status| {
            // Material 3 filled tonal button (secondary container).
            let bg = if !enabled {
                cc.alpha(cc.text_muted, 0.10)
            } else {
                match status {
                    button::Status::Hovered => Color { a: 0.26, ..cc.accent },
                    button::Status::Pressed => Color { a: 0.34, ..cc.accent },
                    _ => cc.accent_soft,
                }
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 24.0.into() },
                shadow: Shadow::default(),
            }
        })
        .on_press_maybe(msg)
        .into()
}

fn link_action<'a>(c: &Colors, label: &str, icon_name: Option<&str>, msg: Message) -> El<'a> {
    let cc = *c;
    let mut content = Row::new().spacing(5).align_y(Alignment::Center);
    content = content.push(text(label.to_string()).size(12.5).color(cc.accent).font(SEMIBOLD));
    if let Some(ic) = icon_name {
        content = content.push(icons::icon(ic, 13.0, cc.accent));
    }
    button(content)
        .padding([6, 10])
        .style(move |_t, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(Color { a: 0.10, ..cc.accent })),
                button::Status::Pressed => Some(Background::Color(Color { a: 0.16, ..cc.accent })),
                _ => None,
            },
            text_color: if matches!(status, button::Status::Hovered) { cc.accent_hover } else { cc.accent },
            border: Border { radius: 8.0.into(), ..Border::default() },
            shadow: Shadow::default(),
        })
        .on_press(msg)
        .into()
}

fn quiet_action<'a>(c: &Colors, label: &str, msg: Message) -> El<'a> {
    let cc = *c;
    button(text(label.to_string()).size(12.5).color(cc.text_secondary).font(SEMIBOLD))
        .padding([6, 10])
        .style(move |_t, status| button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(cc.hover)),
                button::Status::Pressed => Some(Background::Color(cc.active)),
                _ => None,
            },
            text_color: if matches!(status, button::Status::Hovered) { cc.text } else { cc.text_secondary },
            border: Border { radius: 24.0.into(), ..Border::default() },
            shadow: Shadow::default(),
        })
        .on_press(msg)
        .into()
}

// ---------- Panels ----------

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
        .padding(12)
        .style(move |_t| container::Style {
            background: Some(Background::Color(Color { a: 0.12, ..cc.warning })),
            border: Border { color: Color { a: 0.4, ..cc.warning }, width: 1.0, radius: 12.0.into() },
            ..container::Style::default()
        })
        .into()
}

/// Scopes shown to the user, in the same order Device Flow requests them.
fn scope_list() -> String {
    crate::auth::SCOPES.split_whitespace().collect::<Vec<_>>().join(", ")
}

fn token_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let l = &app.login;
    let cc = *c;
    let token_url = format!(
        "https://github.com/settings/tokens/new?scopes={}&description=Patchwork",
        crate::auth::SCOPES.replace(' ', ",")
    );
    let can_submit = !l.busy && !l.token_input.trim().is_empty();
    let on_submit = if can_submit { Some(Message::Login(LoginMsg::SubmitToken)) } else { None };
    let field = login_input(
        c,
        "Personal access token",
        &l.token_input,
        !l.show_token,
        |v| Message::Login(LoginMsg::TokenInput(v)),
        on_submit,
    );
    let eye_icon = if l.show_token { "eye-off" } else { "eye" };
    let eye = button(icons::icon(eye_icon, 17.0, c.text_secondary))
        .padding(10)
        .style(move |_t, status| style::button_style(&cc, ButtonKind::Ghost)(_t, status))
        .on_press(Message::Login(LoginMsg::ToggleShowToken));
    let field_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(container(field).width(Length::Fill))
        .push(eye);

    Column::new()
        .spacing(0)
        .width(Length::Fill)
        .align_x(Alignment::Center)
        .push(centered(
            "Paste a GitHub personal access token. It needs the same permissions as GitHub sign-in.",
            12.0,
            c.text_secondary,
            Font::DEFAULT,
        ))
        .push(Space::new(Length::Shrink, Length::Fixed(12.0)))
        .push(field_row)
        .push(Space::new(Length::Shrink, Length::Fixed(10.0)))
        .push(primary_button(
            c,
            "Sign in",
            Some("login"),
            if can_submit { Some(Message::Login(LoginMsg::SubmitToken)) } else { None },
        ))
        .push(Space::new(Length::Shrink, Length::Fixed(8.0)))
        .push(center_row(link_action(
            c,
            "Create a token on GitHub",
            Some("external"),
            Message::OpenUrl(token_url),
        )))
        .push(Space::new(Length::Shrink, Length::Fixed(14.0)))
        .push(centered(
            format!(
                "The link pre-selects those scopes. Classic tokens need {}. Fine-grained tokens use the permissions you grant them.",
                scope_list()
            ),
            11.5,
            c.text_muted,
            Font::DEFAULT,
        ))
        .push(Space::new(Length::Shrink, Length::Fixed(8.0)))
        .push(centered("Stored only in Windows Credential Manager.", 11.5, c.text_muted, Font::DEFAULT))
        .push(Space::new(Length::Shrink, Length::Fixed(16.0)))
        .push(divider(c))
        .push(Space::new(Length::Shrink, Length::Fixed(12.0)))
        .push(center_row(quiet_action(
            c,
            "Use GitHub sign-in instead",
            Message::Login(LoginMsg::SetMethod(LoginMethod::OAuth)),
        )))
        .into()
}

fn oauth_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let l = &app.login;
    let mut col = Column::new().spacing(0).width(Length::Fill).align_x(Alignment::Center);

    if let Some(device) = &l.device {
        let cc = *c;
        let code_box = container(
            Column::new()
                .spacing(10)
                .width(Length::Fill)
                .align_x(Alignment::Center)
                .push(centered("Enter this code on GitHub", 12.0, c.text_secondary, Font::DEFAULT))
                .push(text(device.user_code.clone()).size(30).color(c.accent).font(MONO))
                .push(
                    Row::new()
                        .spacing(10)
                        .width(Length::Fill)
                        .push(secondary_button(
                            c,
                            "Copy code",
                            Some("copy"),
                            Some(Message::Command(CommandId::CopyText("device code".into(), device.user_code.clone()))),
                        ))
                        .push(primary_button(
                            c,
                            "Open GitHub",
                            Some("external"),
                            Some(Message::Login(LoginMsg::DeviceFlowOpenBrowser)),
                        )),
                )
                .push(centered(
                    format!(
                        "Waiting for approval at {} — the code expires at {}. Patchwork polls automatically.",
                        device.verification_uri,
                        util::format_timestamp_time(device.expires_at)
                    ),
                    11.5,
                    c.text_muted,
                    Font::DEFAULT,
                )),
        )
        .width(Length::Fill)
        .padding(18)
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.surface)),
            border: Border { color: cc.border, width: 1.0, radius: 16.0.into() },
            ..container::Style::default()
        });
        col = col.push(code_box);
        col = col.push(Space::new(Length::Shrink, Length::Fixed(10.0)));
        col = col.push(center_row(quiet_action(
            c,
            "Cancel sign-in",
            Message::Login(LoginMsg::DeviceFlowCancel),
        )));
        return col.into();
    }

    // With a built-in OAuth App the button is the whole flow. Without one, keep the client
    // ID field on screen so a mistyped or invalid ID can always be corrected.
    if !crate::auth::builtin_client_id().is_empty() {
        col = col.push(primary_button(
            c,
            "Sign in with GitHub",
            Some("github"),
            if l.busy { None } else { Some(Message::Login(LoginMsg::StartDeviceFlow)) },
        ));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(10.0)));
        col = col.push(centered(
            "Opens GitHub in your browser. Approve Patchwork there and you are signed in. No token to paste.",
            12.0,
            c.text_secondary,
            Font::DEFAULT,
        ));
    } else {
        col = col.push(centered(
            "Enter your GitHub OAuth App client ID (Device Flow enabled) to sign in with GitHub. Patchwork saves it after GitHub accepts it.",
            12.0,
            c.text_secondary,
            Font::DEFAULT,
        ));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(14.0)));
        let can_start = !l.busy && !l.client_id_input.trim().is_empty();
        col = col.push(login_input(
            c,
            "OAuth App Client ID",
            &l.client_id_input,
            false,
            |v| Message::Login(LoginMsg::ClientIdInput(v)),
            if can_start { Some(Message::Login(LoginMsg::StartDeviceFlow)) } else { None },
        ));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(10.0)));
        col = col.push(primary_button(
            c,
            "Sign in with GitHub",
            Some("github"),
            if can_start { Some(Message::Login(LoginMsg::StartDeviceFlow)) } else { None },
        ));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(8.0)));
        col = col.push(center_row(link_action(
            c,
            "Create an OAuth App",
            Some("external"),
            Message::OpenUrl("https://github.com/settings/developers".into()),
        )));
    }

    col = col.push(Space::new(Length::Shrink, Length::Fixed(12.0)));
    col = col.push(centered(
        format!("Uses the same permissions as the recommended token: {}.", scope_list()),
        11.5,
        c.text_muted,
        Font::DEFAULT,
    ));
    col = col.push(Space::new(Length::Shrink, Length::Fixed(18.0)));
    col = col.push(divider(c));
    col = col.push(Space::new(Length::Shrink, Length::Fixed(12.0)));
    col = col.push(center_row(quiet_action(
        c,
        "Use a personal access token instead",
        Message::Login(LoginMsg::SetMethod(LoginMethod::Token)),
    )));
    col.into()
}

fn saved_accounts<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let mut col = Column::new().spacing(8).width(Length::Fill);
    for acc in &app.accounts {
        let is_active = app.active_account.as_ref().map(|a| a.id) == Some(acc.id);
        let mut r = Row::new().spacing(11).align_y(Alignment::Center);
        r = r.push(avatar(c, &acc.login, 30.0));
        let mut info = Column::new().spacing(1).width(Length::Fill);
        info = info.push(text(acc.login.clone()).size(13.5).color(c.text).font(SEMIBOLD));
        if !acc.name.is_empty() && acc.name != acc.login {
            info = info.push(small(c, acc.name.clone()));
        }
        r = r.push(info);
        if is_active {
            r = r.push(badge(c, "Active", BadgeKind::Accent));
        } else {
            r = r.push(btn_sm(
                c,
                "Switch",
                Some(Message::SettingsUi(SettingsMsg::SwitchAccount(acc.id))),
                ButtonKind::Secondary,
            ));
        }
        col = col.push(
            container(r)
                .width(Length::Fill)
                .padding([11, 12])
                .style(move |_t| container::Style {
                    background: Some(Background::Color(cc.surface)),
                    border: Border { color: cc.border, width: 1.0, radius: 16.0.into() },
                    ..container::Style::default()
                }),
        );
    }
    col.into()
}

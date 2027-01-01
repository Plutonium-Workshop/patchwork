//! Sign-in screen: personal access token, OAuth device flow and saved accounts.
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
use std::sync::OnceLock;

const WORDMARK_LIGHT: &[u8] = include_bytes!("../../assets/wordmark-light.png");
const WORDMARK_DARK: &[u8] = include_bytes!("../../assets/wordmark-dark.png");
const WORDMARK_RATIO: f32 = 255.0 / 1407.0;
const FORM_WIDTH: f32 = 380.0;

const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

/// Brand wordmark cropped from the website artwork. `dark` picks the art for dark
/// backgrounds (soft white + mint); otherwise the art for light backgrounds is used.
fn wordmark<'a>(dark: bool, width: f32) -> El<'a> {
    static LIGHT: OnceLock<iced::widget::image::Handle> = OnceLock::new();
    static DARK: OnceLock<iced::widget::image::Handle> = OnceLock::new();
    let handle = if dark {
        LIGHT.get_or_init(|| iced::widget::image::Handle::from_bytes(WORDMARK_LIGHT)).clone()
    } else {
        DARK.get_or_init(|| iced::widget::image::Handle::from_bytes(WORDMARK_DARK)).clone()
    };
    iced::widget::image(handle)
        .width(width)
        .height(width * WORDMARK_RATIO)
        .content_fit(iced::ContentFit::Contain)
        .into()
}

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

    col = col.push(method_switch(c, l.method));
    col = col.push(Space::new(Length::Shrink, Length::Fixed(18.0)));

    if l.method == LoginMethod::Token {
        col = col.push(token_panel(app));
    } else {
        col = col.push(oauth_panel(app));
    }

    if l.busy || !l.status.is_empty() {
        col = col.push(Space::new(Length::Shrink, Length::Fixed(12.0)));
        let label = if l.status.is_empty() { "Working…".to_string() } else { l.status.clone() };
        let row = Row::new()
            .spacing(7)
            .align_y(Alignment::Center)
            .push(icons::icon(if l.busy { "refresh" } else { "info" }, 14.0, if l.busy { c.accent } else { c.text_muted }))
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

fn method_switch<'a>(c: &Colors, method: LoginMethod) -> El<'a> {
    let cc = *c;
    let token = method == LoginMethod::Token;
    container(
        Row::new()
            .spacing(2)
            .width(Length::Fill)
            .push(method_segment(c, "Personal access token", token, Message::Login(LoginMsg::SetMethod(LoginMethod::Token))))
            .push(method_segment(c, "OAuth device flow", !token, Message::Login(LoginMsg::SetMethod(LoginMethod::OAuth)))),
    )
    .width(Length::Fill)
    .padding(3)
    .style(move |_t| container::Style {
        background: Some(Background::Color(cc.surface)),
        border: Border { color: cc.border, width: 1.0, radius: 12.0.into() },
        ..container::Style::default()
    })
    .into()
}

fn method_segment<'a>(c: &Colors, label: &str, active: bool, msg: Message) -> El<'a> {
    let cc = *c;
    button(
        container(text(label.to_string()).size(12.5).color(if active { cc.text } else { cc.text_secondary }).font(SEMIBOLD))
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(move |_t, status| {
        let hovered = matches!(status, button::Status::Hovered);
        let bg = if active {
            Some(if hovered { Color { a: 0.22, ..cc.accent } } else { cc.accent_soft })
        } else if hovered {
            Some(cc.hover)
        } else {
            None
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { cc.accent } else { cc.text_secondary },
            border: Border { radius: 9.0.into(), ..Border::default() },
            shadow: Shadow::default(),
        }
    })
    .on_press(msg)
    .into()
}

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
            let border_color = match status {
                text_input::Status::Focused => cc.accent,
                text_input::Status::Hovered => cc.accent_hover,
                _ => cc.border_strong,
            };
            st.border = Border { color: border_color, width: 1.0, radius: 10.0.into() };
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
    let fg = if enabled { cc.text_on_accent } else { cc.text_muted };
    let mut content = Row::new().spacing(8).align_y(Alignment::Center);
    if let Some(ic) = icon_name {
        content = content.push(icons::icon(ic, 15.0, fg));
    }
    content = content.push(text(label.to_string()).size(14).color(fg).font(SEMIBOLD));
    button(container(content).width(Length::Fill).align_x(Alignment::Center))
        .width(Length::Fill)
        .padding([11, 14])
        .style(move |_t, status| {
            let bg = if !enabled {
                Color { a: 0.30, ..cc.accent }
            } else {
                match status {
                    button::Status::Hovered => cc.accent_hover,
                    _ => cc.accent,
                }
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border { radius: 10.0.into(), ..Border::default() },
                shadow: Shadow::default(),
            }
        })
        .on_press_maybe(msg)
        .into()
}

fn secondary_button<'a>(c: &Colors, label: &str, icon_name: Option<&str>, msg: Option<Message>) -> El<'a> {
    let cc = *c;
    let fg = cc.text;
    let mut content = Row::new().spacing(7).align_y(Alignment::Center);
    if let Some(ic) = icon_name {
        content = content.push(icons::icon(ic, 14.0, fg));
    }
    content = content.push(text(label.to_string()).size(13.5).color(fg).font(SEMIBOLD));
    button(container(content).width(Length::Fill).align_x(Alignment::Center))
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_t, status| {
            let bg = match status {
                button::Status::Hovered => Some(cc.hover),
                button::Status::Pressed => Some(cc.active),
                _ => None,
            };
            button::Style {
                background: bg.map(Background::Color),
                text_color: cc.text,
                border: Border { color: cc.border_strong, width: 1.0, radius: 10.0.into() },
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
        .padding([5, 8])
        .style(move |_t, status| button::Style {
            background: None,
            text_color: if matches!(status, button::Status::Hovered) { cc.accent_hover } else { cc.accent },
            border: Border::default(),
            shadow: Shadow::default(),
        })
        .on_press(msg)
        .into()
}

fn quiet_action<'a>(c: &Colors, label: &str, msg: Message) -> El<'a> {
    let cc = *c;
    button(text(label.to_string()).size(12.5).color(cc.text_secondary).font(SEMIBOLD))
        .padding([5, 8])
        .style(move |_t, status| button::Style {
            background: None,
            text_color: if matches!(status, button::Status::Hovered) { cc.text } else { cc.text_secondary },
            border: Border::default(),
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
        .padding(10)
        .style(move |_t| container::Style {
            background: Some(Background::Color(Color { a: 0.12, ..cc.warning })),
            border: Border { color: Color { a: 0.5, ..cc.warning }, width: 1.0, radius: 10.0.into() },
            ..container::Style::default()
        })
        .into()
}

fn token_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let l = &app.login;
    let cc = *c;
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
            Message::OpenUrl("https://github.com/settings/tokens".into()),
        )))
        .push(Space::new(Length::Shrink, Length::Fixed(16.0)))
        .push(centered(
            "Classic tokens need the repo, read:org, gist, notifications, workflow, read:user and user:email scopes. Fine-grained tokens use the permissions you grant them.",
            11.5,
            c.text_muted,
            Font::DEFAULT,
        ))
        .push(Space::new(Length::Shrink, Length::Fixed(8.0)))
        .push(centered("Stored only in Windows Credential Manager.", 11.5, c.text_muted, Font::DEFAULT))
        .into()
}

fn oauth_panel<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let l = &app.login;
    let mut col = Column::new().spacing(0).width(Length::Fill).align_x(Alignment::Center);

    col = col.push(centered(
        "Sign in with GitHub's device flow using your own OAuth App Client ID. Patchwork ships no client secret.",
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

    if let Some(device) = &l.device {
        col = col.push(Space::new(Length::Shrink, Length::Fixed(10.0)));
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
                        "Waiting for authorization at {} — the code expires at {}. Patchwork polls automatically.",
                        device.verification_uri,
                        util::format_timestamp_time(device.expires_at)
                    ),
                    11.5,
                    c.text_muted,
                    Font::DEFAULT,
                )),
        )
        .width(Length::Fill)
        .padding(16)
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.surface)),
            border: Border { color: cc.border, width: 1.0, radius: 10.0.into() },
            ..container::Style::default()
        });
        col = col.push(code_box);
        col = col.push(Space::new(Length::Shrink, Length::Fixed(10.0)));
        col = col.push(center_row(quiet_action(
            c,
            "Cancel sign-in",
            Message::Login(LoginMsg::DeviceFlowCancel),
        )));
    } else {
        col = col.push(Space::new(Length::Shrink, Length::Fixed(10.0)));
        col = col.push(primary_button(
            c,
            "Continue with GitHub",
            Some("login"),
            if l.busy { None } else { Some(Message::Login(LoginMsg::StartDeviceFlow)) },
        ));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(8.0)));
        col = col.push(center_row(link_action(
            c,
            "Create an OAuth App",
            Some("external"),
            Message::OpenUrl("https://github.com/settings/developers".into()),
        )));
        col = col.push(Space::new(Length::Shrink, Length::Fixed(14.0)));
        col = col.push(centered(
            "Your Client ID is saved in your settings. Tokens are stored only in Windows Credential Manager.",
            11.5,
            c.text_muted,
            Font::DEFAULT,
        ));
    }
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
                .padding([9, 11])
                .style(move |_t| container::Style {
                    background: Some(Background::Color(cc.surface)),
                    border: Border { color: cc.border, width: 1.0, radius: 10.0.into() },
                    ..container::Style::default()
                }),
        );
    }
    col.into()
}

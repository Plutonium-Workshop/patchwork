//! Dashboard: a minimal Material 3-style landing page with the Patchwork wordmark.
//!
//! It shows the large Patchwork wordmark and three entry buttons: local Git,
//! GitHub and Cloudflare. Each button opens its section.

use crate::app::App;
use crate::message::Message;
use crate::state::{LocalMsg, LoginMsg, Route, TutorialMsg, TUTORIAL_STEP_COUNT};
use crate::ui::common::*;
use crate::ui::style::ButtonKind;
use iced::widget::text::Wrapping;
use iced::widget::{container, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Length};

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let cc = *c;
    let bg = if c.is_dark { Color::from_rgb8(0, 0, 0) } else { c.bg };
    let guest = !app.signed_in() && app.login.guest;

    let actions = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(btn_lg_icon(c, "fa-folder-open", "Continue locally", Some(Message::Nav(Route::Local)), ButtonKind::Primary))
        .push(btn_lg_icon(c, "fa-folder-tree", "Continue with GitHub", Some(Message::Nav(Route::Repositories)), ButtonKind::Secondary))
        .push(btn_lg_icon(c, "fa-cloud", "Continue with Cloudflare", Some(Message::Nav(Route::Cloudflare)), ButtonKind::Outlined));

    let mut content = Column::new()
        .spacing(0)
        .align_x(Alignment::Center)
        .push(wordmark(c.is_dark, 520.0))
        .push(Space::new(Length::Shrink, Length::Fixed(22.0)))
        .push(text("Choose where to work").size(14).color(c.text_secondary))
        .push(Space::new(Length::Shrink, Length::Fixed(22.0)))
        .push(actions);

    if let Some(repo) = app.resume_repo.clone() {
        let opened = if repo.last_opened > 0 {
            format!("Last opened {}", crate::util::relative_time_now(repo.last_opened))
        } else {
            "Open in this window".to_string()
        };
        let label_font = iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT };
        let details = Column::new()
            .spacing(2)
            .width(Length::Fill)
            .push(text("WHERE YOU LEFT OFF".to_string()).size(10.5).color(c.text_secondary).font(label_font))
            .push(text(repo.name.clone()).size(15).color(c.text).font(label_font))
            .push(
                text(repo.path.clone())
                    .size(11.5)
                    .color(c.text_muted)
                    .font(crate::ui::common::MONO)
                    .wrapping(Wrapping::Word),
            )
            .push(text(opened).size(11.5).color(c.text_secondary));
        let mut row = Row::new()
            .spacing(12)
            .align_y(Alignment::Center)
            .push(icons::icon("fa-folder-open", 18.0, c.accent))
            .push(details)
            .push(btn_icon_sm(
                c,
                "folder-open",
                "Open repository",
                Some(Message::Local(LocalMsg::OpenRepo(repo.path.clone()))),
                ButtonKind::Primary,
            ));
        if app.vscode.is_some() {
            row = row.push(btn_icon_sm(
                c,
                "code",
                "Open in VS Code",
                Some(Message::Local(LocalMsg::OpenInVscode(repo.path.clone()))),
                ButtonKind::Secondary,
            ));
        }
        content = content.push(Space::new(Length::Shrink, Length::Fixed(20.0)));
        content = content.push(
            container(row)
                .width(Length::Fill)
                .max_width(680.0)
                .padding([12, 16])
                .style(move |_t| container::Style {
                    background: Some(Background::Color(cc.surface)),
                    border: Border { color: cc.border, width: 1.0, radius: 16.0.into() },
                    ..container::Style::default()
                }),
        );
    }

    if guest {
        content = content.push(Space::new(Length::Shrink, Length::Fixed(20.0)));
        content = content.push(
            container(
                Row::new()
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .push(icons::icon("fa-user", 16.0, c.accent))
                    .push(
                        Column::new()
                            .spacing(2)
                            .width(Length::Fill)
                            .push(text("You are browsing as a guest".to_string()).size(13).color(c.text).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT }))
                            .push(text("Local repositories and tools are ready to use. Sign in for GitHub repositories, issues, pull requests and notifications.".to_string()).size(12).color(c.text_secondary).wrapping(Wrapping::Word)),
                    )
                    .push(btn(c, "Sign in", Some(Message::Login(LoginMsg::BackToLogin)), ButtonKind::Secondary)),
            )
            .width(Length::Fill)
            .max_width(680.0)
            .padding([12, 16])
            .style(move |_t| container::Style {
                background: Some(Background::Color(cc.surface)),
                border: Border { color: cc.border, width: 1.0, radius: 16.0.into() },
                ..container::Style::default()
            }),
        );
    }

    content = content.push(Space::new(Length::Shrink, Length::Fixed(16.0)));
    let tour_label = format!("New here? Take the {TUTORIAL_STEP_COUNT}-step tour");
    content = content.push(btn_icon(
        c,
        "fa-graduation-cap",
        Some(tour_label.as_str()),
        Some(Message::Tutorial(TutorialMsg::Open)),
        ButtonKind::Ghost,
    ));

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(20)
        .style(move |_t| container::Style {
            background: Some(Background::Color(bg)),
            text_color: Some(cc.text),
            ..container::Style::default()
        })
        .into()
}

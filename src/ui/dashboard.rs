//! Dashboard: a minimal Material 3-style landing page with the Patchwork wordmark.
//!
//! It shows the large Patchwork wordmark and three entry buttons: local Git,
//! GitHub and Cloudflare. Each button opens its section.

use crate::app::App;
use crate::message::Message;
use crate::state::Route;
use crate::ui::common::*;
use crate::ui::style::ButtonKind;
use iced::widget::{container, Column, Row, Space};
use iced::{Alignment, Background, Color, Length};

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let cc = *c;
    let bg = if c.is_dark { Color::from_rgb8(0, 0, 0) } else { c.bg };

    let actions = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(btn_lg(c, "Continue locally", Some(Message::Nav(Route::Local)), ButtonKind::Primary))
        .push(btn_lg(c, "Continue with GitHub", Some(Message::Nav(Route::Repositories)), ButtonKind::Secondary))
        .push(btn_lg(c, "Continue with Cloudflare", Some(Message::Nav(Route::Cloudflare)), ButtonKind::Outlined));

    let content = Column::new()
        .spacing(0)
        .align_x(Alignment::Center)
        .push(wordmark(c.is_dark, 520.0))
        .push(Space::new(Length::Shrink, Length::Fixed(26.0)))
        .push(text("Choose where to work").size(14).color(c.text_secondary))
        .push(Space::new(Length::Shrink, Length::Fixed(28.0)))
        .push(actions);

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

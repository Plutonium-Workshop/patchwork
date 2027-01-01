//! Dashboard: a quiet landing page in the style of the Patchwork website.
//!
//! It shows the large Patchwork wordmark and three entry buttons: local Git,
//! GitHub and Cloudflare. Each button opens its section.

use crate::app::App;
use crate::message::Message;
use crate::state::Route;
use crate::theme::Colors;
use crate::ui::common::*;
use iced::widget::{button, container, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Font, Length, Shadow};

const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let cc = *c;
    let bg = if c.is_dark { Color::from_rgb8(0, 0, 0) } else { c.bg };

    let actions = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(action_button(c, "Continue locally", Message::Nav(Route::Local), true))
        .push(action_button(c, "Continue with GitHub", Message::Nav(Route::Repositories), false))
        .push(action_button(c, "Continue with Cloudflare", Message::Nav(Route::Cloudflare), false));

    let content = Column::new()
        .spacing(0)
        .align_x(Alignment::Center)
        .push(wordmark(c.is_dark, 540.0))
        .push(Space::new(Length::Shrink, Length::Fixed(34.0)))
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

/// Website-style button: mint filled for the primary action, outlined for the others.
fn action_button<'a>(c: &Colors, label: &str, msg: Message, primary: bool) -> El<'a> {
    let cc = *c;
    let fg = if primary { cc.text_on_accent } else { cc.text };
    button(text(label.to_string()).size(14).color(fg).font(SEMIBOLD))
        .padding([11, 16])
        .style(move |_t, status| {
            if primary {
                let bg = match status {
                    button::Status::Hovered => cc.accent_hover,
                    _ => cc.accent,
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: fg,
                    border: Border { color: cc.accent, width: 1.0, radius: 10.0.into() },
                    shadow: Shadow::default(),
                }
            } else {
                let (bg, border_color) = match status {
                    button::Status::Hovered => (Some(cc.hover), cc.alpha(cc.accent, 0.55)),
                    button::Status::Pressed => (Some(cc.active), cc.accent),
                    _ => (None, cc.border_strong),
                };
                button::Style {
                    background: bg.map(Background::Color),
                    text_color: cc.text,
                    border: Border { color: border_color, width: 1.0, radius: 10.0.into() },
                    shadow: Shadow::default(),
                }
            }
        })
        .on_press(msg)
        .into()
}

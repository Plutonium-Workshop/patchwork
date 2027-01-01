//! Shared widget styling. Every style derives from the active `Colors` palette so all
//! screens stay consistent across themes and accent colors.

use crate::theme::Colors;
use iced::widget::{button, container, text_input, text_editor, toggler, checkbox, pick_list, progress_bar, rule, scrollable, svg};
use iced::{Background, Border, Color, Shadow, Vector};

pub const RADIUS: f32 = 7.0;
pub const RADIUS_SM: f32 = 5.0;

fn border(color: Color, width: f32) -> Border {
    Border { color, width, radius: RADIUS.into() }
}

fn border_sm(color: Color, width: f32) -> Border {
    Border { color, width, radius: RADIUS_SM.into() }
}

// ---------- Containers ----------

pub fn app_bg(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.bg)),
        text_color: Some(colors.text),
        ..Default::default()
    }
}

pub fn surface(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.surface)),
        text_color: Some(colors.text),
        ..Default::default()
    }
}

pub fn elevated(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.elevated)),
        text_color: Some(colors.text),
        border: border(colors.border, 1.0),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.35), offset: Vector::new(0.0, 6.0), blur_radius: 24.0 },
        ..Default::default()
    }
}

pub fn card(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.surface)),
        text_color: Some(colors.text),
        border: border(colors.border, 1.0),
        ..Default::default()
    }
}

pub fn card_pad(colors: &Colors) -> container::Style {
    card(colors)
}

pub fn sidebar(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(if colors.is_dark { colors.bg } else { colors.surface })),
        text_color: Some(colors.text),
        ..Default::default()
    }
}

pub fn titlebar(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(if colors.is_dark { colors.bg } else { colors.surface })),
        text_color: Some(colors.text),
        ..Default::default()
    }
}

pub fn statusbar(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(if colors.is_dark { colors.bg } else { colors.surface })),
        text_color: Some(colors.text_secondary),
        border: Border { color: colors.border, width: 1.0, radius: 0.0.into() },
        ..Default::default()
    }
}

pub fn divider(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.border)),
        ..Default::default()
    }
}

pub fn input(colors: &Colors) -> text_input::Style {
    text_input::Style {
        background: Background::Color(colors.input_bg),
        border: border_sm(colors.border_strong, 1.0),
        icon: colors.text_muted,
        placeholder: colors.text_muted,
        value: colors.text,
        selection: colors.selection,
    }
}

/// Text input style closure with hover and focus feedback.
pub fn text_input_focus(colors: &Colors) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let mut st = input(&c);
        match status {
            text_input::Status::Focused => {
                st.border = Border { color: c.accent, width: 1.0, radius: RADIUS_SM.into() };
            }
            text_input::Status::Hovered => {
                st.border = Border { color: c.accent_hover, width: 1.0, radius: RADIUS_SM.into() };
            }
            _ => {}
        }
        st
    }
}

pub fn editor(colors: &Colors) -> text_editor::Style {
    text_editor::Style {
        background: Background::Color(colors.input_bg),
        border: border_sm(colors.border, 1.0),
        icon: colors.text_secondary,
        placeholder: colors.text_muted,
        value: colors.text,
        selection: colors.selection,
    }
}

pub fn toggler_style(colors: &Colors) -> toggler::Style {
    toggler::Style {
        background: colors.active,
        background_border_width: 1.0,
        background_border_color: colors.border_strong,
        foreground: colors.text_secondary,
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
    }
}

pub fn toggler_style_checked(colors: &Colors) -> toggler::Style {
    toggler::Style {
        background: colors.accent,
        background_border_width: 1.0,
        background_border_color: colors.accent,
        foreground: colors.text_on_accent,
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
    }
}

pub fn toggler_style_hovered(colors: &Colors) -> toggler::Style {
    toggler::Style {
        background: colors.active,
        background_border_width: 1.0,
        background_border_color: colors.accent,
        foreground: colors.text,
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
    }
}

pub fn checkbox_style(colors: &Colors) -> checkbox::Style {
    checkbox::Style {
        background: Background::Color(colors.input_bg),
        border: border_sm(colors.border_strong, 1.0),
        icon_color: colors.text,
        text_color: Some(colors.text),
    }
}

pub fn checkbox_checked(colors: &Colors) -> checkbox::Style {
    checkbox::Style {
        background: Background::Color(colors.accent),
        border: border_sm(colors.accent, 1.0),
        icon_color: colors.text_on_accent,
        text_color: Some(colors.text),
    }
}

pub fn pick_list_style(colors: &Colors) -> pick_list::Style {
    pick_list::Style {
        text_color: colors.text,
        placeholder_color: colors.text_muted,
        handle_color: colors.text_secondary,
        background: Background::Color(colors.input_bg),
        border: border_sm(colors.border_strong, 1.0),
    }
}

pub fn progress_style(colors: &Colors) -> progress_bar::Style {
    progress_bar::Style {
        background: Background::Color(colors.active),
        bar: Background::Color(colors.accent),
        border: Border { color: colors.active, width: 0.0, radius: 3.0.into() },
    }
}

pub fn rule_style(colors: &Colors) -> rule::Style {
    rule::Style {
        color: colors.border,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        width: 1,
    }
}

pub fn scrollable_style(colors: &Colors) -> scrollable::Style {
    let rail = scrollable::Rail {
        background: None,
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
        scroller: scrollable::Scroller {
            color: colors.alpha(colors.text_muted, 0.45),
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 4.0.into() },
        },
    };
    scrollable::Style { container: container::Style::default(), vertical_rail: rail, horizontal_rail: rail, gap: None }
}

pub fn svg_style(colors: &Colors) -> svg::Style {
    svg::Style { color: Some(colors.text) }
}

// ---------- Buttons ----------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Subtle,
    Danger,
    Success,
    Link,
}

pub fn button_style(colors: &Colors, kind: ButtonKind) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let (bg, fg, bd) = match kind {
            ButtonKind::Primary => {
                let bg = match status {
                    button::Status::Hovered => c.accent_hover,
                    button::Status::Pressed => c.accent,
                    _ => c.accent,
                };
                (Some(bg), c.text_on_accent, c.accent)
            }
            ButtonKind::Secondary => {
                let bg = match status {
                    button::Status::Hovered => c.hover,
                    button::Status::Pressed => c.active,
                    _ => c.elevated,
                };
                (Some(bg), c.text, c.border_strong)
            }
            ButtonKind::Ghost => {
                let bg = match status {
                    button::Status::Hovered => Some(c.hover),
                    button::Status::Pressed => Some(c.active),
                    _ => None,
                };
                (bg, c.text, Color::TRANSPARENT)
            }
            ButtonKind::Subtle => {
                let bg = match status {
                    button::Status::Hovered => Some(c.hover),
                    button::Status::Pressed => Some(c.active),
                    _ => None,
                };
                (bg, c.text_secondary, Color::TRANSPARENT)
            }
            ButtonKind::Danger => {
                let bg = match status {
                    button::Status::Hovered => c.alpha(c.danger, 0.18),
                    button::Status::Pressed => c.alpha(c.danger, 0.26),
                    _ => c.alpha(c.danger, 0.10),
                };
                (Some(bg), c.danger, c.alpha(c.danger, 0.45))
            }
            ButtonKind::Success => {
                let bg = match status {
                    button::Status::Hovered => c.success,
                    _ => c.alpha(c.success, 0.16),
                };
                (Some(bg), if status == button::Status::Hovered { c.text_on_accent } else { c.success }, c.alpha(c.success, 0.4))
            }
            ButtonKind::Link => {
                let bg = None;
                (bg, if status == button::Status::Hovered { c.accent_hover } else { c.accent }, Color::TRANSPARENT)
            }
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if matches!(status, button::Status::Disabled) && kind != ButtonKind::Link {
                c.text_muted
            } else {
                fg
            },
            border: Border { color: bd, width: if kind == ButtonKind::Link || kind == ButtonKind::Ghost || kind == ButtonKind::Subtle { 0.0 } else { 1.0 }, radius: RADIUS_SM.into() },
            shadow: Shadow::default(),
        }
    }
}

pub fn window_control(colors: &Colors, close: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let bg = match (status, close) {
            (button::Status::Hovered, true) => Some(Color::from_rgb(0.77, 0.22, 0.25)),
            (button::Status::Pressed, true) => Some(Color::from_rgb(0.68, 0.18, 0.21)),
            (button::Status::Hovered, false) => Some(c.hover),
            (button::Status::Pressed, false) => Some(c.active),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if close && matches!(status, button::Status::Hovered | button::Status::Pressed) { Color::WHITE } else { c.text_secondary },
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 0.0.into() },
            shadow: Shadow::default(),
        }
    }
}

/// A titlebar button that does not consume clicks on press (used with MouseArea drag).
pub fn titlebar_icon_button(colors: &Colors, active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Some(c.hover),
            button::Status::Pressed => Some(c.active),
            _ => if active { Some(c.accent_soft) } else { None },
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.accent } else { c.text_secondary },
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 6.0.into() },
            shadow: Shadow::default(),
        }
    }
}

pub fn nav_item(colors: &Colors, active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Some(c.hover),
            button::Status::Pressed => Some(c.active),
            _ => if active { Some(c.accent_soft) } else { None },
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.accent } else { c.text_secondary },
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 6.0.into() },
            shadow: Shadow::default(),
        }
    }
}

pub fn tab_style(colors: &Colors, active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Some(c.hover),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.text } else { c.text_secondary },
            border: Border {
                color: if active { c.accent } else { Color::TRANSPARENT },
                width: 0.0,
                radius: 0.0.into(),
            },
            shadow: Shadow::default(),
        }
    }
}

// ---------- Badges ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadgeKind {
    Neutral,
    Accent,
    Success,
    Danger,
    Warning,
    Info,
    Purple,
}

pub fn badge(colors: &Colors, kind: BadgeKind) -> container::Style {
    let base = match kind {
        BadgeKind::Neutral => colors.text_secondary,
        BadgeKind::Accent => colors.accent,
        BadgeKind::Success => colors.success,
        BadgeKind::Danger => colors.danger,
        BadgeKind::Warning => colors.warning,
        BadgeKind::Info => colors.info,
        BadgeKind::Purple => colors.purple,
    };
    container::Style {
        background: Some(Background::Color(colors.alpha(base, if colors.is_dark { 0.14 } else { 0.12 }))),
        border: Border { color: colors.alpha(base, 0.35), width: 1.0, radius: 20.0.into() },
        text_color: Some(base),
        ..Default::default()
    }
}

pub fn badge_solid(colors: &Colors, kind: BadgeKind) -> container::Style {
    let (bg, fg) = match kind {
        BadgeKind::Accent => (colors.accent, colors.text_on_accent),
        BadgeKind::Success => (colors.success, colors.text_on_accent),
        BadgeKind::Danger => (colors.danger, colors.text_on_accent),
        BadgeKind::Warning => (colors.warning, colors.text_on_accent),
        BadgeKind::Info => (colors.info, colors.text_on_accent),
        _ => (colors.active, colors.text),
    };
    container::Style {
        background: Some(Background::Color(bg)),
        border: Border { color: color_transparent(), width: 0.0, radius: 20.0.into() },
        text_color: Some(fg),
        ..Default::default()
    }
}

pub fn color_transparent() -> Color {
    Color::TRANSPARENT
}

pub fn pill_button(colors: &Colors, active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let bg = match (status, active) {
            (button::Status::Hovered, _) => Some(c.hover),
            (button::Status::Pressed, _) => Some(c.active),
            (_, true) => Some(c.accent_soft),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.accent } else { c.text_secondary },
            border: Border { color: if active { c.alpha(c.accent, 0.4) } else { c.border }, width: 1.0, radius: 20.0.into() },
            shadow: Shadow::default(),
        }
    }
}

pub fn modal_backdrop(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.overlay)),
        ..Default::default()
    }
}

/// Backdrop style for a fading overlay: `visibility` is 0 (transparent) to 1 (full dim).
pub fn modal_backdrop_alpha(colors: &Colors, visibility: f32) -> container::Style {
    let a = (colors.overlay.a * visibility.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    container::Style {
        background: Some(Background::Color(Color { a, ..colors.overlay })),
        ..Default::default()
    }
}

pub fn toast_style(colors: &Colors, kind: BadgeKind) -> container::Style {
    let base = match kind {
        BadgeKind::Success => colors.success,
        BadgeKind::Danger => colors.danger,
        BadgeKind::Warning => colors.warning,
        _ => colors.accent,
    };
    container::Style {
        background: Some(Background::Color(colors.elevated)),
        border: Border { color: colors.alpha(base, 0.55), width: 1.0, radius: RADIUS.into() },
        text_color: Some(colors.text),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.45), offset: Vector::new(0.0, 8.0), blur_radius: 24.0 },
        ..Default::default()
    }
}

pub fn tooltip_style(colors: &Colors) -> impl Fn(&iced::Theme) -> container::Style + 'static {
    let c = *colors;
    move |_theme| container::Style {
        background: Some(Background::Color(if c.is_dark { c.tooltip_bg } else { c.text })),
        text_color: Some(if c.is_dark { c.text } else { Color::WHITE }),
        border: Border { color: if c.is_dark { c.border_strong } else { c.text }, width: 1.0, radius: RADIUS_SM.into() },
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.35), offset: Vector::new(0.0, 4.0), blur_radius: 12.0 },
        ..Default::default()
    }
}

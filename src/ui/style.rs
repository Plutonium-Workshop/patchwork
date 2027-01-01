//! Shared widget styling. Every style derives from the active `Colors` palette so all
//! screens stay consistent across themes and accent colors.

use crate::theme::Colors;
use iced::widget::{button, container, text_input, text_editor, toggler, checkbox, pick_list, progress_bar, rule, scrollable, svg};
use iced::{Background, Border, Color, Shadow, Vector};

// Material 3-inspired shape scale: extra-small chips, small fields, medium cards,
// large dialogs and fully rounded buttons and navigation indicators.
pub const RADIUS_XS: f32 = 8.0;
pub const RADIUS_SM: f32 = 12.0;
pub const RADIUS: f32 = 16.0;
pub const RADIUS_MD: f32 = 24.0;
pub const RADIUS_PILL: f32 = 999.0;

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
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, if colors.is_dark { 0.42 } else { 0.16 }), offset: Vector::new(0.0, 6.0), blur_radius: 24.0 },
        ..Default::default()
    }
}

/// Elevated dialog/menu surface with the Material 3 large shape.
pub fn dialog(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.elevated)),
        text_color: Some(colors.text),
        border: Border { color: colors.border, width: 1.0, radius: RADIUS_MD.into() },
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, if colors.is_dark { 0.50 } else { 0.20 }), offset: Vector::new(0.0, 12.0), blur_radius: 36.0 },
        ..Default::default()
    }
}

/// Filled card: one tonal step above the page canvas, with a quiet outline.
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

/// Navigation drawer surface. It stays tonal against the page canvas on every theme.
pub fn sidebar(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.surface)),
        text_color: Some(colors.text),
        ..Default::default()
    }
}

pub fn titlebar(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.bg)),
        text_color: Some(colors.text),
        ..Default::default()
    }
}

pub fn statusbar(colors: &Colors) -> container::Style {
    container::Style {
        background: Some(Background::Color(colors.surface)),
        text_color: Some(colors.text_secondary),
        border: Border { color: colors.border, width: 0.0, radius: 0.0.into() },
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
        border: border_sm(colors.border, 1.0),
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
                st.border = Border { color: c.accent, width: 2.0, radius: RADIUS_SM.into() };
            }
            text_input::Status::Hovered => {
                st.border = Border { color: c.border_strong, width: 1.0, radius: RADIUS_SM.into() };
            }
            _ => {}
        }
        st
    }
}

/// Rounded search field used in the top app bar and command palette.
pub fn search_input(colors: &Colors) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let mut st = input(&c);
        st.background = Background::Color(c.surface);
        st.border = match status {
            text_input::Status::Focused => Border { color: c.accent, width: 2.0, radius: RADIUS_PILL.into() },
            text_input::Status::Hovered => Border { color: c.border_strong, width: 1.0, radius: RADIUS_PILL.into() },
            _ => Border { color: c.border, width: 1.0, radius: RADIUS_PILL.into() },
        };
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
        border: Border { color: colors.border_strong, width: 1.5, radius: 5.0.into() },
        icon_color: colors.text,
        text_color: Some(colors.text),
    }
}

pub fn checkbox_checked(colors: &Colors) -> checkbox::Style {
    checkbox::Style {
        background: Background::Color(colors.accent),
        border: Border { color: colors.accent, width: 1.5, radius: 5.0.into() },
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
        border: border_sm(colors.border, 1.0),
    }
}

pub fn progress_style(colors: &Colors) -> progress_bar::Style {
    progress_bar::Style {
        background: Background::Color(colors.active),
        bar: Background::Color(colors.accent),
        border: Border { color: colors.active, width: 0.0, radius: 4.0.into() },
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
    Outlined,
    Ghost,
    Subtle,
    Danger,
    Success,
    Link,
}

/// Darker fill for pressed filled buttons (Material 3 pressed state).
pub fn press_shade(color: Color) -> Color {
    Color { r: color.r * 0.86, g: color.g * 0.86, b: color.b * 0.86, a: color.a }
}

/// Neutral fill used when a button is disabled, so labels stay readable in every theme.
fn disabled_fill(c: &Colors) -> Color {
    c.alpha(c.text_muted, 0.10)
}

/// Material 3-inspired button family: filled (Primary), filled tonal (Secondary),
/// outlined (Outlined), text (Ghost / Subtle / Link) and tonal error/positive
/// (Danger / Success). All use pill shapes and layered hover/pressed tints.
pub fn button_style(colors: &Colors, kind: ButtonKind) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let disabled = matches!(status, button::Status::Disabled);
        let (bg, fg, bd, bw, radius) = match kind {
            ButtonKind::Primary => {
                let bg = match status {
                    button::Status::Hovered => c.accent_hover,
                    button::Status::Pressed => press_shade(c.accent),
                    button::Status::Disabled => disabled_fill(&c),
                    _ => c.accent,
                };
                (Some(bg), c.text_on_accent, Color::TRANSPARENT, 0.0, RADIUS_MD)
            }
            ButtonKind::Secondary => {
                let bg = match status {
                    button::Status::Hovered => Color { a: 0.26, ..c.accent },
                    button::Status::Pressed => Color { a: 0.34, ..c.accent },
                    button::Status::Disabled => disabled_fill(&c),
                    _ => c.accent_soft,
                };
                (Some(bg), c.accent, Color::TRANSPARENT, 0.0, RADIUS_MD)
            }
            ButtonKind::Outlined => {
                let bg = match status {
                    button::Status::Hovered => Some(c.hover),
                    button::Status::Pressed => Some(c.active),
                    _ => None,
                };
                let border = match status {
                    button::Status::Hovered => c.alpha(c.accent, 0.55),
                    button::Status::Pressed => c.accent,
                    button::Status::Disabled => c.border,
                    _ => c.border_strong,
                };
                (bg, c.text, border, 1.0, RADIUS_MD)
            }
            ButtonKind::Ghost => {
                let bg = match status {
                    button::Status::Hovered => Some(c.hover),
                    button::Status::Pressed => Some(c.active),
                    _ => None,
                };
                (bg, c.text, Color::TRANSPARENT, 0.0, RADIUS_MD)
            }
            ButtonKind::Subtle => {
                let bg = match status {
                    button::Status::Hovered => Some(c.hover),
                    button::Status::Pressed => Some(c.active),
                    _ => None,
                };
                (bg, c.text_secondary, Color::TRANSPARENT, 0.0, RADIUS_MD)
            }
            ButtonKind::Danger => {
                let bg = match status {
                    button::Status::Hovered => c.alpha(c.danger, 0.22),
                    button::Status::Pressed => c.alpha(c.danger, 0.30),
                    button::Status::Disabled => disabled_fill(&c),
                    _ => c.alpha(c.danger, 0.13),
                };
                (Some(bg), c.danger, Color::TRANSPARENT, 0.0, RADIUS_MD)
            }
            ButtonKind::Success => {
                let bg = match status {
                    button::Status::Hovered => c.alpha(c.success, 0.24),
                    button::Status::Pressed => c.alpha(c.success, 0.32),
                    button::Status::Disabled => disabled_fill(&c),
                    _ => c.alpha(c.success, 0.14),
                };
                (Some(bg), c.success, Color::TRANSPARENT, 0.0, RADIUS_MD)
            }
            ButtonKind::Link => {
                let bg = match status {
                    button::Status::Hovered => Some(c.alpha(c.accent, 0.10)),
                    button::Status::Pressed => Some(c.alpha(c.accent, 0.16)),
                    _ => None,
                };
                (bg, if matches!(status, button::Status::Hovered) { c.accent_hover } else { c.accent }, Color::TRANSPARENT, 0.0, RADIUS_XS)
            }
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if disabled && kind != ButtonKind::Link { c.text_secondary } else { fg },
            border: Border { color: bd, width: bw, radius: radius.into() },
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
            button::Status::Hovered => Some(if active { Color { a: 0.24, ..c.accent } } else { c.hover }),
            button::Status::Pressed => Some(if active { Color { a: 0.32, ..c.accent } } else { c.active }),
            _ => if active { Some(c.accent_soft) } else { None },
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.accent } else { c.text_secondary },
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: RADIUS_MD.into() },
            shadow: Shadow::default(),
        }
    }
}

/// Navigation drawer item: the active destination gets a full pill-shaped tonal indicator.
pub fn nav_item(colors: &Colors, active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Some(if active { Color { a: 0.24, ..c.accent } } else { c.hover }),
            button::Status::Pressed => Some(if active { Color { a: 0.32, ..c.accent } } else { c.active }),
            _ => if active { Some(c.accent_soft) } else { None },
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.accent } else { c.text_secondary },
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: RADIUS_MD.into() },
            shadow: Shadow::default(),
        }
    }
}

/// Tab chip: the active tab is a filled tonal pill, matching the navigation indicator.
pub fn tab_style(colors: &Colors, active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style + 'static {
    let c = *colors;
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => Some(if active { Color { a: 0.24, ..c.accent } } else { c.hover }),
            button::Status::Pressed => Some(if active { Color { a: 0.32, ..c.accent } } else { c.active }),
            _ => if active { Some(c.accent_soft) } else { None },
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.accent } else { c.text_secondary },
            border: Border { color: Color::TRANSPARENT, width: 0.0, radius: RADIUS_SM.into() },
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
        border: Border { color: colors.alpha(base, 0.30), width: 1.0, radius: RADIUS_XS.into() },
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
        border: Border { color: color_transparent(), width: 0.0, radius: RADIUS_XS.into() },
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
            (button::Status::Hovered, true) => Some(Color { a: 0.24, ..c.accent }),
            (button::Status::Pressed, true) => Some(Color { a: 0.32, ..c.accent }),
            (_, true) => Some(c.accent_soft),
            (button::Status::Hovered, false) => Some(c.hover),
            (button::Status::Pressed, false) => Some(c.active),
            _ => None,
        };
        button::Style {
            background: bg.map(Background::Color),
            text_color: if active { c.accent } else { c.text_secondary },
            border: Border { color: if active { c.alpha(c.accent, 0.35) } else { c.border }, width: 1.0, radius: RADIUS_MD.into() },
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
        border: Border { color: colors.alpha(base, 0.45), width: 1.0, radius: RADIUS_SM.into() },
        text_color: Some(colors.text),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, if colors.is_dark { 0.45 } else { 0.18 }), offset: Vector::new(0.0, 8.0), blur_radius: 24.0 },
        ..Default::default()
    }
}

pub fn tooltip_style(colors: &Colors) -> impl Fn(&iced::Theme) -> container::Style + 'static {
    let c = *colors;
    move |_theme| container::Style {
        background: Some(Background::Color(if c.is_dark { c.tooltip_bg } else { c.text })),
        text_color: Some(if c.is_dark { c.text } else { Color::WHITE }),
        border: Border { color: if c.is_dark { c.border_strong } else { c.text }, width: 1.0, radius: RADIUS_XS.into() },
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.35), offset: Vector::new(0.0, 4.0), blur_radius: 12.0 },
        ..Default::default()
    }
}

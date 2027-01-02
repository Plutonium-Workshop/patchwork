//! Shared UI building blocks used by every screen.
//!
//! Iced 0.13 widget `.style()` methods take closures, while [`style`] exposes plain
//! style values. These helpers wrap both so screens stay short and consistent.

#![allow(dead_code)]

use crate::message::Message;
use crate::state::Load;
use crate::theme::Colors;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{
    button, checkbox, container, pick_list, scrollable, text_editor, text_input, toggler, Column, Row,
    Space,
};
use iced::{Alignment, Color, Element, Font, Length, Padding};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

pub use crate::icons;

/// Main element type used by every view function.
pub type El<'a> = Element<'a, Message>;

pub const MONO: Font = Font::MONOSPACE;

const FONT_BOLD: Font = Font { weight: Weight::Bold, ..Font::DEFAULT };
const FONT_SEMIBOLD: Font = Font { weight: Weight::Semibold, ..Font::DEFAULT };

// ---------- Brand mark & animation tick ----------

/// Patchwork brand mark from the brand kit, with variants for dark and light surfaces.
const MARK_ON_DARK: &[u8] = include_bytes!("../../brandkit/logos/patchwork-mark-on-dark.png");
const MARK_ON_LIGHT: &[u8] = include_bytes!("../../brandkit/logos/patchwork-mark-on-light.png");

/// The Patchwork brand mark as an image widget with a transparent background. The handle is
/// created once and cloned afterwards so iced reuses the uploaded texture. Do not stretch or
/// recolor the mark; keep it at 24 px or larger.
pub fn brand_logo_for<'a>(dark: bool, size: f32) -> El<'a> {
    static DARK: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    static LIGHT: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    let handle = if dark {
        DARK.get_or_init(|| iced::widget::image::Handle::from_bytes(MARK_ON_DARK)).clone()
    } else {
        LIGHT.get_or_init(|| iced::widget::image::Handle::from_bytes(MARK_ON_LIGHT)).clone()
    };
    iced::widget::image(handle)
        .width(size)
        .height(size)
        .content_fit(iced::ContentFit::Contain)
        .into()
}

/// Horizontal Patchwork wordmark from the brand kit (2148x398, transparent).
/// `dark` selects the art for dark backgrounds; otherwise the art for light backgrounds is used.
const WORDMARK_ON_DARK: &[u8] = include_bytes!("../../brandkit/logos/patchwork-wordmark-on-dark.png");
const WORDMARK_ON_LIGHT: &[u8] = include_bytes!("../../brandkit/logos/patchwork-wordmark-on-light.png");
const WORDMARK_RATIO: f32 = 398.0 / 2148.0;

pub fn wordmark<'a>(dark: bool, width: f32) -> El<'a> {
    static DARK: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    static LIGHT: std::sync::OnceLock<iced::widget::image::Handle> = std::sync::OnceLock::new();
    let handle = if dark {
        DARK.get_or_init(|| iced::widget::image::Handle::from_bytes(WORDMARK_ON_DARK)).clone()
    } else {
        LIGHT.get_or_init(|| iced::widget::image::Handle::from_bytes(WORDMARK_ON_LIGHT)).clone()
    };
    iced::widget::image(handle)
        .width(width)
        .height(width * WORDMARK_RATIO)
        .content_fit(iced::ContentFit::Contain)
        .into()
}

static UI_TICK: AtomicU64 = AtomicU64::new(0);

// Visibility (0..=1) of the modal and command palette overlays for the current frame.
static OVERLAY_MODAL_VIS: AtomicU32 = AtomicU32::new(0x3F80_0000);
static OVERLAY_PALETTE_VIS: AtomicU32 = AtomicU32::new(0x3F80_0000);

/// Stores this frame's overlay visibility values (1.0 = fully shown).
pub fn set_overlay_visibility(modal: f32, palette: f32) {
    OVERLAY_MODAL_VIS.store(modal.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    OVERLAY_PALETTE_VIS.store(palette.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

/// Current modal visibility (0..=1) for backdrop fade and panel slide.
pub fn modal_visibility() -> f32 {
    f32::from_bits(OVERLAY_MODAL_VIS.load(Ordering::Relaxed))
}

/// Current command palette visibility (0..=1) for backdrop fade and panel slide.
pub fn palette_visibility() -> f32 {
    f32::from_bits(OVERLAY_PALETTE_VIS.load(Ordering::Relaxed))
}

/// Stores the current animation tick so loading indicators and other subtle motion can animate.
pub fn set_tick(tick: u64) {
    UI_TICK.store(tick, Ordering::Relaxed);
}

/// Repository owner mark: the owner's real avatar once loaded, otherwise a Font Awesome users icon
/// of the same pixel size. Used where repositories are listed or searched.
pub fn repo_owner_mark<'a>(
    app: &'a crate::app::App,
    owner: &crate::github::types::User,
    size: f32,
    fallback: Color,
) -> El<'a> {
    let url = owner.avatar_url.trim();
    if !url.is_empty() {
        if let Some(handle) = app.avatar_handle(url) {
            return iced::widget::image(handle)
                .width(size)
                .height(size)
                .content_fit(iced::ContentFit::Cover)
                .into();
        }
    }
    icons::icon("fa-users", size, fallback).into()
}

/// Real GitHub avatar image when cached, otherwise an initials fallback.
pub fn avatar_img<'a>(app: &'a crate::app::App, url: &str, login: &str, size: f32) -> El<'a> {
    if let Some(handle) = app.avatar_handle(url) {
        iced::widget::image(handle)
            .width(size)
            .height(size)
            .content_fit(iced::ContentFit::Cover)
            .into()
    } else {
        avatar(&app.colors, login, size)
    }
}

// ---------- Layout helpers ----------

/// Horizontal filler.
pub fn hfill<'a>() -> El<'a> {
    Space::new(Length::Fill, Length::Shrink).into()
}

/// Vertical filler.
pub fn vfill<'a>() -> El<'a> {
    Space::new(Length::Shrink, Length::Fill).into()
}

/// Fixed-size gap.
pub fn gap<'a>(w: f32, h: f32) -> El<'a> {
    Space::new(Length::Fixed(w), Length::Fixed(h)).into()
}

/// Scrollable region with the shared scrollbar style.
pub fn scroll<'a>(c: &Colors, content: impl Into<El<'a>>) -> El<'a> {
    let cc = *c;
    scrollable(content)
        .style(move |_t, _s| style::scrollable_style(&cc))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Container with the standard card look.
pub fn card<'a>(c: &Colors, content: impl Into<El<'a>>) -> El<'a> {
    let cc = *c;
    container(content).width(Length::Fill).style(move |_t| style::card(&cc)).into()
}

/// Card with inner padding.
pub fn card_pad<'a>(c: &Colors, content: impl Into<El<'a>>) -> El<'a> {
    let cc = *c;
    container(content).width(Length::Fill).padding(16).style(move |_t| style::card_pad(&cc)).into()
}

/// Card with a title row (title left, optional trailing widgets right) and a body.
pub fn section<'a>(c: &Colors, title: &str, trailing: Option<El<'a>>, body: El<'a>) -> El<'a> {
    let mut head = Row::new().spacing(8).align_y(Alignment::Center).push(h3(c, title)).push(hfill());
    if let Some(t) = trailing {
        head = head.push(t);
    }
    card_pad(c, Column::new().spacing(8).push(head).push(body))
}

/// Page heading: compact headline, optional supporting line and trailing actions. The page
/// canvas separates the heading from the body with space instead of a full-width rule.
fn page_head<'a>(c: &Colors, title: &str, subtitle: Option<&str>, actions: Vec<El<'a>>) -> El<'a> {
    let mut titles = Column::new().spacing(2).width(Length::Fill).push(h1(c, title));
    if let Some(s) = subtitle {
        titles = titles.push(text(s.to_string()).size(12.5).color(c.text_secondary).wrapping(Wrapping::Word));
    }
    let mut head = Row::new().spacing(16).align_y(Alignment::End).push(titles);
    if !actions.is_empty() {
        let mut row = Row::new().spacing(6).align_y(Alignment::Center);
        for a in actions {
            row = row.push(a);
        }
        head = head.push(row);
    }
    container(head).padding(Padding { top: 18.0, bottom: 10.0, left: 24.0, right: 24.0 }).width(Length::Fill).into()
}

/// Full page with a compact header and scrollable body.
pub fn page<'a>(c: &Colors, title: &str, subtitle: Option<&str>, actions: Vec<El<'a>>, content: El<'a>) -> El<'a> {
    let cc = *c;
    let col = Column::new()
        .spacing(0)
        .push(page_head(c, title, subtitle, actions))
        .push(scroll(c, container(content).padding(Padding { top: 8.0, right: 24.0, bottom: 24.0, left: 24.0 }).width(Length::Fill)))
        .width(Length::Fill)
        .height(Length::Fill);
    container(col).width(Length::Fill).height(Length::Fill).style(move |_t| style::app_bg(&cc)).into()
}

/// Full page with a header and a body that fills the remaining height without an outer
/// scrollable. Use this when the body manages its own scrolling (for example split panes);
/// a fill-height child must never sit inside `page`'s scrollable.
pub fn page_fixed<'a>(c: &Colors, title: &str, subtitle: Option<&str>, actions: Vec<El<'a>>, content: El<'a>) -> El<'a> {
    let cc = *c;
    let col = Column::new()
        .spacing(0)
        .push(page_head(c, title, subtitle, actions))
        .push(container(content).padding(Padding { top: 12.0, right: 24.0, bottom: 24.0, left: 24.0 }).width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill);
    container(col).width(Length::Fill).height(Length::Fill).style(move |_t| style::app_bg(&cc)).into()
}

// ---------- Text helpers ----------

/// Text widget with advanced shaping and system font fallback. This keeps CJK names,
/// symbols such as ★ and other non-ASCII characters from rendering as empty boxes.
pub fn text<'a>(content: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(content).shaping(iced::widget::text::Shaping::Advanced)
}

pub fn h1<'a>(c: &Colors, s: impl Into<String>) -> El<'a> {
    text(s.into()).size(24).color(c.text).font(FONT_BOLD).into()
}

pub fn h2<'a>(c: &Colors, s: impl Into<String>) -> El<'a> {
    text(s.into()).size(17).color(c.text).font(FONT_SEMIBOLD).into()
}

pub fn h3<'a>(c: &Colors, s: impl Into<String>) -> El<'a> {
    text(s.into()).size(14).color(c.text).font(FONT_SEMIBOLD).into()
}

pub fn body<'a>(c: &Colors, s: impl Into<String>) -> El<'a> {
    text(s.into()).size(13.5).color(c.text).into()
}

/// Multi-line paragraph that wraps at word boundaries.
pub fn para<'a>(c: &Colors, s: impl Into<String>) -> El<'a> {
    text(s.into()).size(13.5).color(c.text).wrapping(Wrapping::Word).into()
}

pub fn muted<'a>(c: &Colors, s: impl Into<String>) -> El<'a> {
    text(s.into()).size(13).color(c.text_secondary).wrapping(Wrapping::Word).into()
}

pub fn small<'a>(c: &Colors, s: impl Into<String>) -> El<'a> {
    text(s.into()).size(12).color(c.text_muted).wrapping(Wrapping::Word).into()
}

pub fn mono<'a>(c: &Colors, s: impl Into<String>, size: f32) -> El<'a> {
    text(s.into()).size(size).color(c.text).font(MONO).into()
}

pub fn mono_colored<'a>(s: impl Into<String>, size: f32, color: Color) -> El<'a> {
    text(s.into()).size(size).color(color).font(MONO).into()
}

/// Hex color parser accepting `#RGB`, `#RRGGBB` and `RRGGBB`. Returns the fallback on bad input.
pub fn hex_or(input: &str, fallback: Color) -> Color {
    let h = input.trim().trim_start_matches('#');
    let parse = |s: &str| u8::from_str_radix(s, 16).ok();
    match h.len() {
        6 => {
            let (Some(r), Some(g), Some(b)) = (parse(&h[0..2]), parse(&h[2..4]), parse(&h[4..6])) else {
                return fallback;
            };
            Color::from_rgb8(r, g, b)
        }
        3 => {
            let (Some(r), Some(g), Some(b)) = (parse(&h[0..1]), parse(&h[1..2]), parse(&h[2..3])) else {
                return fallback;
            };
            Color::from_rgb8(r * 17, g * 17, b * 17)
        }
        _ => fallback,
    }
}

/// Colored label chip, as used for issue labels.
pub fn label_chip<'a>(c: &Colors, name: &str, color: &str) -> El<'a> {
    let base = hex_or(color, c.text_secondary);
    let bg = Color { a: 0.22, ..base };
    let fg = if c.is_dark { Color { a: 1.0, r: (base.r + 0.35).min(1.0), g: (base.g + 0.35).min(1.0), b: (base.b + 0.35).min(1.0) } } else { base };
    container(text(name.to_string()).size(11).color(fg).font(FONT_SEMIBOLD))
        .padding([3, 8])
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border { color: Color { a: 0.45, ..base }, width: 1.0, radius: 8.0.into() },
            ..container::Style::default()
        })
        .into()
}

// ---------- Buttons ----------

fn fg_for_kind(c: &Colors, kind: ButtonKind) -> Color {
    match kind {
        ButtonKind::Primary => c.text_on_accent,
        ButtonKind::Secondary => c.accent,
        ButtonKind::Outlined => c.text,
        ButtonKind::Danger => c.danger,
        ButtonKind::Success => c.success,
        ButtonKind::Link => c.accent,
        ButtonKind::Subtle => c.text_secondary,
        _ => c.text,
    }
}

/// Foreground for a button: disabled buttons use readable secondary text because the
/// color is set on the child label itself (Material styles alone cannot override it).
fn button_fg(c: &Colors, kind: ButtonKind, msg: &Option<Message>) -> Color {
    if msg.is_none() && kind != ButtonKind::Link {
        c.text_secondary
    } else {
        fg_for_kind(c, kind)
    }
}

/// Standard push button. `msg = None` renders a disabled button.
pub fn btn<'a>(c: &Colors, label: &str, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    let cc = *c;
    let fg = button_fg(c, kind, &msg);
    button(text(label.to_string()).size(13).color(fg).font(FONT_SEMIBOLD))
        .padding([8, 14])
        .style(move |_t, s| style::button_style(&cc, kind)(_t, s))
        .on_press_maybe(msg)
        .into()
}

/// Large landing/hero button with a leading icon.
pub fn btn_lg_icon<'a>(c: &Colors, icon_name: &str, label: &str, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    let cc = *c;
    let fg = button_fg(c, kind, &msg);
    let row = Row::new()
        .spacing(7)
        .align_y(Alignment::Center)
        .push(icons::icon(icon_name, 16.0, fg))
        .push(text(label.to_string()).size(13.5).color(fg).font(FONT_SEMIBOLD));
    button(row)
        .padding([11, 14])
        .style(move |_t, s| style::button_style(&cc, kind)(_t, s))
        .on_press_maybe(msg)
        .into()
}

/// Small push button.
pub fn btn_sm<'a>(c: &Colors, label: &str, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    let cc = *c;
    let fg = button_fg(c, kind, &msg);
    button(text(label.to_string()).size(12).color(fg).font(FONT_SEMIBOLD))
        .padding([4, 9])
        .style(move |_t, s| style::button_style(&cc, kind)(_t, s))
        .on_press_maybe(msg)
        .into()
}

/// Button with a leading icon and optional label.
pub fn btn_icon<'a>(c: &Colors, icon_name: &str, label: Option<&str>, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    let cc = *c;
    let fg = button_fg(c, kind, &msg);
    let mut row = Row::new().spacing(6).align_y(Alignment::Center);
    row = row.push(icons::icon(icon_name, 14.0, fg));
    if let Some(l) = label {
        row = row.push(text(l.to_string()).size(12.5).color(fg).font(FONT_SEMIBOLD));
    }
    button(row)
        .padding([7, 12])
        .style(move |_t, s| style::button_style(&cc, kind)(_t, s))
        .on_press_maybe(msg)
        .into()
}

/// Compact icon-and-label button for dense tool rows and page headers.
pub fn btn_icon_sm<'a>(c: &Colors, icon_name: &str, label: &str, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    let cc = *c;
    let fg = button_fg(c, kind, &msg);
    let row = Row::new()
        .spacing(5)
        .align_y(Alignment::Center)
        .push(icons::icon(icon_name, 13.0, fg))
        .push(text(label.to_string()).size(12).color(fg).font(FONT_SEMIBOLD));
    button(row)
        .padding([5, 9])
        .style(move |_t, s| style::button_style(&cc, kind)(_t, s))
        .on_press_maybe(msg)
        .into()
}

/// Round icon-only button.
pub fn icon_btn<'a>(c: &Colors, icon_name: &str, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    let cc = *c;
    let fg = button_fg(c, kind, &msg);
    button(icons::icon(icon_name, 16.0, fg))
        .padding(7)
        .style(move |_t, s| style::button_style(&cc, kind)(_t, s))
        .on_press_maybe(msg)
        .into()
}

/// Short hover/focus tooltip shown below any widget.
pub fn tip<'a>(c: &Colors, content: El<'a>, tip_text: impl Into<String>) -> El<'a> {
    let cc = *c;
    iced::widget::tooltip::Tooltip::new(
        content,
        container(text(tip_text.into()).size(11.5))
            .padding([4, 8])
            .style(move |_t| style::tooltip_style(&cc)(_t)),
        iced::widget::tooltip::Position::Bottom,
    )
    .gap(6)
    .into()
}

/// Round icon-only button with a short hover/focus tooltip below it.
pub fn icon_btn_tip<'a>(c: &Colors, icon_name: &str, tip_text: &'static str, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    tip(c, icon_btn(c, icon_name, msg, kind), tip_text)
}

/// Link-styled button.
pub fn link_btn<'a>(c: &Colors, label: &str, msg: Option<Message>) -> El<'a> {
    btn_sm(c, label, msg, ButtonKind::Link)
}

// ---------- Badges ----------

pub fn badge_fg(c: &Colors, kind: BadgeKind) -> Color {
    match kind {
        BadgeKind::Neutral => c.text_secondary,
        BadgeKind::Accent => c.accent,
        BadgeKind::Success => c.success,
        BadgeKind::Danger => c.danger,
        BadgeKind::Warning => c.warning,
        BadgeKind::Info => c.info,
        BadgeKind::Purple => c.purple,
    }
}

/// Soft-colored status pill.
pub fn badge<'a>(c: &Colors, label: impl Into<String>, kind: BadgeKind) -> El<'a> {
    let cc = *c;
    let fg = badge_fg(c, kind);
    container(text(label.into()).size(11).color(fg).font(FONT_SEMIBOLD))
        .padding([3, 8])
        .style(move |_t| style::badge(&cc, kind))
        .into()
}

/// Solid status pill.
pub fn badge_solid<'a>(c: &Colors, label: impl Into<String>, kind: BadgeKind) -> El<'a> {
    let cc = *c;
    container(text(label.into()).size(11).color(c.text_on_accent).font(FONT_SEMIBOLD))
        .padding([3, 8])
        .style(move |_t| style::badge_solid(&cc, kind))
        .into()
}

/// Map a GitHub-style state string or conclusion to a badge kind.
pub fn state_kind(state: &str) -> BadgeKind {
    match state.to_ascii_lowercase().as_str() {
        "open" | "success" | "completed" | "enabled" | "active" | "approved" | "published" => BadgeKind::Success,
        "closed" | "merged" | "queued" | "in_progress" | "pending" | "draft" => BadgeKind::Purple,
        "failure" | "failed" | "error" | "cancelled" | "timed_out" | "startup_failure" | "action_required" => BadgeKind::Danger,
        _ => BadgeKind::Neutral,
    }
}

/// Round initials avatar, used wherever GitHub avatars appear (no network fetch required).
pub fn avatar<'a>(c: &Colors, login: &str, size: f32) -> El<'a> {
    let initials: String = login.chars().filter(|ch| ch.is_alphanumeric()).take(2).collect::<String>().to_uppercase();
    let label = if initials.is_empty() { "?".into() } else { initials };
    let accent = c.accent;
    let soft = c.accent_soft;
    container(text(label).size(size * 0.38).color(accent).font(FONT_BOLD))
        .width(size)
        .height(size)
        .center_x(size)
        .center_y(size)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(soft)),
            border: iced::Border { color: accent, width: 1.0, radius: (size / 2.0).into() },
            text_color: Some(accent),
            ..container::Style::default()
        })
        .into()
}

// ---------- Inputs ----------

/// Single-line text input.
pub fn input<'a>(c: &Colors, placeholder: &str, value: &str, on_input: impl Fn(String) -> Message + 'a) -> El<'a> {
    let cc = *c;
    text_input(placeholder, value)
        .on_input(on_input)
        .padding([10, 12])
        .size(13.5)
        .style(style::text_input_focus(&cc))
        .into()
}

/// Password-style input (masked characters).
pub fn input_secret<'a>(c: &Colors, placeholder: &str, value: &str, on_input: impl Fn(String) -> Message + 'a) -> El<'a> {
    let cc = *c;
    text_input(placeholder, value)
        .secure(true)
        .on_input(on_input)
        .padding([10, 12])
        .size(13.5)
        .style(style::text_input_focus(&cc))
        .into()
}

/// Text input that also reports Enter via `on_submit`.
pub fn input_submit<'a>(
    c: &Colors,
    placeholder: &str,
    value: &str,
    on_input: impl Fn(String) -> Message + 'a,
    on_submit: Option<Message>,
) -> El<'a> {
    let cc = *c;
    text_input(placeholder, value)
        .on_input(on_input)
        .on_submit_maybe(on_submit)
        .padding([10, 12])
        .size(13.5)
        .style(style::text_input_focus(&cc))
        .into()
}

/// Pill-shaped search bar for the top app bar.
pub fn search_bar<'a>(
    c: &Colors,
    placeholder: &str,
    value: &str,
    on_input: impl Fn(String) -> Message + 'a,
    on_submit: Option<Message>,
) -> El<'a> {
    let cc = *c;
    text_input(placeholder, value)
        .on_input(on_input)
        .on_submit_maybe(on_submit)
        .padding([9, 16])
        .size(13.5)
        .style(style::search_input(&cc))
        .into()
}

/// Multi-line editor bound to an owned `text_editor::Content`.
pub fn textarea<'a>(
    c: &Colors,
    placeholder: &'a str,
    content: &'a text_editor::Content,
    height: f32,
    on_action: impl Fn(text_editor::Action) -> Message + 'a,
) -> El<'a> {
    let cc = *c;
    text_editor(content)
        .placeholder(placeholder)
        .on_action(on_action)
        .padding(12)
        .size(13.5)
        .height(Length::Fixed(height))
        .style(move |_t, _s| style::editor(&cc))
        .into()
}

/// Checkbox with a label.
pub fn check<'a>(c: &Colors, label: &str, checked: bool, on_toggle: impl Fn(bool) -> Message + 'a) -> El<'a> {
    let cc = *c;
    checkbox(label, checked)
        .on_toggle(on_toggle)
        .text_size(13)
        .size(16)
        .style(move |_theme, status| match status {
            checkbox::Status::Active { is_checked: true } | checkbox::Status::Hovered { is_checked: true } => style::checkbox_checked(&cc),
            _ => style::checkbox_style(&cc),
        })
        .into()
}

/// On/off switch.
pub fn toggle<'a>(c: &Colors, checked: bool, on_toggle: impl Fn(bool) -> Message + 'a) -> El<'a> {
    let cc = *c;
    toggler(checked)
        .on_toggle(on_toggle)
        .size(18)
        .style(move |_theme, status| match status {
            toggler::Status::Active { is_toggled } => if is_toggled { style::toggler_style_checked(&cc) } else { style::toggler_style(&cc) },
            toggler::Status::Hovered { is_toggled } => if is_toggled { style::toggler_style_hovered(&cc) } else { style::toggler_style(&cc) },
            toggler::Status::Disabled { .. } => style::toggler_style(&cc),
        })
        .into()
}

/// Dropdown picker. Options must implement `ToString + PartialEq + Clone`.
pub fn pick<'a, T, L>(
    c: &Colors,
    options: L,
    selected: Option<T>,
    placeholder: &str,
    on_selected: impl Fn(T) -> Message + 'a,
) -> El<'a>
where
    T: ToString + PartialEq + Clone + 'a,
    L: std::borrow::Borrow<[T]> + 'a,
{
    let cc = *c;
    pick_list(options, selected, on_selected)
        .placeholder(placeholder)
        .padding([9, 10])
        .text_size(13.5)
        .style(move |_t, _s| style::pick_list_style(&cc))
        .into()
}

// ---------- Feedback states ----------

/// Loading indicator row.
pub fn loading<'a>(c: &Colors, label: &str) -> El<'a> {
    let phase = ((UI_TICK.load(Ordering::Relaxed) / 4) % 4) as usize;
    let dots = ".".repeat(if label.ends_with('…') { 0 } else { phase });
    let label = if label.ends_with('…') { label.trim_end_matches('…').to_string() } else { label.to_string() };
    container(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("refresh", 16.0, c.accent))
            .push(text(format!("{label}{dots}")).size(13).color(c.text_secondary)),
    )
    .padding(18)
    .into()
}

/// Empty state block with icon, title and explanation.
pub fn empty<'a>(c: &Colors, icon_name: &str, title: &str, detail: &str) -> El<'a> {
    let cc = *c;
    let badge = container(icons::icon(icon_name, 24.0, c.text_secondary))
        .width(48)
        .height(48)
        .center_x(48)
        .center_y(48)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(cc.accent_soft)),
            border: iced::Border { radius: 24.0.into(), ..iced::Border::default() },
            ..container::Style::default()
        });
    container(
        Column::new()
            .spacing(6)
            .align_x(Alignment::Center)
            .push(badge)
            .push(Space::new(Length::Shrink, Length::Fixed(2.0)))
            .push(text(title.to_string()).size(15.5).color(c.text).font(FONT_SEMIBOLD))
            .push(text(detail.to_string()).size(13).color(c.text_secondary).wrapping(Wrapping::Word)),
    )
    .padding(24)
    .width(Length::Fill)
    .align_x(Alignment::Center)
    .into()
}

/// Error block with an optional retry button.
pub fn error_box<'a>(c: &Colors, message: &str, retry: Option<Message>) -> El<'a> {
    let cc = *c;
    let mut col = Column::new()
        .spacing(8)
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("alert", 16.0, c.danger))
                .push(text(message.to_string()).size(13).color(c.text).font(FONT_SEMIBOLD).wrapping(Wrapping::Word)),
        );
    if let Some(r) = retry {
        col = col.push(btn_sm(c, "Retry", Some(r), ButtonKind::Secondary));
    }
    container(col)
        .padding(14)
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(Color { a: 0.12, ..cc.danger })),
            border: iced::Border { color: Color { a: 0.4, ..cc.danger }, width: 1.0, radius: 12.0.into() },
            ..container::Style::default()
        })
        .into()
}

/// Render a `Load<T>` value: loading indicator, error block or the ready content.
pub fn state<'a, T, F>(c: &Colors, load: &Load<T>, f: F) -> El<'a>
where
    F: FnOnce(&T) -> El<'a>,
{
    match load {
        Load::Idle => loading(c, "Loading…"),
        Load::Loading => loading(c, "Loading…"),
        Load::Failed(e) => error_box(c, e, None),
        Load::Ready(v) => f(v),
    }
}

// ---------- Tabs ----------

/// Row of compact tab buttons `(label, active, message)`.
pub fn tabs<'a>(c: &Colors, items: Vec<(String, bool, Message)>) -> El<'a> {
    let mut row = Row::new().spacing(2).align_y(Alignment::Center);
    for (label, active, msg) in items {
        let cc = *c;
        row = row.push(
            button(text(label).size(12.5).color(if active { c.accent } else { c.text_secondary }).font(FONT_SEMIBOLD))
                .padding([6, 12])
                .style(move |_t, s| style::tab_style(&cc, active)(_t, s))
                .on_press(msg),
        );
    }
    container(row).width(Length::Fill).into()
}

// ---------- Key/value ----------

/// Small label above a value, for detail panes.
pub fn kv<'a>(c: &Colors, key: &str, value: impl Into<String>) -> El<'a> {
    Column::new()
        .spacing(3)
        .push(text(key.to_string()).size(11).color(c.text_muted).font(FONT_SEMIBOLD))
        .push(text(value.into()).size(13.5).color(c.text).wrapping(Wrapping::Word))
        .into()
}

pub use crate::ui::markdown::{markdown_view, markdown_view_with_base};

// ---------- Unified diff ----------

/// Render a unified diff patch with colored add/remove/hunk lines.
pub fn patch_view<'a>(c: &Colors, patch: Option<&str>) -> El<'a> {
    let Some(patch) = patch.filter(|p| !p.trim().is_empty()) else {
        return small(c, "No textual diff available for this file.");
    };
    let mut col = Column::new().spacing(0).width(Length::Fill);
    for line in patch.lines() {
        let (fg, bg) = if line.starts_with("@@") {
            (c.hunk_fg, Some(c.hunk_bg))
        } else if line.starts_with('+') && !line.starts_with("+++") {
            (c.add_fg, Some(c.add_bg))
        } else if line.starts_with('-') && !line.starts_with("---") {
            (c.del_fg, Some(c.del_bg))
        } else if line.starts_with("diff --git") || line.starts_with("index ") || line.starts_with("---") || line.starts_with("+++") {
            (c.text_muted, None)
        } else {
            (c.text, None)
        };
        let row: El<'a> = text(line.to_string()).size(12).color(fg).font(MONO).into();
        let cell: El<'a> = if let Some(bg) = bg {
            container(row).width(Length::Fill).padding([0, 6]).style(move |_t| container::Style {
                background: Some(iced::Background::Color(bg)),
                ..container::Style::default()
            }).into()
        } else {
            container(row).width(Length::Fill).padding([0, 6]).into()
        };
        col = col.push(cell);
    }
    container(col).width(Length::Fill).padding([6, 0]).into()
}

// ---------- Modal frame ----------

/// Dimmed backdrop with a centered dialog card of the given width.
pub fn modal<'a>(c: &Colors, title: &str, width: f32, body: El<'a>) -> El<'a> {
    let cc = *c;
    let vis = modal_visibility();
    let close = btn_icon(c, "x", None, Some(Message::Modal(crate::state::ModalMsg::Close)), ButtonKind::Ghost);
    let head = Row::new().spacing(8).align_y(Alignment::Center).push(h2(c, title)).push(hfill()).push(close);
    // Tall forms (for example the Markdown composer) scroll inside the dialog instead of
    // pushing the action buttons off-screen in a short window.
    let scroll_body = scrollable(body)
        .width(Length::Fill)
        .style(move |_t, _s| style::scrollable_style(&cc));
    let dialog = container(
        Column::new()
            .spacing(16)
            .push(head)
            .push(scroll_body),
    )
    .width(Length::Fixed(width))
    .max_height(580.0)
    .padding(24)
    .style(move |_t| style::dialog(&cc));
    // The panel settles down a few pixels while the dimmed backdrop fades in (and does the
    // reverse while closing), which keeps the motion subtle but noticeable.
    container(dialog)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(iced::Padding {
            top: 16.0 + (1.0 - vis) * 18.0,
            bottom: 16.0,
            left: 16.0,
            right: 16.0,
        })
        .style(move |_t| style::modal_backdrop_alpha(&cc, vis))
        .into()
}

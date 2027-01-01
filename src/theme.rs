//! Design tokens for Patchwork. The default palette is derived from the brandmark:
//! near-black surfaces, soft white text and the "patchwork mint" accent (#9CD3C0).

use crate::config::{AccentChoice, Settings, ThemeChoice};
use iced::{Color, Font, Theme};

pub const FONT_UI: &str = "Segoe UI";
pub const FONT_MONO: &str = "Cascadia Mono";

pub fn ui_font() -> Font {
    Font::with_name(FONT_UI)
}

pub fn mono_font() -> Font {
    Font::with_name(FONT_MONO)
}

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub is_dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub elevated: Color,
    pub hover: Color,
    pub active: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub text_on_accent: Color,
    pub input_bg: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_soft: Color,
    pub success: Color,
    pub danger: Color,
    pub warning: Color,
    pub info: Color,
    pub purple: Color,
    pub add_bg: Color,
    pub add_fg: Color,
    pub del_bg: Color,
    pub del_fg: Color,
    pub hunk_bg: Color,
    pub hunk_fg: Color,
    pub selection: Color,
    pub overlay: Color,
    pub tooltip_bg: Color,
}

const fn rgb(hex: u32) -> Color {
    Color::from_rgb(
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    )
}

pub fn color_from_u32(hex: u32) -> Color {
    rgb(hex)
}

pub fn color_to_u32(c: Color) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 16) | (g << 8) | b
}

pub fn hex_string(c: Color) -> String {
    format!("#{:06x}", color_to_u32(c))
}

fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: 1.0,
    }
}

fn accent_for(accent: AccentChoice, dark: bool) -> Color {
    let base = match accent {
        AccentChoice::Mint => 0x9CD3C0,
        AccentChoice::Sky => 0x7AB8FF,
        AccentChoice::Violet => 0xB69CF5,
        AccentChoice::Amber => 0xE8B45A,
        AccentChoice::Rose => 0xF28CA0,
    };
    let c = rgb(base);
    if dark {
        c
    } else {
        // Darken the accent for sufficient contrast on light surfaces.
        mix(c, rgb(0x0E1513), 0.34)
    }
}

impl Colors {
    pub fn build(settings: &Settings, system_dark: bool) -> Colors {
        let dark = match settings.theme {
            ThemeChoice::System => system_dark,
            ThemeChoice::PatchworkLight => false,
            _ => true,
        };
        if dark {
            Self::dark(settings)
        } else {
            Self::light(settings)
        }
    }

    fn dark(settings: &Settings) -> Colors {
        let accent = accent_for(settings.accent, true);
        let (bg, surface, elevated, hover, active) = match settings.theme {
            ThemeChoice::Midnight => (rgb(0x000000), rgb(0x08090B), rgb(0x0F1114), rgb(0x16191D), rgb(0x1C2025)),
            ThemeChoice::Graphite => (rgb(0x0F1011), rgb(0x161819), rgb(0x1E2123), rgb(0x24282B), rgb(0x2B3033)),
            _ => (rgb(0x08090A), rgb(0x0E1113), rgb(0x15191C), rgb(0x1B2024), rgb(0x22282D)),
        };
        Colors {
            is_dark: true,
            bg,
            surface,
            elevated,
            hover,
            active,
            border: mix(surface, rgb(0xFFFFFF), 0.08),
            border_strong: mix(surface, rgb(0xFFFFFF), 0.16),
            text: rgb(0xEDF2F0),
            text_secondary: rgb(0xA3AEAB),
            text_muted: rgb(0x6B7674),
            text_on_accent: rgb(0x071410),
            input_bg: mix(bg, surface, 0.4),
            accent,
            accent_hover: mix(accent, rgb(0xFFFFFF), 0.18),
            accent_soft: alpha(accent, 0.14),
            success: rgb(0x6FD08C),
            danger: rgb(0xF07178),
            warning: rgb(0xE8B45A),
            info: rgb(0x7AA2F7),
            purple: rgb(0xB69CF5),
            add_bg: rgb(0x10291D),
            add_fg: rgb(0x8FE3AC),
            del_bg: rgb(0x32181B),
            del_fg: rgb(0xF58A92),
            hunk_bg: rgb(0x15232C),
            hunk_fg: rgb(0x8FB8CE),
            selection: mix(accent, bg, 0.78),
            overlay: Color::from_rgba(0.0, 0.0, 0.0, 0.62),
            tooltip_bg: rgb(0x22282D),
        }
    }

    fn light(settings: &Settings) -> Colors {
        let accent = accent_for(settings.accent, false);
        Colors {
            is_dark: false,
            bg: rgb(0xF2F5F4),
            surface: rgb(0xFFFFFF),
            elevated: rgb(0xFFFFFF),
            hover: rgb(0xEDF2F0),
            active: rgb(0xE3EAE7),
            border: rgb(0xDCE3E0),
            border_strong: rgb(0xC4CECA),
            text: rgb(0x101615),
            text_secondary: rgb(0x46524F),
            text_muted: rgb(0x74817D),
            text_on_accent: rgb(0xFFFFFF),
            input_bg: rgb(0xF7FAF9),
            accent,
            accent_hover: mix(accent, rgb(0x000000), 0.12),
            accent_soft: alpha(accent, 0.12),
            success: rgb(0x23875A),
            danger: rgb(0xC23945),
            warning: rgb(0xA66A12),
            info: rgb(0x2F62C4),
            purple: rgb(0x6E4BC2),
            add_bg: rgb(0xE1F4E8),
            add_fg: rgb(0x1B6537),
            del_bg: rgb(0xFBE6E8),
            del_fg: rgb(0x9A2E37),
            hunk_bg: rgb(0xE4EFF7),
            hunk_fg: rgb(0x2A5873),
            selection: mix(accent, rgb(0xFFFFFF), 0.74),
            overlay: Color::from_rgba(0.05, 0.08, 0.07, 0.42),
            tooltip_bg: rgb(0x1B2220),
        }
    }

    pub fn alpha(&self, c: Color, a: f32) -> Color {
        Color { a, ..c }
    }
}

/// The iced base theme that matches the active palette (used for markdown and focus rings).
pub fn iced_theme(colors: &Colors) -> Theme {
    let palette = iced::theme::Palette {
        background: colors.bg,
        text: colors.text,
        primary: colors.accent,
        success: colors.success,
        danger: colors.danger,
    };
    Theme::custom("Patchwork".to_string(), palette)
}

/// 16 ANSI colors used by the integrated terminal.
pub fn ansi_color(index: u8, colors: &Colors) -> Color {
    if colors.is_dark {
        match index {
            0 => rgb(0x1C2126),
            1 => rgb(0xE06C75),
            2 => rgb(0x98C379),
            3 => rgb(0xE5C07B),
            4 => rgb(0x61AFEF),
            5 => rgb(0xC678DD),
            6 => rgb(0x56B6C2),
            7 => rgb(0xD7DAE0),
            8 => rgb(0x5C6370),
            9 => rgb(0xF07178),
            10 => rgb(0xA9DC8B),
            11 => rgb(0xF0D08A),
            12 => rgb(0x7AB8FF),
            13 => rgb(0xD291E8),
            14 => rgb(0x6FD3DE),
            15 => rgb(0xFFFFFF),
            _ => colors.text,
        }
    } else {
        match index {
            0 => rgb(0x1B2220),
            1 => rgb(0xC0392B),
            2 => rgb(0x2E7D32),
            3 => rgb(0xA66A12),
            4 => rgb(0x2F62C4),
            5 => rgb(0x7B3FB0),
            6 => rgb(0x0E7C86),
            7 => rgb(0x5F6B68),
            8 => rgb(0x74817D),
            9 => rgb(0xE74C3C),
            10 => rgb(0x43A047),
            11 => rgb(0xD39A2A),
            12 => rgb(0x4A7FE0),
            13 => rgb(0x9B5FD6),
            14 => rgb(0x1C9AA6),
            15 => rgb(0x101615),
            _ => colors.text,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_palette_matches_brand() {
        let c = Colors::build(&Settings::default(), true);
        assert!(c.is_dark);
        assert_eq!(hex_string(c.accent), "#9cd3c0");
        assert_eq!(hex_string(c.bg), "#08090a");
    }

    #[test]
    fn light_theme_is_selected_by_choice_and_system_flag() {
        let mut s = Settings::default();
        s.theme = ThemeChoice::System;
        assert!(!Colors::build(&s, false).is_dark);
        assert!(Colors::build(&s, true).is_dark);
        s.theme = ThemeChoice::PatchworkLight;
        assert!(!Colors::build(&s, true).is_dark);
    }
}

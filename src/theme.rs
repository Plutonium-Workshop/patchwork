//! Design tokens for Patchwork. The palette uses Material 3 colour roles built around
//! the brand: layered tonal surfaces, clear outlines, and the "patchwork mint" primary
//! accent (#9CD3C0). Dark themes stay near-black; the light theme uses soft mint-tinted
//! surfaces.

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
        // Darken the accent for Material 3 light-theme contrast: white filled-button
        // labels and accent-colored text on tonal surfaces both reach 4.5:1.
        mix(c, rgb(0x0B1512), 0.52)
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
        // Material tonal elevation: each level lifts the surface with a slight lift of
        // white on the darkest base, keeping content and navigation clearly separated.
        let (bg, surface, elevated, hover, active) = match settings.theme {
            ThemeChoice::Midnight => (rgb(0x000000), rgb(0x0D1312), rgb(0x161D1B), rgb(0x1C2522), rgb(0x25302C)),
            ThemeChoice::Graphite => (rgb(0x101213), rgb(0x191C1D), rgb(0x222627), rgb(0x282D2E), rgb(0x303637)),
            _ => (rgb(0x0C1211), rgb(0x161D1B), rgb(0x1F2725), rgb(0x25302D), rgb(0x2E3A36)),
        };
        Colors {
            is_dark: true,
            bg,
            surface,
            elevated,
            hover,
            active,
            border: mix(surface, rgb(0xFFFFFF), 0.10),
            border_strong: mix(surface, rgb(0xFFFFFF), 0.20),
            text: rgb(0xE7EFEB),
            text_secondary: rgb(0xB4C0BC),
            text_muted: rgb(0x84938E),
            text_on_accent: rgb(0x071410),
            input_bg: mix(surface, rgb(0xFFFFFF), 0.05),
            accent,
            accent_hover: mix(accent, rgb(0xFFFFFF), 0.18),
            accent_soft: alpha(accent, 0.16),
            success: rgb(0x86D9A4),
            danger: rgb(0xFFB4AB),
            warning: rgb(0xF2C46B),
            info: rgb(0xA6C8FF),
            purple: rgb(0xD3BCFF),
            add_bg: rgb(0x12301F),
            add_fg: rgb(0x9BE6B4),
            del_bg: rgb(0x3B1E1E),
            del_fg: rgb(0xFFB4AB),
            hunk_bg: rgb(0x172E38),
            hunk_fg: rgb(0xA3CDD8),
            selection: mix(accent, bg, 0.74),
            overlay: Color::from_rgba(0.0, 0.0, 0.0, 0.62),
            tooltip_bg: mix(surface, rgb(0xFFFFFF), 0.10),
        }
    }

    fn light(settings: &Settings) -> Colors {
        let accent = accent_for(settings.accent, false);
        // Material 3 light: soft mint-tinted canvas, white tonal cards, and a clear
        // outline hierarchy for fields and dividers.
        Colors {
            is_dark: false,
            bg: rgb(0xF3F8F5),
            surface: rgb(0xFFFFFF),
            elevated: rgb(0xFFFFFF),
            hover: rgb(0xEAF2EE),
            active: rgb(0xDDE9E3),
            border: rgb(0xD4E0DA),
            border_strong: rgb(0xB5C7BF),
            text: rgb(0x131C19),
            text_secondary: rgb(0x45534E),
            text_muted: rgb(0x5E6E68),
            text_on_accent: rgb(0xFFFFFF),
            input_bg: rgb(0xEEF5F1),
            accent,
            accent_hover: mix(accent, rgb(0x000000), 0.12),
            accent_soft: alpha(accent, 0.14),
            success: rgb(0x1E7A50),
            danger: rgb(0xB3261E),
            warning: rgb(0x946200),
            info: rgb(0x2D5BB8),
            purple: rgb(0x6750A4),
            add_bg: rgb(0xDDF3E4),
            add_fg: rgb(0x175C33),
            del_bg: rgb(0xFBE5E4),
            del_fg: rgb(0x8C1D18),
            hunk_bg: rgb(0xE2EEF7),
            hunk_fg: rgb(0x28566F),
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
        // Material tonal surfaces: a deep mint-tinted canvas with a lifted card surface.
        assert_eq!(hex_string(c.bg), "#0c1211");
        assert_eq!(hex_string(c.surface), "#161d1b");
        assert_ne!(c.bg, c.surface);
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

    fn linear(channel: f32) -> f32 {
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }

    fn luminance(c: Color) -> f32 {
        0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
    }

    fn contrast(a: Color, b: Color) -> f32 {
        let (la, lb) = (luminance(a), luminance(b));
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Solid composite of a translucent foreground over an opaque background.
    fn blend(fg: Color, bg: Color, alpha: f32) -> Color {
        Color {
            r: fg.r * alpha + bg.r * (1.0 - alpha),
            g: fg.g * alpha + bg.g * (1.0 - alpha),
            b: fg.b * alpha + bg.b * (1.0 - alpha),
            a: 1.0,
        }
    }

    #[test]
    fn light_theme_controls_meet_contrast() {
        for accent in AccentChoice::ALL {
            let mut s = Settings::default();
            s.theme = ThemeChoice::PatchworkLight;
            s.accent = accent;
            let c = Colors::build(&s, false);
            assert!(!c.is_dark);
            // Filled Primary button: white label on the accent fill.
            assert!(
                contrast(c.text_on_accent, c.accent) >= 4.5,
                "filled button contrast for {accent:?}: {:.2}",
                contrast(c.text_on_accent, c.accent)
            );
            // Filled tonal button, active navigation pill and badge text: accent on accent_soft.
            let tonal_bg = blend(c.accent, c.surface, 0.14);
            assert!(
                contrast(c.accent, tonal_bg) >= 4.5,
                "tonal label contrast for {accent:?}: {:.2}",
                contrast(c.accent, tonal_bg)
            );
            // Muted and secondary text on cards and the page canvas.
            assert!(contrast(c.text_muted, c.surface) >= 4.5, "muted text contrast for {accent:?}: {:.2}", contrast(c.text_muted, c.surface));
            assert!(contrast(c.text_secondary, c.surface) >= 4.5, "secondary text contrast for {accent:?}: {:.2}", contrast(c.text_secondary, c.surface));
            assert!(contrast(c.text_muted, c.bg) >= 4.5, "muted text on page contrast for {accent:?}: {:.2}", contrast(c.text_muted, c.bg));
        }
    }
}

//! Authentic Telegram Desktop themes + deep customization engine.
//!
//! Includes exact color palettes matching official Telegram Desktop:
//! - Day Classic (classic green outgoing bubbles + Telegram blue accent)
//! - Day (clean blue outgoing bubbles)
//! - Tinted (iconic dark slate-blue `#17212b` Telegram Desktop theme)
//! - Night (deep dark `#0e1621` Telegram Desktop Night theme)
//! - Midnight (pure AMOLED `#000000` black for OLED displays)
//! - Plus custom accent colors, bubble radii, font scale, density, wallpapers,
//!   JSON import/export, and official `.tdesktop-theme` palette import.

pub mod tdesktop;

use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ThemeError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let h = hex.trim().trim_start_matches('#');
        match h.len() {
            6 => {
                let r = u8::from_str_radix(&h[0..2], 16).ok()?;
                let g = u8::from_str_radix(&h[2..4], 16).ok()?;
                let b = u8::from_str_radix(&h[4..6], 16).ok()?;
                Some(Self::rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&h[0..2], 16).ok()?;
                let g = u8::from_str_radix(&h[2..4], 16).ok()?;
                let b = u8::from_str_radix(&h[4..6], 16).ok()?;
                let a = u8::from_str_radix(&h[6..8], 16).ok()?;
                Some(Self::rgba(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
        } else {
            format!("#{:02x}{:02x}{:02x}{:02x}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn with_alpha(self, alpha: f32) -> Self {
        Self {
            a: (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
            ..self
        }
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (self.r as f32 * inv + other.r as f32 * t).round() as u8,
            g: (self.g as f32 * inv + other.g as f32 * t).round() as u8,
            b: (self.b as f32 * inv + other.b as f32 * t).round() as u8,
            a: (self.a as f32 * inv + other.a as f32 * t).round() as u8,
        }
    }

    pub fn as_f32(self) -> [f32; 4] {
        [
            self.r as f32 / 255.0,
            self.g as f32 / 255.0,
            self.b as f32 / 255.0,
            self.a as f32 / 255.0,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemePreset {
    DayClassic,
    DayBlue,
    Tinted,
    Night,
    Midnight,
}

impl ThemePreset {
    pub const ALL: &'static [ThemePreset] = &[
        ThemePreset::DayClassic,
        ThemePreset::DayBlue,
        ThemePreset::Tinted,
        ThemePreset::Night,
        ThemePreset::Midnight,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            ThemePreset::DayClassic => "Day Classic",
            ThemePreset::DayBlue => "Day",
            ThemePreset::Tinted => "Tinted",
            ThemePreset::Night => "Night",
            ThemePreset::Midnight => "Midnight OLED",
        }
    }

    pub fn is_dark(&self) -> bool {
        matches!(
            self,
            ThemePreset::Tinted | ThemePreset::Night | ThemePreset::Midnight
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WallpaperStyle {
    TelegramDoodle,
    NightStars,
    AuroraGradient,
    Solid,
}

impl WallpaperStyle {
    pub const ALL: &'static [WallpaperStyle] = &[
        WallpaperStyle::TelegramDoodle,
        WallpaperStyle::NightStars,
        WallpaperStyle::AuroraGradient,
        WallpaperStyle::Solid,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            WallpaperStyle::TelegramDoodle => "Telegram Pattern",
            WallpaperStyle::NightStars => "Cosmic Stars",
            WallpaperStyle::AuroraGradient => "Soft Gradient",
            WallpaperStyle::Solid => "Solid Minimal",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MessageDensity {
    Compact,
    Classic,
    Comfortable,
}

impl MessageDensity {
    pub const ALL: &'static [MessageDensity] = &[
        MessageDensity::Compact,
        MessageDensity::Classic,
        MessageDensity::Comfortable,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            MessageDensity::Compact => "Compact",
            MessageDensity::Classic => "Classic",
            MessageDensity::Comfortable => "Comfortable",
        }
    }

    pub fn bubble_padding_v(&self) -> u16 {
        match self {
            MessageDensity::Compact => 5,
            MessageDensity::Classic => 8,
            MessageDensity::Comfortable => 11,
        }
    }

    pub fn message_gap(&self) -> f32 {
        match self {
            MessageDensity::Compact => 4.0,
            MessageDensity::Classic => 7.0,
            MessageDensity::Comfortable => 11.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FolderLayout {
    LeftRail,
    TopTabs,
}

/// Complete Telegram Desktop color token palette.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelegramPalette {
    pub is_dark: bool,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub rail_bg: Rgba,
    pub rail_icon: Rgba,
    pub rail_active_bg: Rgba,
    pub sidebar_bg: Rgba,
    pub sidebar_hover: Rgba,
    pub sidebar_active: Rgba,
    pub sidebar_active_text: Rgba,
    pub header_bg: Rgba,
    pub composer_bg: Rgba,
    pub chat_bg: Rgba,
    pub chat_bg_secondary: Rgba,
    pub chat_pattern_tint: Rgba,
    pub border: Rgba,
    pub input_bg: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub msg_in_bg: Rgba,
    pub msg_in_text: Rgba,
    pub msg_in_meta: Rgba,
    pub msg_out_bg: Rgba,
    pub msg_out_text: Rgba,
    pub msg_out_meta: Rgba,
    pub msg_service_bg: Rgba,
    pub msg_service_text: Rgba,
    pub badge_unread_bg: Rgba,
    pub badge_muted_bg: Rgba,
    pub badge_text: Rgba,
    pub online_dot: Rgba,
    pub read_tick: Rgba,
    pub reply_bar: Rgba,
    pub danger: Rgba,
    pub warning: Rgba,
    pub success: Rgba,
    pub modal_bg: Rgba,
    pub modal_backdrop: Rgba,
}

/// Telegram's authentic 7 peer avatar / group sender colors.
pub const PEER_COLORS: [Rgba; 7] = [
    Rgba::rgb(0xe1, 0x70, 0x76), // Red
    Rgba::rgb(0xfa, 0xa7, 0x74), // Orange
    Rgba::rgb(0xa6, 0x95, 0xe7), // Violet
    Rgba::rgb(0x7b, 0xc8, 0x62), // Green
    Rgba::rgb(0x6e, 0xc9, 0xcb), // Cyan
    Rgba::rgb(0x65, 0xaa, 0xdd), // Blue
    Rgba::rgb(0xee, 0x7a, 0xae), // Pink
];

/// Curated Telegram accent swatches for instant customization.
pub const ACCENT_PRESETS: [(&str, Rgba); 8] = [
    ("Telegram Blue", Rgba::rgb(0x2a, 0xab, 0xee)),
    ("Ocean", Rgba::rgb(0x33, 0x90, 0xec)),
    ("Emerald", Rgba::rgb(0x2e, 0xb6, 0x7d)),
    ("Violet", Rgba::rgb(0x87, 0x74, 0xe1)),
    ("Rose", Rgba::rgb(0xe5, 0x5d, 0x87)),
    ("Amber", Rgba::rgb(0xf2, 0x99, 0x4a)),
    ("Cyan", Rgba::rgb(0x1f, 0xb6, 0xd5)),
    ("Crimson", Rgba::rgb(0xdf, 0x4b, 0x4b)),
];

pub fn peer_color(peer_id: i64) -> Rgba {
    let idx = (peer_id.unsigned_abs() as usize) % PEER_COLORS.len();
    PEER_COLORS[idx]
}

impl TelegramPalette {
    pub fn from_preset(preset: ThemePreset) -> Self {
        match preset {
            ThemePreset::DayClassic => Self {
                is_dark: false,
                accent: Rgba::rgb(0x33, 0x90, 0xec),
                accent_hover: Rgba::rgb(0x28, 0x7e, 0xd4),
                rail_bg: Rgba::rgb(0x29, 0x3a, 0x4c),
                rail_icon: Rgba::rgb(0x88, 0x9c, 0xb0),
                rail_active_bg: Rgba::rgb(0x1e, 0x2c, 0x3a),
                sidebar_bg: Rgba::rgb(0xff, 0xff, 0xff),
                sidebar_hover: Rgba::rgb(0xf1, 0xf1, 0xf1),
                sidebar_active: Rgba::rgb(0x41, 0x9f, 0xd9),
                sidebar_active_text: Rgba::rgb(0xff, 0xff, 0xff),
                header_bg: Rgba::rgb(0xff, 0xff, 0xff),
                composer_bg: Rgba::rgb(0xff, 0xff, 0xff),
                chat_bg: Rgba::rgb(0x8c, 0xba, 0x80),
                chat_bg_secondary: Rgba::rgb(0xc6, 0xdc, 0x98),
                chat_pattern_tint: Rgba::rgba(0x4a, 0x74, 0x45, 36),
                border: Rgba::rgb(0xe7, 0xe7, 0xe7),
                input_bg: Rgba::rgb(0xf1, 0xf1, 0xf1),
                text_primary: Rgba::rgb(0x00, 0x00, 0x00),
                text_secondary: Rgba::rgb(0x70, 0x75, 0x79),
                text_muted: Rgba::rgb(0x99, 0x99, 0x99),
                msg_in_bg: Rgba::rgb(0xff, 0xff, 0xff),
                msg_in_text: Rgba::rgb(0x00, 0x00, 0x00),
                msg_in_meta: Rgba::rgb(0x8c, 0x96, 0x9f),
                msg_out_bg: Rgba::rgb(0xef, 0xfd, 0xde),
                msg_out_text: Rgba::rgb(0x00, 0x00, 0x00),
                msg_out_meta: Rgba::rgb(0x5c, 0xa8, 0x53),
                msg_service_bg: Rgba::rgba(0x28, 0x47, 0x2a, 120),
                msg_service_text: Rgba::rgb(0xff, 0xff, 0xff),
                badge_unread_bg: Rgba::rgb(0x41, 0x9f, 0xd9),
                badge_muted_bg: Rgba::rgb(0xc4, 0xc9, 0xcc),
                badge_text: Rgba::rgb(0xff, 0xff, 0xff),
                online_dot: Rgba::rgb(0x4d, 0xcd, 0x5e),
                read_tick: Rgba::rgb(0x4f, 0xae, 0x4e),
                reply_bar: Rgba::rgb(0x33, 0x90, 0xec),
                danger: Rgba::rgb(0xe5, 0x39, 0x35),
                warning: Rgba::rgb(0xf5, 0x9e, 0x0b),
                success: Rgba::rgb(0x2e, 0xb6, 0x7d),
                modal_bg: Rgba::rgb(0xff, 0xff, 0xff),
                modal_backdrop: Rgba::rgba(0x00, 0x00, 0x00, 125),
            },
            ThemePreset::DayBlue => {
                let mut p = Self::from_preset(ThemePreset::DayClassic);
                p.chat_bg = Rgba::rgb(0xda, 0xe8, 0xf5);
                p.chat_bg_secondary = Rgba::rgb(0xc7, 0xdd, 0xf2);
                p.chat_pattern_tint = Rgba::rgba(0x33, 0x90, 0xec, 28);
                p.msg_out_bg = Rgba::rgb(0xee, 0xf7, 0xff);
                p.msg_out_meta = Rgba::rgb(0x58, 0x9a, 0xd4);
                p.read_tick = Rgba::rgb(0x33, 0x90, 0xec);
                p.msg_service_bg = Rgba::rgba(0x2e, 0x52, 0x75, 115);
                p
            }
            ThemePreset::Tinted => Self {
                is_dark: true,
                accent: Rgba::rgb(0x52, 0x88, 0xc1),
                accent_hover: Rgba::rgb(0x61, 0x9a, 0xd6),
                rail_bg: Rgba::rgb(0x0e, 0x16, 0x21),
                rail_icon: Rgba::rgb(0x6c, 0x78, 0x83),
                rail_active_bg: Rgba::rgb(0x17, 0x21, 0x2b),
                sidebar_bg: Rgba::rgb(0x17, 0x21, 0x2b),
                sidebar_hover: Rgba::rgb(0x20, 0x2b, 0x36),
                sidebar_active: Rgba::rgb(0x2b, 0x52, 0x78),
                sidebar_active_text: Rgba::rgb(0xff, 0xff, 0xff),
                header_bg: Rgba::rgb(0x17, 0x21, 0x2b),
                composer_bg: Rgba::rgb(0x17, 0x21, 0x2b),
                chat_bg: Rgba::rgb(0x0e, 0x16, 0x21),
                chat_bg_secondary: Rgba::rgb(0x13, 0x1d, 0x2a),
                chat_pattern_tint: Rgba::rgba(0x52, 0x88, 0xc1, 22),
                border: Rgba::rgb(0x10, 0x19, 0x21),
                input_bg: Rgba::rgb(0x24, 0x2f, 0x3d),
                text_primary: Rgba::rgb(0xf5, 0xf5, 0xf5),
                text_secondary: Rgba::rgb(0x7f, 0x91, 0xa4),
                text_muted: Rgba::rgb(0x6c, 0x78, 0x83),
                msg_in_bg: Rgba::rgb(0x18, 0x25, 0x33),
                msg_in_text: Rgba::rgb(0xf5, 0xf5, 0xf5),
                msg_in_meta: Rgba::rgb(0x6d, 0x7f, 0x8f),
                msg_out_bg: Rgba::rgb(0x2b, 0x52, 0x78),
                msg_out_text: Rgba::rgb(0xff, 0xff, 0xff),
                msg_out_meta: Rgba::rgb(0x88, 0xb8, 0xe2),
                msg_service_bg: Rgba::rgba(0x1e, 0x2c, 0x3a, 200),
                msg_service_text: Rgba::rgb(0xee, 0xf3, 0xf8),
                badge_unread_bg: Rgba::rgb(0x52, 0x88, 0xc1),
                badge_muted_bg: Rgba::rgb(0x3e, 0x54, 0x6a),
                badge_text: Rgba::rgb(0xff, 0xff, 0xff),
                online_dot: Rgba::rgb(0x4d, 0xcd, 0x5e),
                read_tick: Rgba::rgb(0x70, 0xb8, 0xf7),
                reply_bar: Rgba::rgb(0x64, 0xb5, 0xf6),
                danger: Rgba::rgb(0xef, 0x53, 0x50),
                warning: Rgba::rgb(0xfb, 0xbf, 0x24),
                success: Rgba::rgb(0x4d, 0xcd, 0x5e),
                modal_bg: Rgba::rgb(0x17, 0x21, 0x2b),
                modal_backdrop: Rgba::rgba(0x00, 0x00, 0x00, 165),
            },
            ThemePreset::Night => Self {
                is_dark: true,
                accent: Rgba::rgb(0x87, 0x74, 0xe1),
                accent_hover: Rgba::rgb(0x9b, 0x89, 0xeb),
                rail_bg: Rgba::rgb(0x15, 0x15, 0x15),
                rail_icon: Rgba::rgb(0x85, 0x85, 0x85),
                rail_active_bg: Rgba::rgb(0x21, 0x21, 0x21),
                sidebar_bg: Rgba::rgb(0x21, 0x21, 0x21),
                sidebar_hover: Rgba::rgb(0x2b, 0x2b, 0x2b),
                sidebar_active: Rgba::rgb(0x76, 0x6a, 0xc8),
                sidebar_active_text: Rgba::rgb(0xff, 0xff, 0xff),
                header_bg: Rgba::rgb(0x21, 0x21, 0x21),
                composer_bg: Rgba::rgb(0x21, 0x21, 0x21),
                chat_bg: Rgba::rgb(0x0f, 0x0f, 0x0f),
                chat_bg_secondary: Rgba::rgb(0x16, 0x16, 0x18),
                chat_pattern_tint: Rgba::rgba(0x87, 0x74, 0xe1, 20),
                border: Rgba::rgb(0x14, 0x14, 0x14),
                input_bg: Rgba::rgb(0x2c, 0x2c, 0x2c),
                text_primary: Rgba::rgb(0xff, 0xff, 0xff),
                text_secondary: Rgba::rgb(0xaa, 0xaa, 0xaa),
                text_muted: Rgba::rgb(0x7a, 0x7a, 0x7a),
                msg_in_bg: Rgba::rgb(0x21, 0x21, 0x21),
                msg_in_text: Rgba::rgb(0xff, 0xff, 0xff),
                msg_in_meta: Rgba::rgb(0x8e, 0x8e, 0x8e),
                msg_out_bg: Rgba::rgb(0x76, 0x6a, 0xc8),
                msg_out_text: Rgba::rgb(0xff, 0xff, 0xff),
                msg_out_meta: Rgba::rgb(0xdc, 0xd6, 0xf7),
                msg_service_bg: Rgba::rgba(0x2a, 0x2a, 0x2a, 195),
                msg_service_text: Rgba::rgb(0xf0, 0xf0, 0xf0),
                badge_unread_bg: Rgba::rgb(0x87, 0x74, 0xe1),
                badge_muted_bg: Rgba::rgb(0x4b, 0x4b, 0x4b),
                badge_text: Rgba::rgb(0xff, 0xff, 0xff),
                online_dot: Rgba::rgb(0x4d, 0xcd, 0x5e),
                read_tick: Rgba::rgb(0xdc, 0xd6, 0xf7),
                reply_bar: Rgba::rgb(0x9b, 0x89, 0xeb),
                danger: Rgba::rgb(0xef, 0x53, 0x50),
                warning: Rgba::rgb(0xfb, 0xbf, 0x24),
                success: Rgba::rgb(0x4d, 0xcd, 0x5e),
                modal_bg: Rgba::rgb(0x21, 0x21, 0x21),
                modal_backdrop: Rgba::rgba(0x00, 0x00, 0x00, 180),
            },
            ThemePreset::Midnight => {
                let mut p = Self::from_preset(ThemePreset::Tinted);
                p.accent = Rgba::rgb(0x2a, 0xab, 0xee);
                p.accent_hover = Rgba::rgb(0x45, 0xbb, 0xf6);
                p.rail_bg = Rgba::rgb(0x00, 0x00, 0x00);
                p.rail_active_bg = Rgba::rgb(0x10, 0x10, 0x10);
                p.sidebar_bg = Rgba::rgb(0x08, 0x08, 0x08);
                p.sidebar_hover = Rgba::rgb(0x14, 0x14, 0x14);
                p.sidebar_active = Rgba::rgb(0x17, 0x46, 0x6b);
                p.header_bg = Rgba::rgb(0x08, 0x08, 0x08);
                p.composer_bg = Rgba::rgb(0x08, 0x08, 0x08);
                p.chat_bg = Rgba::rgb(0x00, 0x00, 0x00);
                p.chat_bg_secondary = Rgba::rgb(0x07, 0x09, 0x0c);
                p.chat_pattern_tint = Rgba::rgba(0x2a, 0xab, 0xee, 18);
                p.border = Rgba::rgb(0x1a, 0x1a, 0x1a);
                p.input_bg = Rgba::rgb(0x14, 0x14, 0x14);
                p.msg_in_bg = Rgba::rgb(0x12, 0x12, 0x12);
                p.msg_out_bg = Rgba::rgb(0x12, 0x3b, 0x5c);
                p.modal_bg = Rgba::rgb(0x0d, 0x0d, 0x0d);
                p
            }
        }
    }

    /// Apply a custom accent override cohesively across interactive tokens.
    pub fn with_accent(mut self, accent: Rgba) -> Self {
        self.accent = accent;
        self.accent_hover = accent.mix(Rgba::rgb(255, 255, 255), 0.14);
        self.badge_unread_bg = accent;
        self.reply_bar = accent;
        if self.is_dark {
            self.sidebar_active = accent.mix(self.sidebar_bg, 0.42);
            self.msg_out_bg = accent.mix(self.chat_bg, 0.45);
            self.chat_pattern_tint = accent.with_alpha(0.09);
        } else {
            self.sidebar_active = accent;
            self.chat_pattern_tint = accent.with_alpha(0.11);
        }
        self
    }

    /// Overlay colors from an imported official `.tdesktop-theme` palette file.
    pub fn apply_tdesktop_file(&mut self, path: impl AsRef<Path>) -> Result<(), ThemeError> {
        let content = std::fs::read_to_string(path)?;
        let vars = tdesktop::parse_tdesktop_palette(&content);
        if let Some(&c) = vars.get("windowBg") {
            self.sidebar_bg = c;
            self.header_bg = c;
            self.composer_bg = c;
            self.modal_bg = c;
        }
        if let Some(&c) = vars.get("windowBgActive") {
            self.accent = c;
            self.badge_unread_bg = c;
        }
        if let Some(&c) = vars.get("dialogsBgActive") {
            self.sidebar_active = c;
        }
        if let Some(&c) = vars.get("msgInBg") {
            self.msg_in_bg = c;
        }
        if let Some(&c) = vars.get("msgOutBg") {
            self.msg_out_bg = c;
        }
        if let Some(&c) = vars.get("historyPeer1NameFg") {
            self.reply_bar = c;
        }
        if let Some(&c) = vars.get("windowFg") {
            self.text_primary = c;
            self.msg_in_text = c;
        }
        if let Some(&c) = vars.get("windowSubTextFg") {
            self.text_secondary = c;
        }
        Ok(())
    }
}

/// Complete user-customizable visual configuration (JSON-serializable & exportable).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomizationConfig {
    pub preset: ThemePreset,
    pub custom_accent: Option<Rgba>,
    pub custom_palette_override: Option<TelegramPalette>,
    pub bubble_radius: f32,
    pub font_size: f32,
    pub density: MessageDensity,
    pub wallpaper: WallpaperStyle,
    pub folder_layout: FolderLayout,
    pub sidebar_width: f32,
    pub show_chat_avatars: bool,
    pub show_timestamps: bool,
}

impl Default for CustomizationConfig {
    fn default() -> Self {
        Self {
            preset: ThemePreset::Tinted,
            custom_accent: None,
            custom_palette_override: None,
            bubble_radius: 14.0,
            font_size: 14.0,
            density: MessageDensity::Classic,
            wallpaper: WallpaperStyle::TelegramDoodle,
            folder_layout: FolderLayout::LeftRail,
            sidebar_width: 318.0,
            show_chat_avatars: true,
            show_timestamps: true,
        }
    }
}

impl CustomizationConfig {
    pub fn resolved_palette(&self) -> TelegramPalette {
        if let Some(ref custom) = self.custom_palette_override {
            return custom.clone();
        }
        let base = TelegramPalette::from_preset(self.preset);
        if let Some(accent) = self.custom_accent {
            base.with_accent(accent)
        } else {
            base
        }
    }

    pub fn export_json(&self) -> Result<String, ThemeError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn import_json(raw: &str) -> Result<Self, ThemeError> {
        Ok(serde_json::from_str(raw)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hex_and_roundtrip() {
        let c = Rgba::from_hex("#2aabee").unwrap();
        assert_eq!(c.to_hex(), "#2aabee");

        let cfg = CustomizationConfig::default();
        let json = cfg.export_json().unwrap();
        let decoded = CustomizationConfig::import_json(&json).unwrap();
        assert_eq!(cfg, decoded);
    }
}

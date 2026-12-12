//! Authentic Telegram Desktop widget styles mapped dynamically from `tg_theme::TelegramPalette`.

use iced::border::Radius;
use iced::widget::{button, container, scrollable, text_input};
use iced::{Background, Border, Color, Shadow, Theme, Vector};
use tg_theme::{Rgba, TelegramPalette};

#[inline]
pub fn to_color(c: Rgba) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a as f32 / 255.0)
}

/// Build an `iced::Theme` whose core palette matches the active Telegram theme 1:1.
pub fn iced_theme_from_palette(p: &TelegramPalette) -> Theme {
    Theme::custom(
        "TelegramRust".to_string(),
        iced::theme::Palette {
            background: to_color(p.chat_bg),
            text: to_color(p.text_primary),
            primary: to_color(p.accent),
            success: to_color(p.success),
            warning: to_color(p.warning),
            danger: to_color(p.danger),
        },
    )
}

pub fn panel_style(bg: Rgba, border_color: Option<Rgba>) -> container::Style {
    container::Style {
        background: Some(Background::Color(to_color(bg))),
        border: Border {
            color: border_color.map(to_color).unwrap_or(Color::TRANSPARENT),
            width: if border_color.is_some() { 1.0 } else { 0.0 },
            radius: Radius::from(0.0),
        },
        ..Default::default()
    }
}

pub fn card_style(bg: Rgba, border_color: Rgba, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(to_color(bg))),
        border: Border {
            color: to_color(border_color),
            width: 1.0,
            radius: Radius::from(radius),
        },
        ..Default::default()
    }
}

pub fn modal_card_style(p: &TelegramPalette) -> container::Style {
    container::Style {
        background: Some(Background::Color(to_color(p.modal_bg))),
        border: Border {
            color: to_color(p.border),
            width: 1.0,
            radius: Radius::from(14.0),
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.42),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        },
        ..Default::default()
    }
}

/// Authentic Telegram message bubble container with subtle asymmetric corner tail.
pub fn message_bubble_style(
    p: &TelegramPalette,
    outgoing: bool,
    radius: f32,
    deleted: bool,
) -> container::Style {
    let bg = if deleted {
        p.danger.mix(if outgoing { p.msg_out_bg } else { p.msg_in_bg }, 0.78)
    } else if outgoing {
        p.msg_out_bg
    } else {
        p.msg_in_bg
    };

    let tail_r = (radius * 0.28).max(3.0);
    let corner_radius = if outgoing {
        Radius {
            top_left: radius,
            top_right: radius,
            bottom_right: tail_r,
            bottom_left: radius,
        }
    } else {
        Radius {
            top_left: radius,
            top_right: radius,
            bottom_right: radius,
            bottom_left: tail_r,
        }
    };

    container::Style {
        background: Some(Background::Color(to_color(bg))),
        border: Border {
            color: if p.is_dark {
                Color::from_rgba(1.0, 1.0, 1.0, 0.04)
            } else {
                Color::from_rgba(0.0, 0.0, 0.0, 0.06)
            },
            width: 0.75,
            radius: corner_radius,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if p.is_dark { 0.22 } else { 0.08 }),
            offset: Vector::new(0.0, 1.0),
            blur_radius: 3.0,
        },
        ..Default::default()
    }
}

pub fn pill_badge_style(bg: Rgba, radius: f32) -> container::Style {
    container::Style {
        background: Some(Background::Color(to_color(bg))),
        border: Border {
            radius: Radius::from(radius),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn rail_button_style(p: &TelegramPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(to_color(p.rail_active_bg)))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(to_color(p.rail_active_bg.with_alpha(0.6))))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: to_color(if active { p.accent } else { p.rail_icon }),
            border: Border {
                radius: Radius::from(10.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn chat_row_button_style(p: &TelegramPalette, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let bg = if selected {
            Some(Background::Color(to_color(p.sidebar_active)))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(to_color(p.sidebar_hover)))
        } else {
            Some(Background::Color(to_color(p.sidebar_bg)))
        };
        button::Style {
            background: bg,
            text_color: to_color(if selected {
                p.sidebar_active_text
            } else {
                p.text_primary
            }),
            border: Border {
                radius: Radius::from(8.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn icon_button_style(p: &TelegramPalette, active: bool) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let bg = if active {
            Some(Background::Color(to_color(p.accent.with_alpha(0.18))))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(Background::Color(to_color(p.sidebar_hover)))
        } else {
            None
        };
        button::Style {
            background: bg,
            text_color: to_color(if active { p.accent } else { p.text_secondary }),
            border: Border {
                radius: Radius::from(8.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn accent_button_style(p: &TelegramPalette) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => p.accent_hover,
            button::Status::Pressed => p.accent.mix(Rgba::rgb(0, 0, 0), 0.12),
            _ => p.accent,
        };
        button::Style {
            background: Some(Background::Color(to_color(bg))),
            text_color: Color::WHITE,
            border: Border {
                radius: Radius::from(10.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn circular_accent_button_style(
    p: &TelegramPalette,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let bg = match status {
            button::Status::Hovered => p.accent_hover,
            button::Status::Pressed => p.accent.mix(Rgba::rgb(0, 0, 0), 0.12),
            _ => p.accent,
        };
        button::Style {
            background: Some(Background::Color(to_color(bg))),
            text_color: Color::WHITE,
            border: Border {
                radius: Radius::from(20.0),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

pub fn subtle_chip_button_style(
    p: &TelegramPalette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let bg = if selected {
            p.accent
        } else if matches!(status, button::Status::Hovered) {
            p.sidebar_hover
        } else {
            p.input_bg
        };
        button::Style {
            background: Some(Background::Color(to_color(bg))),
            text_color: if selected {
                Color::WHITE
            } else {
                to_color(p.text_primary)
            },
            border: Border {
                color: to_color(if selected { p.accent } else { p.border }),
                width: 1.0,
                radius: Radius::from(16.0),
            },
            ..Default::default()
        }
    }
}

pub fn reaction_pill_style(
    p: &TelegramPalette,
    chosen: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let bg = if chosen {
            p.accent.with_alpha(0.32)
        } else if matches!(status, button::Status::Hovered) {
            p.accent.with_alpha(0.18)
        } else if p.is_dark {
            Rgba::rgba(255, 255, 255, 24)
        } else {
            Rgba::rgba(0, 0, 0, 16)
        };
        button::Style {
            background: Some(Background::Color(to_color(bg))),
            text_color: to_color(if chosen { p.accent } else { p.text_primary }),
            border: Border {
                color: to_color(if chosen {
                    p.accent.with_alpha(0.55)
                } else {
                    Rgba::rgba(0, 0, 0, 0)
                }),
                width: 1.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }
    }
}

pub fn telegram_input_style(
    p: &TelegramPalette,
    radius: f32,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    let p = p.clone();
    move |_theme, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(to_color(p.input_bg)),
            border: Border {
                color: to_color(if focused { p.accent } else { p.border }),
                width: if focused { 1.5 } else { 1.0 },
                radius: Radius::from(radius),
            },
            icon: to_color(p.text_secondary),
            placeholder: to_color(p.text_muted),
            value: to_color(p.text_primary),
            selection: to_color(p.accent.with_alpha(0.35)),
        }
    }
}

pub fn slim_scrollable_style(p: &TelegramPalette) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style + 'static {
    let p = p.clone();
    move |theme, status| {
        let mut s = scrollable::default(theme, status);
        s.vertical_rail.background = None;
        s.vertical_rail.scroller.background = Background::Color(to_color(p.text_muted.with_alpha(0.38)));
        s.vertical_rail.scroller.border = Border {
            radius: Radius::from(4.0),
            ..Default::default()
        };
        s
    }
}

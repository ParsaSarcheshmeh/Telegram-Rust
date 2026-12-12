//! Authentic circular Telegram Desktop peer avatars:
//! - Renders real downloaded Telegram profile photos when cached on disk
//! - Falls back cleanly to crisp 7-color circles with Persian/Arabic/Latin initials
//! - Draws live online green dot with cutout ring

use std::path::Path;

use iced::alignment::{Horizontal, Vertical};
use iced::border::Radius;
use iced::widget::{Space, Stack, container, image, text};
use iced::{Background, Border, Color, ContentFit, Element, Font, Length};
use tg_mtproto::ChatKind;
use tg_theme::{Rgba, peer_color};

use crate::message::Message;
use crate::style::to_color;

#[allow(clippy::too_many_arguments)]
pub fn avatar_widget<'a>(
    peer_id: i64,
    initials: String,
    avatar_path: Option<&Path>,
    kind: ChatKind,
    online: bool,
    online_dot_color: Rgba,
    ring_bg: Rgba,
    accent: Rgba,
    size: f32,
) -> Element<'a, Message> {
    let base = if kind == ChatKind::SavedMessages {
        accent
    } else {
        peer_color(peer_id)
    };

    let avatar_core: Element<'a, Message> = if let Some(path) = avatar_path.filter(|p| p.exists()) {
        container(
            image(image::Handle::from_path(path))
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .content_fit(ContentFit::Cover),
        )
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(to_color(base))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 0.75,
                radius: Radius::from(size * 0.5),
            },
            ..Default::default()
        })
        .into()
    } else {
        let label = if kind == ChatKind::SavedMessages {
            "★".to_string()
        } else {
            initials
        };

        // Center via parent `container` (not `text::align_x`) so cosmic-text never double-offsets RTL.
        container(
            text(label)
                .size((size * 0.36).clamp(12.0, 28.0))
                .wrapping(text::Wrapping::None)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(Color::WHITE),
        )
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .center_x(Length::Fixed(size))
        .center_y(Length::Fixed(size))
        .clip(true)
        .style(move |_| container::Style {
            background: Some(Background::Color(to_color(base))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
                width: 0.75,
                radius: Radius::from(size * 0.5),
            },
            ..Default::default()
        })
        .into()
    };

    if online && kind == ChatKind::Private {
        let dot_size = (size * 0.28).clamp(10.0, 14.0);
        let dot = container(Space::new().width(dot_size).height(dot_size)).style(move |_| {
            container::Style {
                background: Some(Background::Color(to_color(online_dot_color))),
                border: Border {
                    color: to_color(ring_bg),
                    width: 2.0,
                    radius: Radius::from(dot_size * 0.5),
                },
                ..Default::default()
            }
        });

        let dot_layer = container(dot)
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .align_x(Horizontal::Right)
            .align_y(Vertical::Bottom);

        Stack::new()
            .push(avatar_core)
            .push(dot_layer)
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .into()
    } else {
        avatar_core
    }
}

//! Authentic circular Telegram Desktop peer avatars with full Persian/Arabic/Latin
//! advanced text shaping and a crisp online status indicator ring.

use iced::alignment::{Horizontal, Vertical};
use iced::border::Radius;
use iced::widget::{Space, Stack, container, text};
use iced::{Background, Border, Color, Element, Font, Length};
use tg_mtproto::ChatKind;
use tg_theme::{Rgba, peer_color};

use crate::message::Message;
use crate::style::to_color;

#[allow(clippy::too_many_arguments)]
pub fn avatar_widget<'a>(
    peer_id: i64,
    initials: String,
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

    let label = if kind == ChatKind::SavedMessages {
        "★".to_string()
    } else {
        initials
    };

    // Do NOT set `.align_x` on `text` directly: iced 0.14/cosmic-text double-offsets
    // RTL/Persian glyphs when `text::align_x` is combined with container centering.
    // Centering the shrink-wrapped `text` via the parent `container` works identically for LTR & RTL!
    let circle = container(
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
    });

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
            .push(circle)
            .push(dot_layer)
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .into()
    } else {
        circle.into()
    }
}

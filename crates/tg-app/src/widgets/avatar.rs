//! Authentic circular Telegram Desktop peer avatars with 7-color gradients & online status dot.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::canvas::{self, Canvas, Geometry, Path, Text};
use iced::{Color, Element, Font, Length, Point, Rectangle, Renderer, Theme};
use tg_mtproto::ChatKind;
use tg_theme::{Rgba, peer_color};

use crate::message::Message;
use crate::style::to_color;

pub struct AvatarCanvas {
    pub peer_id: i64,
    pub initials: String,
    pub kind: ChatKind,
    pub online: bool,
    pub online_dot_color: Rgba,
    pub ring_bg: Rgba,
    pub accent: Rgba,
    pub size: f32,
}

impl canvas::Program<Message> for AvatarCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
        let radius = bounds.width.min(bounds.height) * 0.5;

        let base = if self.kind == ChatKind::SavedMessages {
            self.accent
        } else {
            peer_color(self.peer_id)
        };
        let circle = Path::circle(center, radius);
        frame.fill(&circle, to_color(base));

        // Subtle top highlight for classic Telegram avatar depth
        let highlight = Path::circle(
            Point::new(center.x - radius * 0.18, center.y - radius * 0.22),
            radius * 0.65,
        );
        frame.fill(&highlight, Color::from_rgba(1.0, 1.0, 1.0, 0.10));

        let label = if self.kind == ChatKind::SavedMessages {
            "★".to_string()
        } else {
            self.initials.clone()
        };

        frame.fill_text(Text {
            content: label,
            position: center,
            color: Color::WHITE,
            size: iced::Pixels(self.size * 0.37),
            font: Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Vazirmatn")
            },
            align_x: Horizontal::Center.into(),
            align_y: Vertical::Center,
            ..Default::default()
        });

        // Live online indicator dot (bottom-right) with ring cutout
        if self.online && self.kind == ChatKind::Private {
            let dot_r = (radius * 0.27).clamp(4.0, 7.0);
            let dot_center = Point::new(
                center.x + radius * 0.66,
                center.y + radius * 0.66,
            );
            frame.fill(&Path::circle(dot_center, dot_r + 2.0), to_color(self.ring_bg));
            frame.fill(
                &Path::circle(dot_center, dot_r),
                to_color(self.online_dot_color),
            );
        }

        vec![frame.into_geometry()]
    }
}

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
    Canvas::new(AvatarCanvas {
        peer_id,
        initials,
        kind,
        online,
        online_dot_color,
        ring_bg,
        accent,
        size,
    })
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

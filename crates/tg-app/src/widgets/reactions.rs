use std::time::{Duration, Instant};

use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

const BURST_DURATION_MS: f32 = 760.0;

#[derive(Debug, Clone)]
pub struct ReactionParticle {
    pub angle: f32,
    pub speed: f32,
    pub size: f32,
    pub color: Color,
    pub is_ring: bool,
}

#[derive(Debug, Clone)]
pub struct ReactionBurst {
    pub origin: Point,
    pub emoji: String,
    pub started_at: Instant,
    pub particles: Vec<ReactionParticle>,
    pub accent: Color,
}

impl ReactionBurst {
    pub fn spawn(origin: Point, emoji: String, accent: Color) -> Self {
        let palette = palette_for_emoji(&emoji, accent);
        let mut particles = Vec::with_capacity(22);
        for i in 0..22 {
            let frac = i as f32 / 22.0;
            let angle = frac * std::f32::consts::TAU + (i % 3) as f32 * 0.12;
            let speed = 58.0 + ((i * 37) % 68) as f32;
            let size = 3.2 + ((i * 19) % 4) as f32 * 1.4;
            let color = palette[i % palette.len()];
            particles.push(ReactionParticle {
                angle,
                speed,
                size,
                color,
                is_ring: i % 4 == 0,
            });
        }
        Self {
            origin,
            emoji,
            started_at: Instant::now(),
            particles,
            accent,
        }
    }

    pub fn progress(&self, now: Instant) -> f32 {
        let ms = now.saturating_duration_since(self.started_at).as_secs_f32() * 1000.0;
        (ms / BURST_DURATION_MS).clamp(0.0, 1.0)
    }

    pub fn is_finished(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started_at) >= Duration::from_millis(BURST_DURATION_MS as u64)
    }
}

fn palette_for_emoji(emoji: &str, accent: Color) -> [Color; 4] {
    match emoji {
        "❤️" | "🥰" | "😍" => [
            Color::from_rgb8(245, 72, 114),
            Color::from_rgb8(255, 134, 168),
            Color::from_rgb8(255, 204, 112),
            Color::from_rgb8(255, 255, 255),
        ],
        "🔥" | "🚀" | "🎉" => [
            Color::from_rgb8(255, 128, 42),
            Color::from_rgb8(255, 208, 66),
            Color::from_rgb8(244, 68, 92),
            accent,
        ],
        "👍" | "👏" | "⚡" => [
            accent,
            Color::from_rgb8(102, 208, 255),
            Color::from_rgb8(255, 214, 78),
            Color::from_rgb8(130, 238, 174),
        ],
        _ => [
            accent,
            Color::from_rgb8(255, 205, 86),
            Color::from_rgb8(152, 122, 255),
            Color::from_rgb8(96, 224, 198),
        ],
    }
}

struct ReactionCanvasProgram<'a> {
    bursts: &'a [ReactionBurst],
    now: Instant,
}

impl<'a, Message> canvas::Program<Message> for ReactionCanvasProgram<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = canvas::Frame::new(renderer, Size::new(bounds.width, bounds.height));

        for burst in self.bursts {
            let t = burst.progress(self.now);
            if t >= 1.0 {
                continue;
            }
            // Ease-out cubic for snappy Telegram pop!
            let ease = 1.0 - (1.0 - t).powi(3);
            let fade = if t < 0.65 {
                1.0
            } else {
                (1.0 - (t - 0.65) / 0.35).clamp(0.0, 1.0)
            };

            let cx = burst.origin.x.clamp(40.0, (bounds.width - 40.0).max(40.0));
            let cy = burst.origin.y.clamp(40.0, (bounds.height - 40.0).max(40.0));

            // 1. Expanding outer glow ring + inner crisp accent ring
            let ring_r = 14.0 + ease * 64.0;
            let ring_alpha = (1.0 - t).powi(2) * 0.85;
            if ring_alpha > 0.01 {
                let ring = Path::circle(Point::new(cx, cy), ring_r);
                frame.stroke(
                    &ring,
                    Stroke::default()
                        .with_width((4.0 * (1.0 - t)).max(1.2))
                        .with_color(Color {
                            a: ring_alpha,
                            ..burst.accent
                        }),
                );
            }

            // 2. Inner warm radial flash halo during first 55%
            if t < 0.55 {
                let halo_t = t / 0.55;
                let halo = Path::circle(Point::new(cx, cy), 12.0 + halo_t * 36.0);
                frame.fill(
                    &halo,
                    Color {
                        a: (1.0 - halo_t) * 0.34,
                        ..burst.accent
                    },
                );
            }

            // 3. Radial confetti, sparkle stars, and glowing rings with gentle gravity arc
            for (idx, p) in burst.particles.iter().enumerate() {
                let dist = ease * p.speed;
                let px = cx + p.angle.cos() * dist;
                let py = cy + p.angle.sin() * dist + t * t * 18.0 - ease * 10.0;
                let radius = p.size * (1.0 - t * 0.45);
                if radius <= 0.5 {
                    continue;
                }
                let col = Color {
                    a: fade,
                    ..p.color
                };
                if idx % 3 == 0 {
                    // 4-point Telegram sparkle star!
                    let r_out = radius * 1.65;
                    let r_in = radius * 0.48;
                    let star = Path::new(|b| {
                        b.move_to(Point::new(px, py - r_out));
                        b.line_to(Point::new(px + r_in, py - r_in));
                        b.line_to(Point::new(px + r_out, py));
                        b.line_to(Point::new(px + r_in, py + r_in));
                        b.line_to(Point::new(px, py + r_out));
                        b.line_to(Point::new(px - r_in, py + r_in));
                        b.line_to(Point::new(px - r_out, py));
                        b.line_to(Point::new(px - r_in, py - r_in));
                        b.close();
                    });
                    frame.fill(&star, col);
                } else if p.is_ring {
                    let dot = Path::circle(Point::new(px, py), radius);
                    frame.stroke(&dot, Stroke::default().with_width(2.0).with_color(col));
                } else {
                    let dot = Path::circle(Point::new(px, py), radius);
                    frame.fill(&dot, col);
                }
            }

            // 4. Spring-popped floating emoji badge rising smoothly from click point
            let pop_scale = if t < 0.22 {
                0.55 + (t / 0.22) * 0.85 // overshoot to 1.4x
            } else if t < 0.40 {
                1.40 - ((t - 0.22) / 0.18) * 0.35 // settle to 1.05x
            } else {
                1.05 - ((t - 0.40) / 0.60) * 0.25
            };
            let float_y = cy - 10.0 - ease * 40.0;
            let badge_r = 18.0 * pop_scale;
            let primary_col = burst.particles.first().map(|p| p.color).unwrap_or(burst.accent);
            frame.fill(
                &Path::circle(Point::new(cx, float_y), badge_r),
                Color {
                    a: fade * 0.92,
                    ..primary_col
                },
            );
            frame.stroke(
                &Path::circle(Point::new(cx, float_y), badge_r),
                Stroke::default()
                    .with_width(2.0)
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, fade * 0.85)),
            );
            frame.fill_text(canvas::Text {
                content: burst.emoji.clone(),
                position: Point::new(cx - 10.5 * pop_scale, float_y - 11.5 * pop_scale),
                color: Color::from_rgba(1.0, 1.0, 1.0, fade),
                size: iced::Pixels(21.0 * pop_scale),
                font: crate::widgets::icons::emoji_font(),
                ..canvas::Text::default()
            });
        }

        vec![frame.into_geometry()]
    }
}

pub fn reaction_burst_overlay<'a, Message: 'a>(
    bursts: &'a [ReactionBurst],
    now: Instant,
) -> Element<'a, Message> {
    Canvas::new(ReactionCanvasProgram { bursts, now })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

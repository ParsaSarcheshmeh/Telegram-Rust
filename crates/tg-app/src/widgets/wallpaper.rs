//! GPU-accelerated Telegram Desktop chat wallpaper canvas
//! (Telegram Pattern Doodle, Cosmic Stars, Aurora Gradient, and Solid Minimal).

use iced::widget::canvas::{self, Canvas, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};
use tg_theme::{TelegramPalette, WallpaperStyle};

use crate::message::Message;
use crate::style::to_color;

pub struct WallpaperCanvas {
    pub palette: TelegramPalette,
    pub style: WallpaperStyle,
}

impl canvas::Program<Message> for WallpaperCanvas {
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

        // Base fill
        frame.fill_rectangle(
            Point::ORIGIN,
            bounds.size(),
            to_color(self.palette.chat_bg),
        );

        match self.style {
            WallpaperStyle::Solid => {}
            WallpaperStyle::AuroraGradient => {
                let bands = 18;
                let band_h = bounds.height / bands as f32 + 1.0;
                for i in 0..bands {
                    let t = i as f32 / (bands - 1) as f32;
                    let c = self.palette.chat_bg.mix(self.palette.chat_bg_secondary, t);
                    frame.fill_rectangle(
                        Point::new(0.0, i as f32 * band_h),
                        Size::new(bounds.width, band_h + 1.0),
                        to_color(c),
                    );
                }
                // Soft radial accent glow
                let glow = Path::circle(
                    Point::new(bounds.width * 0.72, bounds.height * 0.25),
                    bounds.width.max(bounds.height) * 0.42,
                );
                frame.fill(&glow, to_color(self.palette.accent.with_alpha(0.08)));
            }
            WallpaperStyle::NightStars => {
                // Soft subtle gradient + deterministic starfield
                let bands = 12;
                let band_h = bounds.height / bands as f32 + 1.0;
                for i in 0..bands {
                    let t = i as f32 / (bands - 1) as f32;
                    let c = self.palette.chat_bg.mix(self.palette.chat_bg_secondary, t);
                    frame.fill_rectangle(
                        Point::new(0.0, i as f32 * band_h),
                        Size::new(bounds.width, band_h + 1.0),
                        to_color(c),
                    );
                }
                let star_color = if self.palette.is_dark {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.22)
                } else {
                    to_color(self.palette.chat_pattern_tint)
                };
                let step = 64.0;
                let cols = (bounds.width / step).ceil() as i32 + 1;
                let rows = (bounds.height / step).ceil() as i32 + 1;
                for r in 0..rows {
                    for c in 0..cols {
                        let hash = ((r * 73856093) ^ (c * 19349663)).unsigned_abs();
                        let ox = (hash % 50) as f32;
                        let oy = ((hash / 53) % 50) as f32;
                        let rad = if hash % 7 == 0 { 2.0 } else { 1.1 };
                        let p = Point::new(c as f32 * step + ox, r as f32 * step + oy);
                        frame.fill(&Path::circle(p, rad), star_color);
                    }
                }
            }
            WallpaperStyle::TelegramDoodle => {
                // Soft gradient backdrop
                let bands = 14;
                let band_h = bounds.height / bands as f32 + 1.0;
                for i in 0..bands {
                    let t = i as f32 / (bands - 1) as f32;
                    let c = self.palette.chat_bg.mix(self.palette.chat_bg_secondary, t);
                    frame.fill_rectangle(
                        Point::new(0.0, i as f32 * band_h),
                        Size::new(bounds.width, band_h + 1.0),
                        to_color(c),
                    );
                }

                // Authentic subtle geometric Telegram doodle motifs (paper planes, diamonds, bubbles, rings)
                let tint = to_color(self.palette.chat_pattern_tint);
                let stroke = Stroke::default().with_width(1.3).with_color(tint);
                let cell = 84.0;
                let cols = (bounds.width / cell).ceil() as i32 + 1;
                let rows = (bounds.height / cell).ceil() as i32 + 1;

                for r in 0..rows {
                    for c in 0..cols {
                        let x = c as f32 * cell + if r % 2 == 1 { cell * 0.5 } else { 0.0 };
                        let y = r as f32 * cell + 24.0;
                        match (r + c) % 4 {
                            0 => {
                                // Subtle paper plane motif
                                let plane = Path::new(|b| {
                                    b.move_to(Point::new(x - 9.0, y + 4.0));
                                    b.line_to(Point::new(x + 11.0, y - 5.0));
                                    b.line_to(Point::new(x + 2.0, y + 10.0));
                                    b.line_to(Point::new(x - 1.0, y + 4.0));
                                    b.close();
                                });
                                frame.stroke(&plane, stroke);
                            }
                            1 => {
                                // Subtle chat bubble motif
                                let bubble = Path::rounded_rectangle(
                                    Point::new(x - 8.0, y - 6.0),
                                    Size::new(16.0, 12.0),
                                    4.0.into(),
                                );
                                frame.stroke(&bubble, stroke);
                            }
                            2 => {
                                // Subtle star / diamond motif
                                let diamond = Path::new(|b| {
                                    b.move_to(Point::new(x, y - 8.0));
                                    b.line_to(Point::new(x + 7.0, y));
                                    b.line_to(Point::new(x, y + 8.0));
                                    b.line_to(Point::new(x - 7.0, y));
                                    b.close();
                                });
                                frame.stroke(&diamond, stroke);
                            }
                            _ => {
                                // Subtle ring motif
                                frame.stroke(&Path::circle(Point::new(x, y), 6.0), stroke);
                            }
                        }
                    }
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

pub fn wallpaper_widget<'a>(
    palette: TelegramPalette,
    style: WallpaperStyle,
) -> Element<'a, Message> {
    Canvas::new(WallpaperCanvas { palette, style })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

//! Authentic Telegram Desktop Tabbed Media Picker (Emoji | Stickers | GIFs):
//! - Categorized Emoji grid with zero glyph overlap
//! - Real transparent WebP sticker previews (click to send immediately)
//! - Live looping animated GIF previews with "GIF" corner badge (click to send immediately)

use iced::widget::{
    Column, Row, Space, Stack, button, column, container, image, row, scrollable, text,
};
use iced::{Alignment, ContentFit, Element, Font, Length};
use tg_i18n::I18n;
use tg_theme::TelegramPalette;

use crate::message::{Message, PickerTab};
use crate::style::{
    card_style, icon_button_style, panel_style, pill_badge_style, slim_scrollable_style,
    subtle_chip_button_style, to_color,
};
use crate::widgets::media_player::{AnimatedMediaCache, BUILTIN_GIFS, BUILTIN_STICKERS};

const EMOJI_CATEGORIES: &[(&str, &[&str])] = &[
    (
        "Smileys & Reactions",
        &[
            "😀", "😁", "😂", "🤣", "😊", "😍", "🥰", "😎", "🤩", "🤔", "🤯", "😢", "😭", "😡",
            "🥳", "😴", "😇", "🤗",
        ],
    ),
    (
        "Gestures & Hearts",
        &[
            "👍", "👎", "👏", "🙏", "🙌", "🤝", "✌️", "💪", "❤️", "🧡", "💛", "💚", "💙", "💜",
            "🖤", "🤍", "💔", "💯",
        ],
    ),
    (
        "Objects & Tech",
        &[
            "🔥", "⚡", "✨", "🎉", "🚀", "🦀", "💻", "📱", "🎧", "🎵", "📸", "🎬", "📌", "🔒",
            "🛡️", "🌟", "🌙", "☕",
        ],
    ),
];

pub fn media_picker_view<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    active_tab: PickerTab,
    media_cache: &AnimatedMediaCache,
    anim_elapsed_ms: u64,
) -> Element<'a, Message> {
    let tab_bar = row![
        tab_btn(palette, "😊", i18n.t("picker.emoji"), PickerTab::Emoji, active_tab),
        tab_btn(
            palette,
            "🎨",
            i18n.t("picker.stickers"),
            PickerTab::Stickers,
            active_tab,
        ),
        tab_btn(palette, "GIF", i18n.t("picker.gifs"), PickerTab::Gifs, active_tab),
        Space::new().width(Length::Fill),
        button(text("✕").size(13).color(to_color(palette.text_secondary)))
            .padding([4, 8])
            .style(icon_button_style(palette, false))
            .on_press(Message::ToggleEmojiPicker),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .padding([6, 12]);

    let body: Element<'a, Message> = match active_tab {
        PickerTab::Emoji => {
            let mut col = Column::new().spacing(8).padding([6, 12]);
            for &(cat_name, emojis) in EMOJI_CATEGORIES {
                col = col.push(
                    text(cat_name)
                        .size(11)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(palette.text_muted)),
                );
                for chunk in emojis.chunks(9) {
                    let mut r = Row::new().spacing(4).align_y(Alignment::Center);
                    for &emoji in chunk {
                        r = r.push(
                            button(
                                container(text(emoji).size(19))
                                    .width(Length::Fixed(34.0))
                                    .height(Length::Fixed(32.0))
                                    .center_x(Length::Fixed(34.0))
                                    .center_y(Length::Fixed(32.0)),
                            )
                            .padding(0)
                            .style(icon_button_style(palette, false))
                            .on_press(Message::InsertEmoji(emoji.to_string())),
                        );
                    }
                    col = col.push(r);
                }
            }
            scrollable(col)
                .height(Length::Fixed(178.0))
                .style(slim_scrollable_style(palette))
                .into()
        }

        PickerTab::Stickers => {
            let mut srow = Row::new().spacing(12).padding([10, 14]).align_y(Alignment::Center);
            for st in BUILTIN_STICKERS {
                let key = format!("builtin:sticker:{}", st.id);
                let thumb: Element<'a, Message> =
                    if let Some(handle) = media_cache.frame_for(&key, anim_elapsed_ms) {
                        image(handle)
                            .width(Length::Fixed(86.0))
                            .height(Length::Fixed(86.0))
                            .content_fit(ContentFit::Contain)
                            .into()
                    } else {
                        text(st.emoji).size(44).into()
                    };

                srow = srow.push(
                    button(
                        column![
                            thumb,
                            text(st.label)
                                .size(11)
                                .color(to_color(palette.text_secondary)),
                        ]
                        .spacing(4)
                        .align_x(Alignment::Center),
                    )
                    .padding([8, 12])
                    .style(icon_button_style(palette, false))
                    .on_press(Message::SendBuiltinSticker(st.id)),
                );
            }
            container(srow)
                .height(Length::Fixed(146.0))
                .width(Length::Fill)
                .into()
        }

        PickerTab::Gifs => {
            let mut grow = Row::new().spacing(12).padding([10, 14]).align_y(Alignment::Center);
            for gif in BUILTIN_GIFS {
                let key = format!("builtin:gif:{}", gif.id);
                let card_bg = palette.accent.with_alpha(0.10);
                let card_border = palette.border;

                let preview: Element<'a, Message> =
                    if let Some(handle) = media_cache.frame_for(&key, anim_elapsed_ms) {
                        let badge = container(
                            text("GIF")
                                .size(9.5)
                                .font(Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Font::with_name("Vazirmatn")
                                })
                                .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
                        )
                        .padding([2, 6])
                        .style(|_| pill_badge_style(tg_theme::Rgba::rgba(0, 0, 0, 165), 6.0));

                        Stack::new()
                            .push(
                                image(handle)
                                    .width(Length::Fixed(156.0))
                                    .height(Length::Fixed(104.0))
                                    .content_fit(ContentFit::Cover),
                            )
                            .push(container(badge).padding(6))
                            .into()
                    } else {
                        container(text("GIF").size(16))
                            .width(Length::Fixed(156.0))
                            .height(Length::Fixed(104.0))
                            .center_x(Length::Fixed(156.0))
                            .center_y(Length::Fixed(104.0))
                            .into()
                    };

                grow = grow.push(
                    button(
                        column![
                            container(preview)
                                .clip(true)
                                .style(move |_| card_style(card_bg, card_border, 10.0)),
                            text(gif.label)
                                .size(11)
                                .color(to_color(palette.text_secondary)),
                        ]
                        .spacing(4)
                        .align_x(Alignment::Center),
                    )
                    .padding(4)
                    .style(icon_button_style(palette, false))
                    .on_press(Message::SendBuiltinGif(gif.id)),
                );
            }
            container(grow)
                .height(Length::Fixed(152.0))
                .width(Length::Fill)
                .into()
        }
    };

    let bg = palette.composer_bg;
    let border = palette.border;
    container(column![tab_bar, body])
        .width(Length::Fill)
        .style(move |_| panel_style(bg, Some(border)))
        .into()
}

fn tab_btn<'a>(
    palette: &TelegramPalette,
    icon: &str,
    label: &str,
    tab: PickerTab,
    active: PickerTab,
) -> Element<'a, Message> {
    button(
        row![
            text(icon.to_string()).size(12.5),
            text(label.to_string())
                .size(12)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                }),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([5, 11])
    .style(subtle_chip_button_style(palette, tab == active))
    .on_press(Message::SelectPickerTab(tab))
    .into()
}

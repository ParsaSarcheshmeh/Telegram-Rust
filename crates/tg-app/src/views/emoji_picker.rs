//! Authentic Telegram Desktop Tabbed Media Picker (Emoji | Stickers | GIFs):
//! - Full-color Emoji grid using Noto Color Emoji (zero monochrome fallbacks!)
//! - Real Telegram Sticker Packs synced via MTProto `messages.getAllStickers` + `messages.getFeaturedStickers` + `messages.getStickerSet`
//! - Real Telegram Saved GIFs synced via MTProto `messages.getSavedGifs`
//! - Zero artificial/fake assets — every sticker (.tgs Lottie, .webm VP9, .webp) & GIF (.mp4) is real Telegram cloud media!

use iced::widget::{
    Column, Row, Space, Stack, button, column, container, image, row, scrollable, text,
};
use iced::{Alignment, ContentFit, Element, Font, Length};
use tg_i18n::I18n;
use tg_mtproto::{SavedGifItem, StickerPack};
use tg_theme::TelegramPalette;

use crate::message::{Message, PickerTab};
use crate::style::{
    accent_button_style, card_style, icon_button_style, panel_style, pill_badge_style,
    slim_scrollable_style, subtle_chip_button_style, to_color,
};
use crate::widgets::{icons, media_player::AnimatedMediaCache};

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

#[allow(clippy::too_many_arguments)]
pub fn media_picker_view<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    active_tab: PickerTab,
    is_live: bool,
    sticker_packs: &[StickerPack],
    selected_pack_id: Option<i64>,
    saved_gifs: &[SavedGifItem],
    media_cache: &AnimatedMediaCache,
    anim_elapsed_ms: u64,
) -> Element<'a, Message> {
    let white = tg_theme::Rgba::rgb(255, 255, 255);
    let tab_bar = row![
        tab_btn(
            palette,
            icons::smile(
                14.0,
                if active_tab == PickerTab::Emoji {
                    white
                } else {
                    palette.text_secondary
                },
            )
            .into(),
            i18n.t("picker.emoji"),
            PickerTab::Emoji,
            active_tab,
        ),
        tab_btn(
            palette,
            icons::sticker(
                14.0,
                if active_tab == PickerTab::Stickers {
                    white
                } else {
                    palette.text_secondary
                },
            )
            .into(),
            i18n.t("picker.stickers"),
            PickerTab::Stickers,
            active_tab,
        ),
        tab_btn(
            palette,
            text("GIF")
                .size(10.5)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(if active_tab == PickerTab::Gifs {
                    white
                } else {
                    palette.text_secondary
                }))
                .into(),
            i18n.t("picker.gifs"),
            PickerTab::Gifs,
            active_tab,
        ),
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
                                container(text(emoji).font(icons::emoji_font()).size(19))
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
                .height(Length::Fixed(186.0))
                .style(slim_scrollable_style(palette))
                .into()
        }

        PickerTab::Stickers => {
            if !is_live {
                return wrap_picker(
                    palette,
                    tab_bar,
                    sign_in_prompt(
                        palette,
                        "Sign in to your Telegram account to sync your real Telegram sticker packs (.tgs animated Lottie, .webm video, & .webp).",
                    ),
                );
            }

            if sticker_packs.is_empty() {
                return wrap_picker(
                    palette,
                    tab_bar,
                    container(
                        column![
                            text("Loading your official Telegram sticker packs...")
                                .size(12.5)
                                .color(to_color(palette.text_secondary)),
                            button(text("Refresh Packs").size(12))
                                .padding([5, 12])
                                .style(subtle_chip_button_style(palette, false))
                                .on_press(Message::RefreshStickersAndGifs),
                        ]
                        .spacing(8)
                        .align_x(Alignment::Center),
                    )
                    .height(Length::Fixed(186.0))
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .into(),
                );
            }

            // Pack selector strip (installed + official featured Telegram packs!)
            let active_pack = selected_pack_id
                .and_then(|id| sticker_packs.iter().find(|p| p.id == id))
                .or_else(|| sticker_packs.first());

            let mut pack_bar = Row::new().spacing(6).padding([4, 12]);
            for p in sticker_packs.iter().take(12) {
                let is_active = active_pack.is_some_and(|a| a.id == p.id);
                let short_title: String = p.title.chars().take(16).collect();
                pack_bar = pack_bar.push(
                    button(
                        text(short_title)
                            .size(11.5)
                            .wrapping(text::Wrapping::None),
                    )
                    .padding([4, 10])
                    .style(subtle_chip_button_style(palette, is_active))
                    .on_press(Message::SelectStickerPack(p.id)),
                );
            }

            let mut grid = Column::new().spacing(8).padding([6, 12]);
            if let Some(pack) = active_pack {
                if !pack.loaded {
                    grid = grid.push(
                        container(
                            text(format!("Loading \"{}\" from Telegram...", pack.title))
                                .size(12)
                                .color(to_color(palette.text_secondary)),
                        )
                        .padding([24, 0])
                        .width(Length::Fill)
                        .center_x(Length::Fill),
                    );
                } else {
                    for chunk in pack.stickers.chunks(6) {
                        let mut r = Row::new().spacing(8).align_y(Alignment::Center);
                        for st in chunk {
                            let thumb: Element<'a, Message> = if let Some(handle) = st
                                .local_path
                                .as_ref()
                                .and_then(|p| media_cache.frame_for(&p.to_string_lossy(), anim_elapsed_ms))
                            {
                                image(handle)
                                    .width(Length::Fixed(72.0))
                                    .height(Length::Fixed(72.0))
                                    .content_fit(ContentFit::Contain)
                                    .into()
                            } else {
                                container(
                                    text(if st.emoji.is_empty() {
                                        "⋯".to_string()
                                    } else {
                                        st.emoji.clone()
                                    })
                                    .font(icons::emoji_font())
                                    .size(30),
                                )
                                .width(Length::Fixed(72.0))
                                .height(Length::Fixed(72.0))
                                .center_x(Length::Fixed(72.0))
                                .center_y(Length::Fixed(72.0))
                                .into()
                            };

                            r = r.push(
                                button(thumb)
                                    .padding(4)
                                    .style(icon_button_style(palette, false))
                                    .on_press(Message::SendRealDocument(st.doc_ref.clone())),
                            );
                        }
                        grid = grid.push(r);
                    }
                }
            }

            column![
                scrollable(pack_bar)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(3).scroller_width(3),
                    ))
                    .width(Length::Fill),
                scrollable(grid)
                    .height(Length::Fixed(164.0))
                    .style(slim_scrollable_style(palette)),
            ]
            .spacing(4)
            .into()
        }

        PickerTab::Gifs => {
            if !is_live {
                return wrap_picker(
                    palette,
                    tab_bar,
                    sign_in_prompt(
                        palette,
                        "Sign in to your Telegram account to sync your real Telegram Saved GIFs.",
                    ),
                );
            }

            if saved_gifs.is_empty() {
                return wrap_picker(
                    palette,
                    tab_bar,
                    container(
                        column![
                            text("No saved GIFs loaded yet — click Refresh or save GIFs in Telegram.")
                                .size(12.5)
                                .color(to_color(palette.text_secondary)),
                            button(text("Refresh Saved GIFs").size(12))
                                .padding([5, 12])
                                .style(subtle_chip_button_style(palette, false))
                                .on_press(Message::RefreshStickersAndGifs),
                        ]
                        .spacing(8)
                        .align_x(Alignment::Center),
                    )
                    .height(Length::Fixed(186.0))
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .into(),
                );
            }

            let mut grid = Column::new().spacing(8).padding([8, 12]);
            let card_bg = palette.accent.with_alpha(0.08);
            let card_border = palette.border;
            for chunk in saved_gifs.chunks(4) {
                let mut r = Row::new().spacing(8).align_y(Alignment::Center);
                for gif in chunk {
                    let preview: Element<'a, Message> = if let Some(handle) = gif
                        .local_path
                        .as_ref()
                        .and_then(|p| media_cache.frame_for(&p.to_string_lossy(), anim_elapsed_ms))
                    {
                        let badge = container(
                            text("GIF")
                                .size(9)
                                .font(Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Font::with_name("Vazirmatn")
                                })
                                .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
                        )
                        .padding([2, 5])
                        .style(|_| pill_badge_style(tg_theme::Rgba::rgba(0, 0, 0, 165), 5.0));

                        Stack::new()
                            .push(
                                image(handle)
                                    .width(Length::Fixed(132.0))
                                    .height(Length::Fixed(88.0))
                                    .content_fit(ContentFit::Cover),
                            )
                            .push(container(badge).padding(5))
                            .into()
                    } else {
                        container(
                            text("GIF")
                                .size(12)
                                .color(to_color(palette.text_secondary)),
                        )
                        .width(Length::Fixed(132.0))
                        .height(Length::Fixed(88.0))
                        .center_x(Length::Fixed(132.0))
                        .center_y(Length::Fixed(88.0))
                        .into()
                    };

                    r = r.push(
                        button(
                            container(preview)
                                .clip(true)
                                .style(move |_| card_style(card_bg, card_border, 8.0)),
                        )
                        .padding(0)
                        .style(icon_button_style(palette, false))
                        .on_press(Message::SendRealDocument(gif.doc_ref.clone())),
                    );
                }
                grid = grid.push(r);
            }

            scrollable(grid)
                .height(Length::Fixed(186.0))
                .style(slim_scrollable_style(palette))
                .into()
        }
    };

    wrap_picker(palette, tab_bar, body)
}

fn wrap_picker<'a>(
    palette: &TelegramPalette,
    tab_bar: Row<'a, Message>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let bg = palette.composer_bg;
    let border = palette.border;
    container(column![tab_bar, body])
        .width(Length::Fill)
        .style(move |_| panel_style(bg, Some(border)))
        .into()
}

fn sign_in_prompt<'a>(palette: &TelegramPalette, msg: &str) -> Element<'a, Message> {
    container(
        column![
            text(msg.to_string())
                .size(12.5)
                .color(to_color(palette.text_secondary)),
            button(text("Sign in to Telegram").size(12.5))
                .padding([6, 16])
                .style(accent_button_style(palette))
                .on_press(Message::OpenSignInScreen),
        ]
        .spacing(10)
        .align_x(Alignment::Center),
    )
    .height(Length::Fixed(156.0))
    .width(Length::Fill)
    .padding([12, 24])
    .center_x(Length::Fill)
    .center_y(Length::Fill)
    .into()
}

fn tab_btn<'a>(
    palette: &TelegramPalette,
    icon: Element<'a, Message>,
    label: &str,
    tab: PickerTab,
    active: PickerTab,
) -> Element<'a, Message> {
    button(
        row![
            icon,
            text(label.to_string())
                .size(12)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([5, 11])
    .style(subtle_chip_button_style(palette, tab == active))
    .on_press(Message::SelectPickerTab(tab))
    .into()
}

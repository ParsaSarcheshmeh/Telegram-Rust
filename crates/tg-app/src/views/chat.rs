//! Authentic Telegram Desktop Main Chat View:
//! - Header bar with avatar, verified badge, status, search-in-chat, mute, info toggle
//! - Pinned message banner
//! - Layered GPU Wallpaper Canvas + Scrollable Telegram Message Bubbles
//! - Rich media cards (Photo, Document, Voice Waveform, Sticker, Interactive Poll)
//! - Reply quote bar, Forwarded header, Clickable Reactions, Action bar
//! - Rich Composer Bar with Reply/Edit banner, Emoji popover, Attach, Silent Send, Paper-Plane Send

use iced::alignment::Horizontal;
use iced::widget::{
    Column, Row, Space, Stack, button, column, container, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Font, Length};
use tg_i18n::{I18n, is_text_rtl};
use tg_mtproto::{ChatKind, ChatMessage, DialogItem, MediaAttachment};
use tg_theme::{CustomizationConfig, TelegramPalette, peer_color};

use crate::message::Message;
use crate::style::{
    accent_button_style, card_style, icon_button_style, message_bubble_style, panel_style,
    pill_badge_style, reaction_pill_style, slim_scrollable_style, subtle_chip_button_style,
    telegram_input_style, to_color,
};
use crate::widgets::{avatar::avatar_widget, icons, wallpaper::wallpaper_widget};

const QUICK_EMOJIS: &[&str] = &[
    "👍", "❤️", "🔥", "😂", "😍", "🎉", "👏", "🚀", "⚡", "🦀", "🙏", "😎", "🤔", "💯", "✨",
    "😢",
];

#[allow(clippy::too_many_arguments)]
pub fn chat_view<'a>(
    palette: &TelegramPalette,
    custom: &CustomizationConfig,
    i18n: &'a I18n,
    dialog: Option<&DialogItem>,
    messages: &[ChatMessage],
    composer_text: &str,
    reply_target: Option<&ChatMessage>,
    edit_target: Option<&ChatMessage>,
    silent_send: bool,
    show_emoji_picker: bool,
    chat_search_open: bool,
    chat_search_query: &str,
    info_panel_open: bool,
    ghost_mode: bool,
) -> Element<'a, Message> {
    let Some(dialog) = dialog else {
        // Authentic Telegram Desktop empty-state over wallpaper
        let pill = container(
            text(i18n.t("chat.select_prompt"))
                .size(13)
                .color(to_color(palette.msg_service_text)),
        )
        .padding([7, 16])
        .style({
            let bg = palette.msg_service_bg;
            move |_| pill_badge_style(bg, 16.0)
        });

        let overlay = container(pill)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill);

        return Stack::new()
            .push(wallpaper_widget(palette.clone(), custom.wallpaper))
            .push(overlay)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    };

    let rtl = i18n.is_rtl();

    // 1. TOP CHAT HEADER BAR
    let av = avatar_widget(
        dialog.id,
        dialog.avatar_initials.clone(),
        dialog.kind,
        dialog.online,
        palette.online_dot,
        palette.header_bg,
        palette.accent,
        38.0,
    );

    let title_row = {
        let mut r = row![
            text(dialog.title.clone())
                .size(15)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(palette.text_primary))
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        if dialog.verified {
            r = r.push(icons::verified(15.0, palette.accent));
        }
        r
    };

    let subtitle_str = if dialog.online {
        i18n.t("chat.online").to_string()
    } else if dialog.kind == ChatKind::Bot {
        i18n.t("chat.bot").to_string()
    } else {
        dialog.status_text.clone()
    };

    let peer_meta = column![
        title_row,
        text(subtitle_str)
            .size(12)
            .color(to_color(if dialog.online {
                palette.accent
            } else {
                palette.text_secondary
            })),
    ]
    .spacing(1);

    let peer_btn = button(
        if rtl {
            row![peer_meta, av]
        } else {
            row![av, peer_meta]
        }
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([4, 8])
    .style(icon_button_style(palette, false))
    .on_press(Message::ToggleInfoPanel);

    let mut action_btns = Row::new().spacing(4).align_y(Alignment::Center);
    if ghost_mode {
        let ghost_pill = container(
            row![
                icons::ghost(13.0, palette.accent),
                text(i18n.t("nav.ghost_mode"))
                    .size(11)
                    .color(to_color(palette.accent)),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([4, 9])
        .style({
            let bg = palette.accent.with_alpha(0.14);
            move |_| pill_badge_style(bg, 12.0)
        });
        action_btns = action_btns.push(ghost_pill);
    }

    action_btns = action_btns
        .push(
            button(icons::search(18.0, if chat_search_open { palette.accent } else { palette.text_secondary }))
                .padding(8)
                .style(icon_button_style(palette, chat_search_open))
                .on_press(Message::ToggleChatSearch),
        )
        .push(
            button(icons::bell(18.0, if dialog.muted { palette.text_muted } else { palette.text_secondary }))
                .padding(8)
                .style(icon_button_style(palette, dialog.muted))
                .on_press(Message::ToggleMuteChat(dialog.id)),
        )
        .push(
            button(icons::info(18.0, if info_panel_open { palette.accent } else { palette.text_secondary }))
                .padding(8)
                .style(icon_button_style(palette, info_panel_open))
                .on_press(Message::ToggleInfoPanel),
        );

    let header_row = if rtl {
        row![action_btns, Space::new().width(Length::Fill), peer_btn]
    } else {
        row![peer_btn, Space::new().width(Length::Fill), action_btns]
    }
    .align_y(Alignment::Center)
    .padding([8, 14]);

    let header_bg = palette.header_bg;
    let border_col = palette.border;
    let mut top_bars = Column::new().push(
        container(header_row)
            .width(Length::Fill)
            .style(move |_| panel_style(header_bg, Some(border_col))),
    );

    // Optional Search-in-chat bar
    if chat_search_open {
        let sbar = row![
            text_input(i18n.t("search.in_chat"), chat_search_query)
                .on_input(Message::ChatSearchChanged)
                .padding([7, 12])
                .size(13)
                .style(telegram_input_style(palette, 16.0)),
            button(text("✕").size(13))
                .padding([6, 10])
                .style(icon_button_style(palette, false))
                .on_press(Message::ToggleChatSearch),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding([6, 14]);
        top_bars = top_bars.push(
            container(sbar)
                .width(Length::Fill)
                .style(move |_| panel_style(header_bg, Some(border_col))),
        );
    }

    // Optional Pinned Message Banner (Telegram Desktop classic)
    if let Some(pinned_preview) = &dialog.pinned_message_preview {
        let pin_stripe = container(Space::new().width(3).height(26)).style({
            let acc = palette.accent;
            move |_| pill_badge_style(acc, 2.0)
        });
        let pin_text = column![
            text(i18n.t("chat.pinned_message"))
                .size(11)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(palette.accent)),
            text(pinned_preview.clone())
                .size(12)
                .color(to_color(palette.text_secondary)),
        ]
        .spacing(1);
        let pin_bar = row![pin_stripe, pin_text]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([6, 16]);
        top_bars = top_bars.push(
            container(pin_bar)
                .width(Length::Fill)
                .style(move |_| panel_style(header_bg, Some(border_col))),
        );
    }

    // 2. MESSAGE STREAM OVER WALLPAPER CANVAS
    let q = chat_search_query.trim().to_lowercase();
    let filtered: Vec<&ChatMessage> = messages
        .iter()
        .filter(|m| !chat_search_open || q.is_empty() || m.text.to_lowercase().contains(&q))
        .collect();

    let mut msg_col = Column::new()
        .spacing(custom.density.message_gap())
        .padding([14, 22])
        .width(Length::Fill);

    if filtered.is_empty() {
        let empty = container(
            text(i18n.t("chat.no_messages"))
                .size(13)
                .color(to_color(palette.msg_service_text)),
        )
        .padding([6, 14])
        .style({
            let bg = palette.msg_service_bg;
            move |_| pill_badge_style(bg, 14.0)
        });
        msg_col = msg_col.push(
            container(empty)
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([40, 0]),
        );
    } else {
        let mut last_date_label: Option<String> = None;
        for msg in filtered {
            let date_label = i18n.fmt_date_divider(msg.timestamp);
            if last_date_label.as_deref() != Some(date_label.as_str()) {
                last_date_label = Some(date_label.clone());
                let divider = container(
                    text(date_label)
                        .size(12)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(palette.msg_service_text)),
                )
                .padding([4, 13])
                .style({
                    let bg = palette.msg_service_bg;
                    move |_| pill_badge_style(bg, 14.0)
                });
                msg_col = msg_col.push(
                    container(divider)
                        .width(Length::Fill)
                        .center_x(Length::Fill)
                        .padding([6, 0]),
                );
            }

            msg_col = msg_col.push(render_message_bubble(
                palette,
                custom,
                i18n,
                dialog.kind,
                msg,
            ));
        }
    }

    let messages_scroll = scrollable(msg_col)
        .height(Length::Fill)
        .width(Length::Fill)
        .style(slim_scrollable_style(palette));

    let chat_canvas_area = Stack::new()
        .push(wallpaper_widget(palette.clone(), custom.wallpaper))
        .push(messages_scroll)
        .width(Length::Fill)
        .height(Length::Fill);

    // 3. COMPOSER AREA (Reply/Edit banner + Optional Emoji Bar + Input Row)
    let composer_bg = palette.composer_bg;
    let mut bottom_col = Column::new().width(Length::Fill);

    if let Some(target) = edit_target.or(reply_target) {
        let is_edit = edit_target.is_some();
        let label = if is_edit {
            i18n.t("chat.editing").to_string()
        } else {
            format!("{} {}", i18n.t("chat.replying_to"), target.sender_name)
        };
        let stripe = container(Space::new().width(3).height(28)).style({
            let acc = palette.accent;
            move |_| pill_badge_style(acc, 2.0)
        });
        let preview = column![
            text(label)
                .size(12)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(palette.accent)),
            text(target.text.replace('\n', " "))
                .size(12)
                .color(to_color(palette.text_secondary)),
        ]
        .spacing(1);
        let banner = row![
            stripe,
            preview,
            Space::new().width(Length::Fill),
            button(text("✕").size(13).color(to_color(palette.text_secondary)))
                .padding([4, 8])
                .style(icon_button_style(palette, false))
                .on_press(Message::CancelReplyOrEdit),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding([7, 16]);
        bottom_col = bottom_col.push(
            container(banner)
                .width(Length::Fill)
                .style(move |_| panel_style(composer_bg, Some(border_col))),
        );
    }

    if show_emoji_picker {
        let mut erow = Row::new().spacing(4).padding([6, 14]);
        for &emoji in QUICK_EMOJIS {
            erow = erow.push(
                button(text(emoji).size(17))
                    .padding([4, 6])
                    .style(icon_button_style(palette, false))
                    .on_press(Message::InsertEmoji(emoji.to_string())),
            );
        }
        bottom_col = bottom_col.push(
            container(erow)
                .width(Length::Fill)
                .style(move |_| panel_style(composer_bg, Some(border_col))),
        );
    }

    let attach_btn = button(icons::paperclip(20.0, palette.text_secondary))
        .padding(9)
        .style(icon_button_style(palette, false))
        .on_press(Message::AttachFile);

    let msg_input = text_input(i18n.t("chat.type_message"), composer_text)
        .on_input(Message::ComposerChanged)
        .on_submit(Message::SendMessage)
        .padding([10, 14])
        .size(custom.font_size)
        .style(telegram_input_style(palette, 20.0));

    let silent_btn = button(
        text(if silent_send { "🔕" } else { "🔔" }).size(15),
    )
    .padding([7, 9])
    .style(icon_button_style(palette, silent_send))
    .on_press(Message::ToggleSilentSend);

    let emoji_btn = button(icons::smile(
        20.0,
        if show_emoji_picker {
            palette.accent
        } else {
            palette.text_secondary
        },
    ))
    .padding(9)
    .style(icon_button_style(palette, show_emoji_picker))
    .on_press(Message::ToggleEmojiPicker);

    let send_btn = button(
        container(icons::paper_plane(18.0, tg_theme::Rgba::rgb(255, 255, 255)))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(40.0))
    .height(Length::Fixed(40.0))
    .style(accent_button_style(palette))
    .on_press(Message::SendMessage);

    let composer_row = if rtl {
        row![send_btn, emoji_btn, silent_btn, msg_input, attach_btn]
    } else {
        row![attach_btn, msg_input, silent_btn, emoji_btn, send_btn]
    }
    .spacing(8)
    .align_y(Alignment::Center)
    .padding([9, 14]);

    bottom_col = bottom_col.push(
        container(composer_row)
            .width(Length::Fill)
            .style(move |_| panel_style(composer_bg, Some(border_col))),
    );

    column![top_bars, chat_canvas_area, bottom_col]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn render_message_bubble<'a>(
    palette: &TelegramPalette,
    custom: &CustomizationConfig,
    i18n: &'a I18n,
    chat_kind: ChatKind,
    msg: &ChatMessage,
) -> Element<'a, Message> {
    let text_color = if msg.outgoing {
        palette.msg_out_text
    } else {
        palette.msg_in_text
    };
    let meta_color = if msg.outgoing {
        palette.msg_out_meta
    } else {
        palette.msg_in_meta
    };

    let mut content = Column::new().spacing(5);

    // Group sender header (colorful like official Telegram!)
    if !msg.outgoing && matches!(chat_kind, ChatKind::Group | ChatKind::Channel) {
        let sender_col = peer_color(msg.sender_id);
        content = content.push(
            text(msg.sender_name.clone())
                .size(12.5)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(sender_col)),
        );
    }

    // Forwarded header
    if let Some(fwd) = &msg.forwarded_from {
        content = content.push(
            text(format!("{} {fwd}", i18n.t("chat.forwarded_from")))
                .size(11.5)
                .color(to_color(palette.accent)),
        );
    }

    // Deleted-but-preserved in Anti-Delete Vault badge
    if msg.deleted_in_vault {
        content = content.push(
            container(
                text(format!("🛡 {}", i18n.t("chat.deleted_saved")))
                    .size(10.5)
                    .color(to_color(palette.badge_text)),
            )
            .padding([2, 8])
            .style({
                let d = palette.danger;
                move |_| pill_badge_style(d, 8.0)
            }),
        );
    }

    // Reply preview quote bar
    if let Some((r_author, r_text)) = &msg.reply_preview {
        let bar_color = palette.reply_bar;
        let quote_bg = palette.reply_bar.with_alpha(0.12);
        let quote = container(
            row![
                container(Space::new().width(3).height(26))
                    .style(move |_| pill_badge_style(bar_color, 2.0)),
                column![
                    text(r_author.clone())
                        .size(11.5)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(bar_color)),
                    text(r_text.clone())
                        .size(11.5)
                        .color(to_color(text_color.with_alpha(0.82))),
                ]
                .spacing(1),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([5, 8])
        .width(Length::Fill)
        .style(move |_| pill_badge_style(quote_bg, 7.0));
        content = content.push(quote);
    }

    // Rich media attachment card
    if let Some(media) = &msg.media {
        content = content.push(render_media_card(palette, i18n, msg.id, media));
    }

    // Main message text with automatic Persian/RTL alignment detection!
    if !msg.text.is_empty() {
        let msg_rtl = is_text_rtl(&msg.text);
        content = content.push(
            text(msg.text.clone())
                .size(custom.font_size)
                .align_x(if msg_rtl {
                    Horizontal::Right
                } else {
                    Horizontal::Left
                })
                .width(Length::Fill)
                .color(to_color(text_color)),
        );
    }

    // Reaction pills row
    if !msg.reactions.is_empty() {
        let mut r_row = Row::new().spacing(5);
        for r in &msg.reactions {
            r_row = r_row.push(
                button(
                    text(format!("{} {}", r.emoji, i18n.fmt_number(r.count))).size(11.5),
                )
                .padding([3, 8])
                .style(reaction_pill_style(palette, r.chosen))
                .on_press(Message::ToggleReaction(msg.id, r.emoji.clone())),
            );
        }
        content = content.push(r_row);
    }

    // Footer: views + edited + timestamp + read ticks + compact quick actions
    let mut meta = Row::new().spacing(6).align_y(Alignment::Center);

    // Subtle inline message actions (Reply, React, Edit, Pin, Delete)
    meta = meta
        .push(
            button(text("↩").size(11).color(to_color(meta_color)))
                .padding([1, 4])
                .style(icon_button_style(palette, false))
                .on_press(Message::StartReply(msg.id)),
        )
        .push(
            button(text("❤").size(10).color(to_color(meta_color)))
                .padding([1, 4])
                .style(icon_button_style(palette, false))
                .on_press(Message::ToggleReaction(msg.id, "❤️".into())),
        );
    if msg.outgoing {
        meta = meta.push(
            button(text("✎").size(11).color(to_color(meta_color)))
                .padding([1, 4])
                .style(icon_button_style(palette, false))
                .on_press(Message::StartEdit(msg.id)),
        );
    }
    meta = meta
        .push(
            button(text("📌").size(10).color(to_color(meta_color)))
                .padding([1, 4])
                .style(icon_button_style(palette, false))
                .on_press(Message::PinMessage(msg.id)),
        )
        .push(
            button(text("🗑").size(10).color(to_color(meta_color)))
                .padding([1, 4])
                .style(icon_button_style(palette, false))
                .on_press(Message::DeleteMessage(msg.id)),
        )
        .push(Space::new().width(Length::Fill));

    if let Some(views) = msg.views {
        meta = meta.push(
            text(format!("👁 {}", i18n.fmt_number(views)))
                .size(10.5)
                .color(to_color(meta_color)),
        );
    }
    if msg.silent {
        meta = meta.push(text("🔕").size(10).color(to_color(meta_color)));
    }
    if msg.edited {
        meta = meta.push(
            text(i18n.t("chat.edited"))
                .size(10.5)
                .color(to_color(meta_color)),
        );
    }
    if custom.show_timestamps {
        meta = meta.push(
            text(i18n.fmt_time(msg.timestamp))
                .size(10.5)
                .color(to_color(meta_color)),
        );
    }
    if msg.outgoing {
        meta = meta.push(
            text(if msg.read { "✓✓" } else { "✓" })
                .size(11)
                .color(to_color(if msg.read {
                    palette.read_tick
                } else {
                    meta_color
                })),
        );
    }

    content = content.push(meta);

    let pad_v = custom.density.bubble_padding_v();
    let bubble_palette = palette.clone();
    let bubble_radius = custom.bubble_radius;
    let outgoing = msg.outgoing;
    let deleted = msg.deleted_in_vault;

    let bubble = container(content)
        .padding([pad_v, 13])
        .max_width(540.0)
        .style(move |_| message_bubble_style(&bubble_palette, outgoing, bubble_radius, deleted));

    if msg.outgoing {
        row![Space::new().width(Length::Fill), bubble]
            .width(Length::Fill)
            .into()
    } else {
        row![bubble, Space::new().width(Length::Fill)]
            .width(Length::Fill)
            .into()
    }
}

fn render_media_card<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    msg_id: i32,
    media: &MediaAttachment,
) -> Element<'a, Message> {
    let card_bg = palette.accent.with_alpha(0.11);
    let card_border = palette.accent.with_alpha(0.28);

    match media {
        MediaAttachment::Photo {
            caption_hint,
            width,
            height,
            ..
        } => container(
            column![
                row![
                    text("🖼").size(22),
                    column![
                        text(caption_hint.clone())
                            .size(13)
                            .font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            })
                            .color(to_color(palette.text_primary)),
                        text(format!("Photo • {}×{}", i18n.fmt_number(width), i18n.fmt_number(height)))
                            .size(11)
                            .color(to_color(palette.text_secondary)),
                    ]
                    .spacing(2),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ]
            .spacing(4),
        )
        .padding([16, 14])
        .width(Length::Fill)
        .style(move |_| card_style(card_bg, card_border, 10.0))
        .into(),

        MediaAttachment::Document {
            file_name,
            size_label,
            mime,
            ..
        } => container(
            row![
                container(text("📄").size(18))
                    .padding([8, 10])
                    .style({
                        let acc = palette.accent;
                        move |_| pill_badge_style(acc, 20.0)
                    }),
                column![
                    text(file_name.clone())
                        .size(13)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(palette.text_primary)),
                    text(format!("{size_label} • {mime}"))
                        .size(11)
                        .color(to_color(palette.text_secondary)),
                ]
                .spacing(2),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| card_style(card_bg, card_border, 10.0))
        .into(),

        MediaAttachment::VoiceNote {
            duration_secs,
            waveform,
        } => {
            let mut bars = Row::new().spacing(2).align_y(Alignment::Center);
            for (idx, &v) in waveform.iter().take(20).enumerate() {
                let h = (v as f32).clamp(4.0, 24.0);
                let c = if idx < 8 {
                    palette.accent
                } else {
                    palette.text_muted.with_alpha(0.55)
                };
                bars = bars.push(
                    container(Space::new().width(3).height(h))
                        .style(move |_| pill_badge_style(c, 2.0)),
                );
            }
            container(
                row![
                    container(text("▶").size(13).color(to_color(tg_theme::Rgba::rgb(255, 255, 255))))
                        .padding([7, 10])
                        .style({
                            let acc = palette.accent;
                            move |_| pill_badge_style(acc, 18.0)
                        }),
                    column![
                        bars,
                        text(format!("0:{duration_secs:02} • Voice Message"))
                            .size(10.5)
                            .color(to_color(palette.text_secondary)),
                    ]
                    .spacing(4),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |_| card_style(card_bg, card_border, 10.0))
            .into()
        }

        MediaAttachment::Sticker { emoji, pack_name } => container(
            row![
                text(emoji.clone()).size(40),
                column![
                    text(pack_name.clone())
                        .size(12)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(palette.text_primary)),
                    text("Animated Sticker")
                        .size(10.5)
                        .color(to_color(palette.text_secondary)),
                ]
                .spacing(2),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .into(),

        MediaAttachment::Poll {
            question,
            options,
            total_voters,
        } => {
            let mut pcol = Column::new().spacing(6).push(
                text(format!("📊 {question}"))
                    .size(13.5)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(palette.text_primary)),
            );
            for (idx, opt) in options.iter().enumerate() {
                let pct = if *total_voters > 0 {
                    (opt.votes * 100) / *total_voters
                } else {
                    0
                };
                let label = format!(
                    "{} {} ({}%)",
                    if opt.chosen { "●" } else { "○" },
                    opt.text,
                    i18n.fmt_number(pct)
                );
                pcol = pcol.push(
                    button(text(label).size(12))
                        .width(Length::Fill)
                        .padding([6, 10])
                        .style(subtle_chip_button_style(palette, opt.chosen))
                        .on_press(Message::VotePoll(msg_id, idx)),
                );
            }
            pcol = pcol.push(
                text(format!("{} votes", i18n.fmt_number(total_voters)))
                    .size(10.5)
                    .color(to_color(palette.text_secondary)),
            );
            container(pcol)
                .padding([10, 12])
                .width(Length::Fill)
                .style(move |_| card_style(card_bg, card_border, 10.0))
                .into()
        }
    }
}

//! Authentic Telegram Desktop Main Chat View:
//! - Tight shrink-wrapped Telegram message bubbles (short messages stay compact!)
//! - Full BiDi/RTL paragraph shaping (`\u{200F}`) for mixed Persian + English messages
//! - Zero emoji overlap in reaction pills, polls, media cards, and headers
//! - Bottom-anchored scrollable history (`anchor_bottom()`)
//! - Crisp circular 40px Telegram send button & flat composer bar

use iced::alignment::Horizontal;
use iced::widget::{
    Column, Row, Space, Stack, button, column, container, image, mouse_area, row, scrollable, text,
    text_input,
};
use iced::{Alignment, ContentFit, Element, Font, Length};
use tg_i18n::{I18n, is_text_rtl};
use tg_mtproto::{ChatKind, ChatMessage, DialogItem, MediaAttachment, SavedGifItem, StickerPack};
use tg_theme::{CustomizationConfig, TelegramPalette, peer_color};

use crate::message::{Message, PickerTab};
use crate::style::{
    card_style, circular_accent_button_style, icon_button_style, message_bubble_style, panel_style,
    pill_badge_style, reaction_pill_style, slim_scrollable_style, subtle_chip_button_style,
    telegram_input_style, to_color,
};
use crate::views::emoji_picker::media_picker_view;
use crate::widgets::{
    avatar::avatar_widget, icons, media_player::AnimatedMediaCache, wallpaper::wallpaper_widget,
};

/// Ensure mixed Persian/Arabic + English text paragraphs flow in natural RTL order.
fn bidi_text(s: &str) -> String {
    if !is_text_rtl(s) {
        return s.to_string();
    }
    s.lines()
        .map(|line| {
            if line.trim().is_empty() {
                String::new()
            } else if is_text_rtl(line) {
                format!("\u{200F}{line}")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[allow(clippy::too_many_arguments)]
pub fn chat_view<'a>(
    palette: &TelegramPalette,
    custom: &CustomizationConfig,
    i18n: &'a I18n,
    dialog: Option<&DialogItem>,
    messages: &[ChatMessage],
    history_loading: bool,
    has_more_history: bool,
    composer_text: &str,
    reply_target: Option<&ChatMessage>,
    edit_target: Option<&ChatMessage>,
    silent_send: bool,
    show_emoji_picker: bool,
    picker_tab: PickerTab,
    is_live: bool,
    sticker_packs: &[StickerPack],
    selected_pack_id: Option<i64>,
    saved_gifs: &[SavedGifItem],
    media_cache: &AnimatedMediaCache,
    anim_elapsed_ms: u64,
    chat_search_open: bool,
    chat_search_query: &str,
    info_panel_open: bool,
    ghost_mode: bool,
) -> Element<'a, Message> {
    let Some(dialog) = dialog else {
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
        dialog.avatar_path.as_deref(),
        dialog.kind,
        dialog.online,
        palette.online_dot,
        palette.header_bg,
        palette.accent,
        38.0,
    );

    let title_row = {
        let mut r = row![
            text(bidi_text(&dialog.title))
                .size(15)
                .wrapping(text::Wrapping::None)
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
            .wrapping(text::Wrapping::None)
            .color(to_color(if dialog.online {
                palette.accent
            } else {
                palette.text_secondary
            })),
    ]
    .align_x(if rtl { Alignment::End } else { Alignment::Start })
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
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .style({
            let bg = palette.accent.with_alpha(0.14);
            move |_| pill_badge_style(bg, 12.0)
        });
        action_btns = action_btns.push(ghost_pill);
    }

    action_btns = action_btns
        .push(
            button(icons::search(
                18.0,
                if chat_search_open {
                    palette.accent
                } else {
                    palette.text_secondary
                },
            ))
            .padding(8)
            .style(icon_button_style(palette, chat_search_open))
            .on_press(Message::ToggleChatSearch),
        )
        .push(
            button(icons::bell(
                18.0,
                if dialog.muted {
                    palette.text_muted
                } else {
                    palette.text_secondary
                },
            ))
            .padding(8)
            .style(icon_button_style(palette, dialog.muted))
            .on_press(Message::ToggleMuteChat(dialog.id)),
        )
        .push(
            button(icons::info(
                18.0,
                if info_panel_open {
                    palette.accent
                } else {
                    palette.text_secondary
                },
            ))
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

    // Optional Pinned Message Banner (clean, clipped, RTL-aware)
    if let Some(pinned_preview) = &dialog.pinned_message_preview {
        let pin_stripe = container(Space::new().width(3).height(26)).style({
            let acc = palette.accent;
            move |_| pill_badge_style(acc, 2.0)
        });
        let pin_text = column![
            text(i18n.t("chat.pinned_message"))
                .size(11.5)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(palette.accent)),
            text(bidi_text(pinned_preview))
                .size(12)
                .wrapping(text::Wrapping::None)
                .color(to_color(palette.text_secondary)),
        ]
        .align_x(if rtl { Alignment::End } else { Alignment::Start })
        .spacing(1);
        let pin_bar = if rtl {
            row![
                Space::new().width(Length::Fill),
                container(pin_text).clip(true),
                pin_stripe
            ]
        } else {
            row![pin_stripe, container(pin_text).width(Length::Fill).clip(true)]
        }
        .spacing(10)
        .align_y(Alignment::Center)
        .padding([7, 16]);
        top_bars = top_bars.push(
            container(pin_bar)
                .width(Length::Fill)
                .style(move |_| panel_style(header_bg, Some(border_col))),
        );
    }

    // 2. MESSAGE STREAM OVER WALLPAPER CANVAS (Anchored cleanly to bottom!)
    let q = chat_search_query.trim().to_lowercase();
    let filtered: Vec<&ChatMessage> = messages
        .iter()
        .filter(|m| !chat_search_open || q.is_empty() || m.text.to_lowercase().contains(&q))
        .collect();

    let mut msg_col = Column::new()
        .spacing(custom.density.message_gap() + 3.0)
        .padding([16, 20])
        .width(Length::Fill);

    if history_loading {
        let loading_pill = container(
            text(i18n.t("chat.loading_messages"))
                .size(12.5)
                .color(to_color(palette.msg_service_text)),
        )
        .padding([6, 16])
        .style({
            let bg = palette.msg_service_bg;
            move |_| pill_badge_style(bg, 14.0)
        });
        msg_col = msg_col.push(
            container(loading_pill)
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([8, 0]),
        );
    } else if has_more_history && !filtered.is_empty() {
        let load_btn = button(text(i18n.t("chat.load_older")).size(12))
            .padding([6, 16])
            .style(subtle_chip_button_style(palette, false))
            .on_press(Message::LoadOlderMessages);
        msg_col = msg_col.push(
            container(load_btn)
                .width(Length::Fill)
                .center_x(Length::Fill)
                .padding([4, 0]),
        );
    }

    if filtered.is_empty() && !history_loading {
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
                        .size(11.5)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(palette.msg_service_text)),
                )
                .padding([4, 14])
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
                media_cache,
                anim_elapsed_ms,
            ));
        }
    }

    let messages_scroll = scrollable(msg_col)
        .anchor_bottom()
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
            text(bidi_text(&target.text.replace('\n', " ")))
                .size(12)
                .wrapping(text::Wrapping::None)
                .color(to_color(palette.text_secondary)),
        ]
        .spacing(1);
        let banner = row![
            stripe,
            container(preview).width(Length::Fill).clip(true),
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
        bottom_col = bottom_col.push(media_picker_view(
            palette,
            i18n,
            picker_tab,
            is_live,
            sticker_packs,
            selected_pack_id,
            saved_gifs,
            media_cache,
            anim_elapsed_ms,
        ));
    }

    let attach_btn = button(
        container(icons::paperclip(20.0, palette.text_secondary))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(38.0))
    .height(Length::Fixed(38.0))
    .style(icon_button_style(palette, false))
    .on_press(Message::AttachFile);

    let msg_input = text_input(i18n.t("chat.type_message"), composer_text)
        .on_input(Message::ComposerChanged)
        .on_submit(Message::SendMessage)
        .padding([10, 16])
        .size(custom.font_size)
        .style(telegram_input_style(palette, 20.0));

    let silent_btn = button(
        container(icons::bell(
            18.0,
            if silent_send {
                palette.warning
            } else {
                palette.text_secondary
            },
        ))
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    )
    .width(Length::Fixed(38.0))
    .height(Length::Fixed(38.0))
    .style(icon_button_style(palette, silent_send))
    .on_press(Message::ToggleSilentSend);

    let emoji_btn = button(
        container(icons::smile(
            20.0,
            if show_emoji_picker {
                palette.accent
            } else {
                palette.text_secondary
            },
        ))
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    )
    .width(Length::Fixed(38.0))
    .height(Length::Fixed(38.0))
    .style(icon_button_style(palette, show_emoji_picker))
    .on_press(Message::ToggleEmojiPicker);

    let send_btn = button(
        container(icons::paper_plane(17.0, tg_theme::Rgba::rgb(255, 255, 255)))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(40.0))
    .height(Length::Fixed(40.0))
    .style(circular_accent_button_style(palette))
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
    media_cache: &AnimatedMediaCache,
    anim_elapsed_ms: u64,
) -> Element<'a, Message> {
    // Authentic Telegram Desktop: standalone Stickers render borderless (no bubble rectangle!)
    if msg.text.is_empty() && !msg.deleted_in_vault {
        if let Some(MediaAttachment::Sticker {
            emoji,
            pack_name,
            local_path,
            ..
        }) = &msg.media
        {
            let mut st_col = Column::new()
                .spacing(5)
                .align_x(if msg.outgoing {
                    Alignment::End
                } else {
                    Alignment::Start
                });

            if !msg.outgoing && matches!(chat_kind, ChatKind::Group | ChatKind::Channel) {
                let sender_col = peer_color(msg.sender_id);
                st_col = st_col.push(
                    container(
                        text(bidi_text(&msg.sender_name))
                            .size(12)
                            .font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            })
                            .color(to_color(sender_col)),
                    )
                    .padding([2, 8])
                    .style({
                        let bg = palette.msg_service_bg;
                        move |_| pill_badge_style(bg, 10.0)
                    }),
                );
            }

            let sticker_visual: Element<'a, Message> = if let Some(handle) = local_path
                .as_ref()
                .and_then(|p| media_cache.frame_for(&p.to_string_lossy(), anim_elapsed_ms))
            {
                image(handle)
                    .width(Length::Fixed(164.0))
                    .height(Length::Fixed(164.0))
                    .content_fit(ContentFit::Contain)
                    .into()
            } else {
                container(
                    column![
                        text(emoji.clone()).font(icons::emoji_font()).size(64),
                        text(pack_name.clone())
                            .size(10.5)
                            .color(to_color(palette.msg_service_text)),
                    ]
                    .spacing(2)
                    .align_x(Alignment::Center),
                )
                .padding([10, 18])
                .style({
                    let bg = palette.msg_service_bg;
                    move |_| pill_badge_style(bg, 14.0)
                })
                .into()
            };

            let mut pill_meta = Row::new().spacing(5).align_y(Alignment::Center);
            if custom.show_timestamps {
                pill_meta = pill_meta.push(
                    text(i18n.fmt_time(msg.timestamp))
                        .size(10.5)
                        .color(to_color(palette.msg_service_text)),
                );
            }
            if msg.outgoing {
                pill_meta = pill_meta.push(
                    text(if msg.read { "✓✓" } else { "✓" })
                        .size(10.5)
                        .color(to_color(if msg.read {
                            palette.read_tick
                        } else {
                            palette.msg_service_text
                        })),
                );
            }
            let time_pill = container(pill_meta)
                .padding([2, 8])
                .style({
                    let bg = palette.msg_service_bg;
                    move |_| pill_badge_style(bg, 10.0)
                });

            st_col = st_col.push(sticker_visual).push(time_pill);

            if !msg.reactions.is_empty() {
                st_col = st_col.push(render_reactions_row(palette, i18n, msg));
            }

            let wrapped = mouse_area(st_col).on_right_press(Message::OpenMessageContextMenu(msg.id));
            return if msg.outgoing {
                row![Space::new().width(Length::Fill), wrapped]
                    .width(Length::Fill)
                    .into()
            } else {
                row![wrapped, Space::new().width(Length::Fill)]
                    .width(Length::Fill)
                    .into()
            };
        }
    }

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

    let msg_rtl = is_text_rtl(&msg.text);
    let has_wide_media = matches!(
        msg.media,
        Some(
            MediaAttachment::Poll { .. }
                | MediaAttachment::Photo { .. }
                | MediaAttachment::Animation { .. }
                | MediaAttachment::Document { .. }
                | MediaAttachment::VoiceNote { .. }
        )
    );

    let mut content = Column::new().spacing(6);

    // Group sender header (colorful like official Telegram!)
    if !msg.outgoing && matches!(chat_kind, ChatKind::Group | ChatKind::Channel) {
        let sender_col = peer_color(msg.sender_id);
        content = content.push(
            text(bidi_text(&msg.sender_name))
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
                row![
                    icons::shield(12.0, tg_theme::Rgba::rgb(255, 255, 255)),
                    text(i18n.t("chat.deleted_saved"))
                        .size(10.5)
                        .color(to_color(palette.badge_text)),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([3, 8])
            .style({
                let d = palette.danger;
                move |_| pill_badge_style(d, 8.0)
            }),
        );
    }

    // Reply preview quote bar (shrink-wrapped cleanly, no Fill stretching!)
    if let Some((r_author, r_text)) = &msg.reply_preview {
        let bar_color = palette.reply_bar;
        let quote_bg = palette.reply_bar.with_alpha(0.14);
        let short_reply = if r_text.chars().count() > 54 {
            format!("{}…", r_text.chars().take(54).collect::<String>())
        } else {
            r_text.clone()
        };
        let quote = container(
            row![
                container(Space::new().width(3).height(28))
                    .style(move |_| pill_badge_style(bar_color, 2.0)),
                column![
                    text(bidi_text(r_author))
                        .size(11.5)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(bar_color)),
                    text(bidi_text(&short_reply))
                        .size(11.5)
                        .color(to_color(text_color.with_alpha(0.84))),
                ]
                .spacing(1),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([5, 10])
        .style(move |_| pill_badge_style(quote_bg, 7.0));
        content = content.push(quote);
    }

    // Rich media attachment card
    if let Some(media) = &msg.media {
        content = content.push(render_media_card(
            palette,
            i18n,
            msg,
            media,
            media_cache,
            anim_elapsed_ms,
        ));
    }

    // Main message text — leave `text` alignment default so cosmic-text never double-offsets RTL!
    if !msg.text.is_empty() {
        let txt_widget = text(bidi_text(&msg.text))
            .size(custom.font_size)
            .line_height(1.45)
            .color(to_color(text_color));
        if msg_rtl {
            content = content.push(
                container(txt_widget)
                    .width(Length::Shrink)
                    .align_x(Horizontal::Right),
            );
        } else {
            content = content.push(txt_widget);
        }
    }

    // Reaction pills row — emoji & count separated in a Row so they NEVER overlap!
    if !msg.reactions.is_empty() {
        content = content.push(render_reactions_row(palette, i18n, msg));
    }

    // Compact, authentic Telegram Desktop metadata footer (views + edited + time + checkmarks)
    // Right-click any message for Reply, Copy, Pin, Forward, Edit, Quick Reactions, and Delete!
    let mut meta = Row::new().spacing(6).align_y(Alignment::Center);

    if let Some(views) = msg.views {
        meta = meta.push(
            text(format!("{} views", i18n.fmt_number(views)))
                .size(10.5)
                .color(to_color(meta_color)),
        );
    }
    if msg.silent {
        meta = meta.push(icons::bell(11.0, meta_color));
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

    content = content.push(
        container(meta)
            .width(Length::Shrink)
            .align_x(Horizontal::Right),
    );

    let pad_v = custom.density.bubble_padding_v();
    let bubble_palette = palette.clone();
    let bubble_radius = custom.bubble_radius;
    let outgoing = msg.outgoing;
    let deleted = msg.deleted_in_vault;

    let mut bubble = container(content)
        .padding([pad_v, 13])
        .max_width(470.0)
        .style(move |_| message_bubble_style(&bubble_palette, outgoing, bubble_radius, deleted));

    if has_wide_media {
        bubble = bubble.width(Length::Fixed(370.0));
    }

    let interactive_bubble =
        mouse_area(bubble).on_right_press(Message::OpenMessageContextMenu(msg.id));

    if msg.outgoing {
        row![Space::new().width(Length::Fill), interactive_bubble]
            .width(Length::Fill)
            .into()
    } else {
        row![interactive_bubble, Space::new().width(Length::Fill)]
            .width(Length::Fill)
            .into()
    }
}

fn render_reactions_row<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    msg: &ChatMessage,
) -> Element<'a, Message> {
    let mut r_row = Row::new().spacing(6).align_y(Alignment::Center);
    for r in &msg.reactions {
        r_row = r_row.push(
            button(
                row![
                    text(r.emoji.clone()).font(icons::emoji_font()).size(13),
                    text(i18n.fmt_number(r.count))
                        .size(11.5)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        }),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([3, 9])
            .style(reaction_pill_style(palette, r.chosen))
            .on_press(Message::ToggleReaction(msg.id, r.emoji.clone())),
        );
    }
    r_row.into()
}

fn render_media_card<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    msg: &ChatMessage,
    media: &MediaAttachment,
    media_cache: &AnimatedMediaCache,
    anim_elapsed_ms: u64,
) -> Element<'a, Message> {
    let msg_id = msg.id;
    let card_bg = palette.accent.with_alpha(0.11);
    let card_border = palette.accent.with_alpha(0.28);

    match media {
        MediaAttachment::Photo {
            caption_hint,
            width,
            height,
            local_path,
        } => {
            if let Some(path) = local_path.as_deref().filter(|p| p.exists()) {
                let key = path.to_string_lossy().to_string();
                let img_view = container(
                    image(image::Handle::from_path(path))
                        .width(Length::Fill)
                        .height(Length::Fixed(240.0))
                        .content_fit(ContentFit::Cover),
                )
                .width(Length::Fill)
                .clip(true)
                .style(move |_| card_style(card_bg, card_border, 10.0));

                mouse_area(img_view)
                    .on_press(Message::OpenLightbox {
                        key,
                        title: msg.sender_name.clone(),
                        caption: msg.text.clone(),
                        is_animated: false,
                    })
                    .into()
            } else {
                container(
                    row![
                        container(
                            text("IMG")
                                .size(11)
                                .font(Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Font::with_name("Vazirmatn")
                                })
                                .color(to_color(tg_theme::Rgba::rgb(255, 255, 255)))
                        )
                        .padding([10, 12])
                        .style({
                            let acc = palette.accent;
                            move |_| pill_badge_style(acc, 8.0)
                        }),
                        column![
                            text(caption_hint.clone())
                                .size(13)
                                .font(Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Font::with_name("Vazirmatn")
                                })
                                .color(to_color(palette.text_primary)),
                            text(format!(
                                "Photo • {}×{}",
                                i18n.fmt_number(width),
                                i18n.fmt_number(height)
                            ))
                            .size(11)
                            .color(to_color(palette.text_secondary)),
                        ]
                        .spacing(2),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([12, 12])
                .width(Length::Fill)
                .style(move |_| card_style(card_bg, card_border, 10.0))
                .into()
            }
        }

        MediaAttachment::Animation {
            file_name,
            width,
            height,
            local_path,
            ..
        } => {
            let key = local_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string());
            let aspect = (*height as f32 / (*width).max(1) as f32).clamp(0.45, 1.15);
            let display_h = (340.0 * aspect).clamp(150.0, 250.0);

            if let Some(k) = &key {
                if let Some(handle) = media_cache.frame_for(k, anim_elapsed_ms) {
                    let gif_badge = container(
                        text("GIF")
                            .size(10)
                            .font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            })
                            .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
                    )
                    .padding([3, 7])
                    .style(|_| pill_badge_style(tg_theme::Rgba::rgba(0, 0, 0, 170), 6.0));

                    let anim_stack = Stack::new()
                        .push(
                            image(handle)
                                .width(Length::Fill)
                                .height(Length::Fixed(display_h))
                                .content_fit(ContentFit::Cover),
                        )
                        .push(container(gif_badge).padding(8));

                    let card = container(anim_stack)
                        .width(Length::Fill)
                        .clip(true)
                        .style(move |_| card_style(card_bg, card_border, 10.0));

                    return mouse_area(card)
                        .on_press(Message::OpenLightbox {
                            key: k.clone(),
                            title: file_name.clone(),
                            caption: msg.text.clone(),
                            is_animated: true,
                        })
                        .into();
                }
            }

            // Loading / decoding placeholder for downloading Telegram MP4/GIF
            container(
                row![
                    container(
                        text("GIF")
                            .size(11)
                            .font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            })
                            .color(to_color(tg_theme::Rgba::rgb(255, 255, 255)))
                    )
                    .padding([10, 12])
                    .style({
                        let acc = palette.accent;
                        move |_| pill_badge_style(acc, 8.0)
                    }),
                    column![
                        text(file_name.clone())
                            .size(13)
                            .font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            })
                            .color(to_color(palette.text_primary)),
                        text(format!("Animated GIF • {}×{}", width, height))
                            .size(11)
                            .color(to_color(palette.text_secondary)),
                    ]
                    .spacing(2),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            .padding([12, 12])
            .width(Length::Fill)
            .style(move |_| card_style(card_bg, card_border, 10.0))
            .into()
        }

        MediaAttachment::Document {
            file_name,
            size_label,
            mime,
            local_path,
        } => {
            let action_label = if local_path.as_deref().is_some_and(|p| p.exists()) {
                i18n.t("chat.open_file")
            } else {
                i18n.t("chat.download")
            };
            button(
                row![
                    container(
                        text("FILE")
                            .size(10)
                            .font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            })
                            .color(to_color(tg_theme::Rgba::rgb(255, 255, 255)))
                    )
                    .padding([10, 10])
                    .style({
                        let acc = palette.accent;
                        move |_| pill_badge_style(acc, 18.0)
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
                    .spacing(2)
                    .width(Length::Fill),
                    container(
                        text(action_label)
                            .size(11)
                            .color(to_color(palette.accent))
                    )
                    .padding([4, 9])
                    .style({
                        let bg = palette.accent.with_alpha(0.14);
                        move |_| pill_badge_style(bg, 10.0)
                    }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 10])
            .width(Length::Fill)
            .style(icon_button_style(palette, false))
            .on_press(Message::DownloadDocument(msg_id, file_name.clone()))
            .into()
        }

        MediaAttachment::VoiceNote {
            duration_secs,
            waveform,
            local_path,
        } => {
            let mut bars = Row::new().spacing(3).align_y(Alignment::Center);
            for (idx, &v) in waveform.iter().take(24).enumerate() {
                let h = (v as f32).clamp(4.0, 22.0);
                let c = if idx < 9 {
                    palette.accent
                } else {
                    palette.text_muted.with_alpha(0.55)
                };
                bars = bars.push(
                    container(Space::new().width(3).height(h))
                        .style(move |_| pill_badge_style(c, 2.0)),
                );
            }
            let play_circle = container(
                text("▶")
                    .size(13)
                    .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
            )
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(34.0))
            .center_x(Length::Fixed(34.0))
            .center_y(Length::Fixed(34.0))
            .style({
                let acc = palette.accent;
                move |_| pill_badge_style(acc, 17.0)
            });

            let play_btn: Element<'a, Message> = if let Some(p) = local_path.clone() {
                button(play_circle)
                    .padding(0)
                    .style(icon_button_style(palette, false))
                    .on_press(Message::PlayVoiceNote(p))
                    .into()
            } else {
                play_circle.into()
            };

            container(
                row![
                    play_btn,
                    column![
                        bars,
                        text(format!(
                            "{}:{} • {}",
                            i18n.fmt_number(0),
                            i18n.fmt_number(format!("{duration_secs:02}")),
                            i18n.t("chat.voice_message")
                        ))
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

        MediaAttachment::Sticker {
            emoji,
            pack_name,
            local_path,
            ..
        } => {
            if let Some(handle) = local_path
                .as_ref()
                .and_then(|p| media_cache.frame_for(&p.to_string_lossy(), anim_elapsed_ms))
            {
                image(handle)
                    .width(Length::Fixed(148.0))
                    .height(Length::Fixed(148.0))
                    .content_fit(ContentFit::Contain)
                    .into()
            } else {
                container(
                    row![
                        text(emoji.clone()).size(38),
                        column![
                            text(pack_name.clone())
                                .size(12.5)
                                .font(Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Font::with_name("Vazirmatn")
                                })
                                .color(to_color(palette.text_primary)),
                            text("Sticker")
                                .size(10.5)
                                .color(to_color(palette.text_secondary)),
                        ]
                        .spacing(2),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([6, 8])
                .into()
            }
        }

        MediaAttachment::Poll {
            question,
            options,
            total_voters,
        } => {
            let q_rtl = is_text_rtl(question);
            let q_widget = container(
                text(bidi_text(question))
                    .size(13.5)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(palette.text_primary)),
            )
            .width(Length::Fill)
            .align_x(if q_rtl {
                Horizontal::Right
            } else {
                Horizontal::Left
            });

            let mut pcol = Column::new().spacing(6).push(q_widget);
            for (idx, opt) in options.iter().enumerate() {
                let pct = if *total_voters > 0 {
                    (opt.votes * 100) / *total_voters
                } else {
                    0
                };
                let pct_str = format!("{}%", i18n.fmt_number(pct));
                let opt_row = row![
                    text(if opt.chosen { "●" } else { "○" }).size(11),
                    text(bidi_text(&opt.text)).size(12).width(Length::Fill),
                    text(pct_str).size(11.5).font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    }),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                pcol = pcol.push(
                    button(opt_row)
                        .width(Length::Fill)
                        .padding([7, 12])
                        .style(subtle_chip_button_style(palette, opt.chosen))
                        .on_press(Message::VotePoll(msg_id, idx)),
                );
            }
            pcol = pcol.push(
                text(format!("{} {}", i18n.fmt_number(total_voters), i18n.t("chat.votes")))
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

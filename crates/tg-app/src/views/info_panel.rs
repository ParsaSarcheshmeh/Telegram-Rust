//! Collapsible Right Chat Info & Shared Media Panel (Telegram Desktop style).

use iced::widget::{Column, Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Font, Length};
use tg_i18n::I18n;
use tg_mtproto::{ChatMessage, DialogItem, MediaAttachment};
use tg_theme::TelegramPalette;

use crate::message::{InfoMediaTab, Message};
use crate::style::{
    card_style, icon_button_style, panel_style, slim_scrollable_style, subtle_chip_button_style,
    to_color,
};
use crate::widgets::{avatar::avatar_widget, icons};

pub fn info_panel_view<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    dialog: &DialogItem,
    messages: &[ChatMessage],
    active_tab: InfoMediaTab,
) -> Element<'a, Message> {
    let header = row![
        text(i18n.t("info.title"))
            .size(15)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Vazirmatn")
            })
            .color(to_color(palette.text_primary)),
        Space::new().width(Length::Fill),
        button(text("✕").size(14).color(to_color(palette.text_secondary)))
            .padding([4, 8])
            .style(icon_button_style(palette, false))
            .on_press(Message::ToggleInfoPanel),
    ]
    .align_y(Alignment::Center)
    .padding([14, 16]);

    let av = avatar_widget(
        dialog.id,
        dialog.avatar_initials.clone(),
        dialog.avatar_path.as_deref(),
        dialog.kind,
        dialog.online,
        palette.online_dot,
        palette.sidebar_bg,
        palette.accent,
        74.0,
    );

    let name_row = {
        let mut r = row![
            text(dialog.title.clone())
                .size(17)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(palette.text_primary))
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        if dialog.verified {
            r = r.push(icons::verified(16.0, palette.accent));
        }
        r
    };

    let profile_hero = column![
        av,
        name_row,
        text(dialog.status_text.clone())
            .size(12)
            .color(to_color(if dialog.online {
                palette.accent
            } else {
                palette.text_secondary
            })),
    ]
    .spacing(6)
    .align_x(Alignment::Center)
    .width(Length::Fill)
    .padding([10, 16]);

    // Quick actions row (Mute / Pin / Archive)
    let quick_actions = row![
        button(
            text(if dialog.muted {
                i18n.t("chat.unmute")
            } else {
                i18n.t("chat.mute")
            })
            .size(12)
        )
        .padding([6, 12])
        .style(subtle_chip_button_style(palette, dialog.muted))
        .on_press(Message::ToggleMuteChat(dialog.id)),
        button(text(i18n.t("chat.pin")).size(12))
            .padding([6, 12])
            .style(subtle_chip_button_style(palette, dialog.pinned))
            .on_press(Message::TogglePinChat(dialog.id)),
        button(text(i18n.t("nav.archived")).size(12))
            .padding([6, 12])
            .style(subtle_chip_button_style(palette, dialog.archived))
            .on_press(Message::ToggleArchiveChat(dialog.id)),
    ]
    .spacing(8)
    .padding([4, 16]);

    // Metadata fields (never expose phone numbers when privacy protection is enabled)
    let mut meta_col = Column::new().spacing(10).padding([10, 16]);
    if let Some(u) = &dialog.username {
        meta_col = meta_col.push(info_field(palette, i18n.t("info.username"), &format!("@{u}")));
    }
    if let Some(bio) = &dialog.bio {
        meta_col = meta_col.push(info_field(palette, i18n.t("info.bio"), bio));
    }

    // Shared media tabs
    let tabs = row![
        tab_chip(palette, i18n.t("info.media"), InfoMediaTab::Media, active_tab),
        tab_chip(palette, i18n.t("info.files"), InfoMediaTab::Files, active_tab),
        tab_chip(palette, i18n.t("info.links"), InfoMediaTab::Links, active_tab),
        tab_chip(palette, i18n.t("info.voice"), InfoMediaTab::Voice, active_tab),
    ]
    .spacing(6)
    .padding([8, 14]);

    // Filter shared items
    let mut shared_col = Column::new().spacing(8).padding([8, 16]);
    let mut count = 0usize;
    for m in messages.iter().rev() {
        let matched: Option<String> = match active_tab {
            InfoMediaTab::Media => match &m.media {
                Some(MediaAttachment::Photo { caption_hint, .. }) => {
                    Some(format!("🖼 {caption_hint}"))
                }
                Some(MediaAttachment::Animation { file_name, .. }) => {
                    Some(format!("🎞 GIF • {file_name}"))
                }
                Some(MediaAttachment::Sticker {
                    emoji, pack_name, ..
                }) => Some(format!("{emoji} {pack_name}")),
                _ => None,
            },
            InfoMediaTab::Files => match &m.media {
                Some(MediaAttachment::Document {
                    file_name,
                    size_label,
                    ..
                }) => Some(format!("📄 {file_name} ({size_label})")),
                _ => None,
            },
            InfoMediaTab::Links => {
                if m.text.contains("http://") || m.text.contains("https://") || m.text.contains("t.me/") {
                    Some(format!("🔗 {}", m.text))
                } else {
                    None
                }
            }
            InfoMediaTab::Voice => match &m.media {
                Some(MediaAttachment::VoiceNote { duration_secs, .. }) => {
                    Some(format!("🎙 Voice Note • 0:{duration_secs:02}"))
                }
                _ => None,
            },
        };
        if let Some(desc) = matched {
            count += 1;
            let bg = palette.input_bg;
            let border = palette.border;
            shared_col = shared_col.push(
                container(
                    text(desc)
                        .size(12)
                        .color(to_color(palette.text_primary)),
                )
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |_| card_style(bg, border, 8.0)),
            );
        }
    }

    if count == 0 {
        shared_col = shared_col.push(
            text(i18n.t("info.shared_empty"))
                .size(12)
                .color(to_color(palette.text_muted)),
        );
    }

    let body = column![header, profile_hero, quick_actions, meta_col, tabs, shared_col].spacing(4);

    let bg = palette.sidebar_bg;
    let border = palette.border;
    container(
        scrollable(body)
            .height(Length::Fill)
            .style(slim_scrollable_style(palette)),
    )
    .width(Length::Fixed(300.0))
    .height(Length::Fill)
    .style(move |_| panel_style(bg, Some(border)))
    .into()
}

fn info_field<'a>(palette: &TelegramPalette, label: &str, value: &str) -> Element<'a, Message> {
    let val_rtl = tg_i18n::is_text_rtl(value);
    let display = if val_rtl {
        format!("\u{200F}{value}")
    } else {
        value.to_string()
    };
    column![
        container(
            text(display)
                .size(13)
                .color(to_color(palette.text_primary)),
        )
        .width(Length::Fill)
        .align_x(if val_rtl {
            iced::alignment::Horizontal::Right
        } else {
            iced::alignment::Horizontal::Left
        }),
        text(label.to_string())
            .size(11)
            .color(to_color(palette.text_secondary)),
    ]
    .spacing(2)
    .into()
}

fn tab_chip<'a>(
    palette: &TelegramPalette,
    label: &str,
    tab: InfoMediaTab,
    active: InfoMediaTab,
) -> Element<'a, Message> {
    button(text(label.to_string()).size(11))
        .padding([4, 9])
        .style(subtle_chip_button_style(palette, tab == active))
        .on_press(Message::SelectInfoMediaTab(tab))
        .into()
}

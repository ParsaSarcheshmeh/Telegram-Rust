//! Authentic Telegram Desktop Right-Click Context Menus:
//! - Crisp uniform Telegram SVG vector icons (zero mismatched unicode glyphs!)
//! - Full-color emoji Quick-Reaction strip using Noto Color Emoji
//! - Message Context Menu: Quick Reactions + Reply, Copy, Pin/Unpin, Forward, Edit, Save Media, Delete
//! - Chat / Channel Context Menu: Pin/Unpin to Top, Mark Read/Unread, Mute/Unmute, Archive/Unarchive, View Info

use iced::widget::{
    Column, Row, Space, Stack, button, column, container, mouse_area, row, text,
};
use iced::{Alignment, Element, Length, Padding, Point, Size};
use tg_i18n::I18n;
use tg_mtproto::{ChatMessage, DialogItem, MediaAttachment};
use tg_theme::TelegramPalette;

use crate::message::Message;
use crate::style::{icon_button_style, modal_card_style, pill_badge_style, to_color};
use crate::widgets::icons;

const QUICK_REACTIONS: &[&str] = &["👍", "❤️", "🔥", "🥰", "👏", "😁", "🤔", "🤯", "🎉"];

pub fn message_context_menu<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    msg: &ChatMessage,
    anchor: Point,
    window_size: Size,
) -> Element<'a, Message> {
    let menu_w = 248.0_f32;
    let menu_h = if msg.outgoing { 320.0_f32 } else { 285.0_f32 };
    let (left, top) = clamp_menu_pos(anchor, menu_w, menu_h, window_size);

    // 1. Floating Telegram Quick-Reaction Emoji Pill right above the menu card (100% full-color!)
    let mut rx_row = Row::new().spacing(2).align_y(Alignment::Center);
    for &emoji in QUICK_REACTIONS {
        rx_row = rx_row.push(
            button(text(emoji).font(icons::emoji_font()).size(17))
                .padding([4, 5])
                .style(icon_button_style(palette, false))
                .on_press(Message::ToggleReaction(msg.id, emoji.to_string())),
        );
    }
    let rx_bar = container(rx_row).padding([4, 8]).style({
        let p = palette.clone();
        move |_| modal_card_style(&p)
    });

    // 2. Action items card with crisp Telegram SVG icons
    let icon_col = palette.text_secondary;
    let mut items = Column::new().spacing(2).padding([6, 6]);

    items = items.push(menu_row(
        palette,
        icons::reply(16.0, icon_col).into(),
        i18n.t("ctx.reply"),
        palette.text_primary,
        Message::StartReply(msg.id),
    ));

    if !msg.text.is_empty() {
        items = items.push(menu_row(
            palette,
            icons::copy(16.0, icon_col).into(),
            i18n.t("ctx.copy"),
            palette.text_primary,
            Message::CopyMessageText(msg.id),
        ));
    }

    if msg.pinned {
        items = items.push(menu_row(
            palette,
            icons::pin(16.0, icon_col).into(),
            i18n.t("ctx.unpin"),
            palette.text_primary,
            Message::UnpinMessage(msg.id),
        ));
    } else {
        items = items.push(menu_row(
            palette,
            icons::pin(16.0, icon_col).into(),
            i18n.t("ctx.pin"),
            palette.text_primary,
            Message::PinMessage(msg.id),
        ));
    }

    items = items.push(menu_row(
        palette,
        icons::forward(16.0, icon_col).into(),
        i18n.t("ctx.forward"),
        palette.text_primary,
        Message::OpenForwardModal(msg.id),
    ));

    if msg.outgoing {
        items = items.push(menu_row(
            palette,
            icons::edit(16.0, icon_col).into(),
            i18n.t("ctx.edit"),
            palette.text_primary,
            Message::StartEdit(msg.id),
        ));
    }

    if let Some(MediaAttachment::Document { file_name, .. }) = &msg.media {
        items = items.push(menu_row(
            palette,
            icons::download(16.0, icon_col).into(),
            i18n.t("ctx.save_media"),
            palette.text_primary,
            Message::DownloadDocument(msg.id, file_name.clone()),
        ));
    }

    let div_col = palette.border;
    items = items.push(
        container(Space::new().width(Length::Fill).height(1))
            .padding([3, 6])
            .style(move |_| pill_badge_style(div_col, 0.0)),
    );

    items = items.push(menu_row(
        palette,
        icons::trash(16.0, palette.danger).into(),
        i18n.t("ctx.delete"),
        palette.danger,
        Message::DeleteMessage(msg.id),
    ));

    let menu_card = container(items).width(Length::Fixed(menu_w)).style({
        let p = palette.clone();
        move |_| modal_card_style(&p)
    });

    let popup = column![rx_bar, menu_card].spacing(6);

    overlay_positioned(popup.into(), left, top)
}

pub fn chat_context_menu<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    dialog: &DialogItem,
    anchor: Point,
    window_size: Size,
) -> Element<'a, Message> {
    let menu_w = 232.0_f32;
    let menu_h = 228.0_f32;
    let (left, top) = clamp_menu_pos(anchor, menu_w, menu_h, window_size);

    let icon_col = palette.text_secondary;
    let mut items = Column::new().spacing(2).padding([6, 6]);

    items = items.push(menu_row(
        palette,
        icons::pin(16.0, icon_col).into(),
        if dialog.pinned {
            i18n.t("ctx.unpin_chat")
        } else {
            i18n.t("ctx.pin_chat")
        },
        palette.text_primary,
        Message::TogglePinChat(dialog.id),
    ));

    items = items.push(menu_row(
        palette,
        if dialog.unread_count > 0 {
            icons::check_circle(16.0, icon_col).into()
        } else {
            icons::unread_dot(16.0, icon_col).into()
        },
        if dialog.unread_count > 0 {
            i18n.t("ctx.mark_read")
        } else {
            i18n.t("ctx.mark_unread")
        },
        palette.text_primary,
        Message::ToggleMarkUnread(dialog.id),
    ));

    items = items.push(menu_row(
        palette,
        if dialog.muted {
            icons::bell(16.0, icon_col).into()
        } else {
            icons::bell_off(16.0, icon_col).into()
        },
        if dialog.muted {
            i18n.t("ctx.unmute")
        } else {
            i18n.t("ctx.mute")
        },
        palette.text_primary,
        Message::ToggleMuteChat(dialog.id),
    ));

    items = items.push(menu_row(
        palette,
        icons::archive(16.0, icon_col).into(),
        if dialog.archived {
            i18n.t("ctx.unarchive")
        } else {
            i18n.t("ctx.archive")
        },
        palette.text_primary,
        Message::ToggleArchiveChat(dialog.id),
    ));

    let div_col = palette.border;
    items = items.push(
        container(Space::new().width(Length::Fill).height(1))
            .padding([3, 6])
            .style(move |_| pill_badge_style(div_col, 0.0)),
    );

    items = items.push(menu_row(
        palette,
        icons::info_circle(16.0, palette.accent).into(),
        i18n.t("ctx.chat_info"),
        palette.accent,
        Message::InspectChatInfo(dialog.id),
    ));

    let menu_card = container(items).width(Length::Fixed(menu_w)).style({
        let p = palette.clone();
        move |_| modal_card_style(&p)
    });

    overlay_positioned(menu_card.into(), left, top)
}

fn menu_row<'a>(
    palette: &TelegramPalette,
    icon: Element<'a, Message>,
    label: &str,
    fg: tg_theme::Rgba,
    msg: Message,
) -> Element<'a, Message> {
    button(
        row![
            container(icon)
                .width(Length::Fixed(20.0))
                .center_x(Length::Fixed(20.0)),
            text(label.to_string()).size(13).color(to_color(fg)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 10])
    .style(icon_button_style(palette, false))
    .on_press(msg)
    .into()
}

fn clamp_menu_pos(anchor: Point, w: f32, h: f32, win: Size) -> (f32, f32) {
    let max_x = (win.width - w - 16.0).max(12.0);
    let max_y = (win.height - h - 16.0).max(12.0);
    let left = anchor.x.clamp(12.0, max_x);
    let top = anchor.y.clamp(12.0, max_y);
    (left, top)
}

fn overlay_positioned<'a>(
    popup: Element<'a, Message>,
    left: f32,
    top: f32,
) -> Element<'a, Message> {
    let backdrop = mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(Message::CloseContextMenu)
        .on_right_press(Message::CloseContextMenu);

    let positioned = container(popup)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top,
            right: 0.0,
            bottom: 0.0,
            left,
        });

    Stack::new()
        .push(backdrop)
        .push(positioned)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

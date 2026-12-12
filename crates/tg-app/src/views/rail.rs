//! Authentic Telegram Desktop Left Folder Rail (72px) and optional Top Folder Tabs.

use iced::alignment::Horizontal;
use iced::widget::{Column, Row, Space, button, column, container, row, text};
use iced::{Alignment, Element, Length};
use tg_i18n::I18n;
use tg_mtproto::{ChatFolder, DialogItem};
use tg_theme::TelegramPalette;

use crate::message::{Message, SettingsTab};
use crate::style::{pill_badge_style, rail_button_style, subtle_chip_button_style, to_color};
use crate::widgets::icons;

pub fn folder_rail_view<'a>(
    palette: &TelegramPalette,
    i18n: &I18n,
    dialogs: &[DialogItem],
    active_folder: &ChatFolder,
    ghost_mode: bool,
    vault_count: usize,
) -> Element<'a, Message> {
    let mut col = Column::new()
        .spacing(4)
        .align_x(Alignment::Center)
        .width(Length::Fixed(74.0))
        .padding([10, 6]);

    // Hamburger drawer menu button (top-left like Telegram Desktop)
    let menu_btn = button(
        container(icons::menu(21.0, palette.rail_icon))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(56.0))
    .height(Length::Fixed(44.0))
    .style(rail_button_style(palette, false))
    .on_press(Message::ToggleDrawer);

    col = col.push(menu_btn).push(Space::new().height(6));

    // Built-in Telegram Desktop folders
    for folder in ChatFolder::BUILTIN {
        let active = active_folder == folder;
        let icon_color = if active {
            palette.accent
        } else {
            palette.rail_icon
        };
        let unread_chats: u32 = dialogs
            .iter()
            .filter(|d| folder.matches(d) && d.unread_count > 0)
            .map(|d| d.unread_count)
            .sum();

        let svg_icon = match folder {
            ChatFolder::All => icons::chats_all(20.0, icon_color),
            ChatFolder::Personal => icons::user(20.0, icon_color),
            ChatFolder::Groups => icons::users(20.0, icon_color),
            ChatFolder::Channels => icons::megaphone(20.0, icon_color),
            ChatFolder::Bots => icons::bot(20.0, icon_color),
            ChatFolder::Unread => icons::unread_dot(20.0, icon_color),
            ChatFolder::Archived => icons::archive(20.0, icon_color),
            ChatFolder::Custom(_) => icons::chats_all(20.0, icon_color),
        };

        let label = i18n.t(folder.i18n_key()).to_string();

        let top_row: Element<'a, Message> = if unread_chats > 0 && !matches!(folder, ChatFolder::Archived) {
            let badge = container(
                text(i18n.fmt_number(unread_chats))
                    .size(9)
                    .color(to_color(palette.badge_text)),
            )
            .padding([1, 5])
            .style({
                let bg = palette.badge_unread_bg;
                move |_| pill_badge_style(bg, 8.0)
            });
            row![svg_icon, badge]
                .spacing(2)
                .align_y(Alignment::Start)
                .into()
        } else {
            svg_icon.into()
        };

        let content = column![
            top_row,
            text(label)
                .size(10)
                .align_x(Horizontal::Center)
                .color(to_color(icon_color)),
        ]
        .spacing(3)
        .align_x(Alignment::Center);

        let btn = button(container(content).center_x(Length::Fill))
            .width(Length::Fixed(62.0))
            .padding([7, 3])
            .style(rail_button_style(palette, active))
            .on_press(Message::SelectFolder(folder.clone()));

        col = col.push(btn);
    }

    col = col.push(Space::new().height(Length::Fill));

    // Bottom quick controls: Ghost Mode, Anti-Delete Vault, Night Mode, Settings
    let ghost_color = if ghost_mode {
        palette.accent
    } else {
        palette.rail_icon
    };
    let ghost_btn = button(
        container(icons::ghost(19.0, ghost_color)).center_x(Length::Fill),
    )
    .width(Length::Fixed(56.0))
    .padding([8, 4])
    .style(rail_button_style(palette, ghost_mode))
    .on_press(Message::ToggleGhostMode(!ghost_mode));

    let vault_btn = button(
        column![
            icons::shield(19.0, if vault_count > 0 { palette.warning } else { palette.rail_icon }),
            text(if vault_count > 0 {
                i18n.fmt_number(vault_count)
            } else {
                String::new()
            })
            .size(9)
            .color(to_color(palette.warning))
        ]
        .align_x(Alignment::Center),
    )
    .width(Length::Fixed(56.0))
    .padding([6, 4])
    .style(rail_button_style(palette, false))
    .on_press(Message::OpenVault);

    let night_btn = button(
        container(icons::moon(19.0, palette.rail_icon)).center_x(Length::Fill),
    )
    .width(Length::Fixed(56.0))
    .padding([8, 4])
    .style(rail_button_style(palette, false))
    .on_press(Message::ToggleQuickNightMode);

    let settings_btn = button(
        container(icons::settings(19.0, palette.rail_icon)).center_x(Length::Fill),
    )
    .width(Length::Fixed(56.0))
    .padding([8, 4])
    .style(rail_button_style(palette, false))
    .on_press(Message::OpenSettings(SettingsTab::Appearance));

    col = col
        .push(ghost_btn)
        .push(vault_btn)
        .push(night_btn)
        .push(settings_btn);

    let bg = palette.rail_bg;
    let border = palette.border;
    container(col)
        .height(Length::Fill)
        .style(move |_| crate::style::panel_style(bg, Some(border)))
        .into()
}

pub fn top_folder_tabs<'a>(
    palette: &TelegramPalette,
    i18n: &I18n,
    active_folder: &ChatFolder,
) -> Element<'a, Message> {
    let mut r = Row::new().spacing(6).padding([4, 10]);
    for folder in [
        ChatFolder::All,
        ChatFolder::Personal,
        ChatFolder::Groups,
        ChatFolder::Channels,
        ChatFolder::Unread,
    ] {
        let active = *active_folder == folder;
        let label = i18n.t(folder.i18n_key()).to_string();
        let chip = button(text(label).size(11))
            .padding([5, 10])
            .style(subtle_chip_button_style(palette, active))
            .on_press(Message::SelectFolder(folder));
        r = r.push(chip);
    }
    container(r).width(Length::Fill).into()
}

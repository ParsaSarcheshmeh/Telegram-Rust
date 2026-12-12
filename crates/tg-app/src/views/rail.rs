//! Authentic Telegram Desktop Left Folder Rail (76px) and optional Top Folder Tabs.
//! Uses stacked top-right badge positioning so every folder icon stays dead-center.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{Column, Row, Space, Stack, button, column, container, text};
use iced::{Alignment, Element, Font, Length};
use tg_i18n::I18n;
use tg_mtproto::{ChatFolder, DialogItem};
use tg_theme::TelegramPalette;

use crate::message::{Message, SettingsTab};
use crate::style::{
    panel_style, pill_badge_style, rail_button_style, subtle_chip_button_style, to_color,
};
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
        .width(Length::Fixed(76.0))
        .padding([10, 6]);

    // Hamburger drawer menu button (top-left like Telegram Desktop)
    let menu_btn = button(
        container(icons::menu(21.0, palette.rail_icon))
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(58.0))
    .height(Length::Fixed(42.0))
    .style(rail_button_style(palette, false))
    .on_press(Message::ToggleDrawer);

    col = col.push(menu_btn).push(Space::new().height(4));

    // Built-in Telegram Desktop folders with centered icon + floating top-right unread pill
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

        let centered_icon = container(svg_icon)
            .width(Length::Fixed(52.0))
            .height(Length::Fixed(26.0))
            .center_x(Length::Fixed(52.0))
            .center_y(Length::Fixed(26.0));

        let icon_slot: Element<'a, Message> =
            if unread_chats > 0 && !matches!(folder, ChatFolder::Archived) {
                let badge_bg = if active {
                    palette.accent
                } else {
                    palette.badge_unread_bg
                };
                let badge = container(
                    text(i18n.fmt_number(unread_chats))
                        .size(9.5)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(palette.badge_text)),
                )
                .padding([1, 5])
                .style(move |_| pill_badge_style(badge_bg, 8.0));

                let badge_layer = container(badge)
                    .width(Length::Fixed(52.0))
                    .height(Length::Fixed(26.0))
                    .align_x(Horizontal::Right)
                    .align_y(Vertical::Top);

                Stack::new()
                    .push(centered_icon)
                    .push(badge_layer)
                    .width(Length::Fixed(52.0))
                    .height(Length::Fixed(26.0))
                    .into()
            } else {
                centered_icon.into()
            };

        let label = i18n.t(folder.i18n_key()).to_string();

        let label_slot = container(
            text(label)
                .size(10)
                .wrapping(text::Wrapping::None)
                .color(to_color(icon_color)),
        )
        .width(Length::Fill)
        .center_x(Length::Fill)
        .clip(true);

        let content = column![icon_slot, label_slot]
            .spacing(2)
            .align_x(Alignment::Center)
            .width(Length::Fill);

        let btn = button(container(content).width(Length::Fill).center_x(Length::Fill))
            .width(Length::Fixed(64.0))
            .padding([6, 2])
            .style(rail_button_style(palette, active))
            .on_press(Message::SelectFolder(folder.clone()));

        col = col.push(btn);
    }

    col = col.push(Space::new().height(Length::Fill));

    // Bottom quick controls — all strictly centered inside 58x38 buttons
    let ghost_color = if ghost_mode {
        palette.accent
    } else {
        palette.rail_icon
    };
    let ghost_btn = rail_bottom_icon_btn(
        palette,
        icons::ghost(19.0, ghost_color).into(),
        ghost_mode,
        Message::ToggleGhostMode(!ghost_mode),
    );

    let vault_icon: Element<'a, Message> = if vault_count > 0 {
        let shield_centered = container(icons::shield(19.0, palette.warning))
            .width(Length::Fixed(46.0))
            .height(Length::Fixed(26.0))
            .center_x(Length::Fixed(46.0))
            .center_y(Length::Fixed(26.0));
        let badge = container(
            text(i18n.fmt_number(vault_count))
                .size(9)
                .color(to_color(palette.badge_text)),
        )
        .padding([1, 4])
        .style({
            let w = palette.warning;
            move |_| pill_badge_style(w, 7.0)
        });
        Stack::new()
            .push(shield_centered)
            .push(
                container(badge)
                    .width(Length::Fixed(46.0))
                    .height(Length::Fixed(26.0))
                    .align_x(Horizontal::Right)
                    .align_y(Vertical::Top),
            )
            .into()
    } else {
        icons::shield(19.0, palette.rail_icon).into()
    };
    let vault_btn = rail_bottom_icon_btn(palette, vault_icon, false, Message::OpenVault);

    let night_btn = rail_bottom_icon_btn(
        palette,
        icons::moon(19.0, palette.rail_icon).into(),
        false,
        Message::ToggleQuickNightMode,
    );

    let settings_btn = rail_bottom_icon_btn(
        palette,
        icons::settings(19.0, palette.rail_icon).into(),
        false,
        Message::OpenSettings(SettingsTab::Appearance),
    );

    col = col
        .push(ghost_btn)
        .push(vault_btn)
        .push(night_btn)
        .push(settings_btn);

    let bg = palette.rail_bg;
    let border = palette.border;
    container(col)
        .height(Length::Fill)
        .style(move |_| panel_style(bg, Some(border)))
        .into()
}

fn rail_bottom_icon_btn<'a>(
    palette: &TelegramPalette,
    icon: Element<'a, Message>,
    active: bool,
    on_press: Message,
) -> Element<'a, Message> {
    button(
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(58.0))
    .height(Length::Fixed(38.0))
    .style(rail_button_style(palette, active))
    .on_press(on_press)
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

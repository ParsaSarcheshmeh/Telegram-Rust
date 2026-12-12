//! Authentic Telegram Desktop Chat List Sidebar with search, live status,
//! pinned chats, circular avatars, checkmarks, drafts, unread pills, and RTL support.

use std::collections::HashMap;

use iced::widget::{Column, Space, button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Font, Length};
use tg_i18n::I18n;
use tg_mtproto::{AuthStage, ChatFolder, DialogItem};
use tg_theme::{FolderLayout, TelegramPalette};

use crate::message::{Message, SettingsTab};
use crate::style::{
    chat_row_button_style, icon_button_style, panel_style, pill_badge_style,
    slim_scrollable_style, telegram_input_style, to_color,
};
use crate::views::rail::top_folder_tabs;
use crate::widgets::{avatar::avatar_widget, icons};

#[allow(clippy::too_many_arguments)]
pub fn sidebar_view<'a>(
    palette: &TelegramPalette,
    i18n: &I18n,
    dialogs: &[DialogItem],
    drafts: &HashMap<i64, String>,
    active_folder: &ChatFolder,
    folder_layout: FolderLayout,
    selected_chat_id: Option<i64>,
    search_query: &str,
    auth_stage: &AuthStage,
    sidebar_width: f32,
    show_avatars: bool,
) -> Element<'a, Message> {
    let rtl = i18n.is_rtl();

    // Top search bar row
    let search_box = text_input(i18n.t("search.placeholder"), search_query)
        .on_input(Message::SearchChanged)
        .padding([9, 14])
        .size(13)
        .style(telegram_input_style(palette, 20.0));

    let header_row = if folder_layout == FolderLayout::TopTabs {
        let menu_btn = button(icons::menu(19.0, palette.text_secondary))
            .padding(8)
            .style(icon_button_style(palette, false))
            .on_press(Message::ToggleDrawer);
        if rtl {
            row![search_box, menu_btn]
        } else {
            row![menu_btn, search_box]
        }
        .spacing(8)
        .align_y(Alignment::Center)
    } else {
        row![search_box].align_y(Alignment::Center)
    };

    // Subtle live MTProto / Demo connection strip
    let (conn_label, conn_dot) = match auth_stage {
        AuthStage::Demo => ("Demo Sandbox • Click to connect MTProto 2.0", palette.warning),
        AuthStage::Authorized(acc) => (
            if acc.username.is_some() {
                "MTProto 2.0 Connected"
            } else {
                "MTProto 2.0 Live"
            },
            palette.success,
        ),
        AuthStage::Connecting => ("Connecting to Telegram DC...", palette.accent),
        _ => ("Not Connected • Open Account Login", palette.text_muted),
    };

    let status_pill = button(
        row![
            container(Space::new().width(7).height(7)).style(move |_| pill_badge_style(conn_dot, 4.0)),
            text(conn_label)
                .size(11)
                .color(to_color(palette.text_secondary)),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([5, 10])
    .style(icon_button_style(palette, false))
    .on_press(Message::OpenSettings(SettingsTab::Account));

    // Filter + sort dialogs (pinned first, then newest timestamp)
    let q = search_query.trim().to_lowercase();
    let mut visible: Vec<&DialogItem> = dialogs
        .iter()
        .filter(|d| {
            let folder_ok = if q.is_empty() {
                active_folder.matches(d)
            } else {
                true
            };
            let search_ok = q.is_empty()
                || d.title.to_lowercase().contains(&q)
                || d.last_message_preview.to_lowercase().contains(&q)
                || d.username
                    .as_deref()
                    .map(|u| u.to_lowercase().contains(&q))
                    .unwrap_or(false);
            folder_ok && search_ok
        })
        .collect();
    visible.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.last_message_time.cmp(&a.last_message_time))
    });

    let mut list_col = Column::new().spacing(2).padding([4, 8]);

    for dialog in visible {
        let selected = selected_chat_id == Some(dialog.id);
        let title_color = if selected {
            palette.sidebar_active_text
        } else {
            palette.text_primary
        };
        let sub_color = if selected {
            palette.sidebar_active_text.with_alpha(0.84)
        } else {
            palette.text_secondary
        };

        let time_str = i18n.fmt_time(dialog.last_message_time);
        let ticks = if dialog.last_message_outgoing {
            if dialog.last_message_read {
                "✓✓ "
            } else {
                "✓ "
            }
        } else {
            ""
        };

        let title_elem = {
            let mut r = row![
                text(dialog.title.clone())
                    .size(14)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(title_color))
            ]
            .spacing(4)
            .align_y(Alignment::Center);
            if dialog.verified {
                r = r.push(icons::verified(
                    14.0,
                    if selected {
                        palette.sidebar_active_text
                    } else {
                        palette.accent
                    },
                ));
            }
            r
        };

        let meta_time = text(format!("{ticks}{time_str}"))
            .size(11)
            .color(to_color(if selected {
                palette.sidebar_active_text.with_alpha(0.85)
            } else if dialog.last_message_outgoing && dialog.last_message_read {
                palette.read_tick
            } else {
                palette.text_muted
            }));

        let top_line = if rtl {
            row![meta_time, Space::new().width(Length::Fill), title_elem]
        } else {
            row![title_elem, Space::new().width(Length::Fill), meta_time]
        }
        .align_y(Alignment::Center);

        // Preview line (Draft takes priority like Telegram Desktop!)
        let preview_widget: Element<'a, Message> = if let Some(draft) = drafts.get(&dialog.id) {
            row![
                text(format!("{} ", i18n.t("chat.draft")))
                    .size(12)
                    .color(to_color(if selected {
                        palette.sidebar_active_text
                    } else {
                        palette.danger
                    })),
                text(truncate_preview(draft, 28))
                    .size(12)
                    .color(to_color(sub_color)),
            ]
            .into()
        } else if let Some(sender) = &dialog.last_message_sender {
            row![
                text(format!("{sender}: "))
                    .size(12)
                    .color(to_color(if selected {
                        palette.sidebar_active_text
                    } else {
                        palette.accent
                    })),
                text(truncate_preview(&dialog.last_message_preview, 26))
                    .size(12)
                    .color(to_color(sub_color)),
            ]
            .into()
        } else {
            text(truncate_preview(&dialog.last_message_preview, 34))
                .size(12)
                .color(to_color(sub_color))
                .into()
        };

        let badge_widget: Element<'a, Message> = if dialog.unread_count > 0 {
            let bg = if selected {
                palette.sidebar_active_text
            } else if dialog.muted {
                palette.badge_muted_bg
            } else {
                palette.badge_unread_bg
            };
            let fg = if selected {
                palette.sidebar_active
            } else {
                palette.badge_text
            };
            container(
                text(i18n.fmt_number(dialog.unread_count))
                    .size(11)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(fg)),
            )
            .padding([2, 7])
            .style(move |_| pill_badge_style(bg, 10.0))
            .into()
        } else if dialog.pinned {
            icons::pin(
                13.0,
                if selected {
                    palette.sidebar_active_text.with_alpha(0.85)
                } else {
                    palette.text_muted
                },
            )
            .into()
        } else {
            Space::new().width(0).into()
        };

        let bottom_line = if rtl {
            row![badge_widget, Space::new().width(Length::Fill), preview_widget]
        } else {
            row![preview_widget, Space::new().width(Length::Fill), badge_widget]
        }
        .align_y(Alignment::Center);

        let text_col = column![top_line, bottom_line]
            .spacing(4)
            .width(Length::Fill);

        let row_body = if show_avatars {
            let av = avatar_widget(
                dialog.id,
                dialog.avatar_initials.clone(),
                dialog.kind,
                dialog.online,
                palette.online_dot,
                if selected {
                    palette.sidebar_active
                } else {
                    palette.sidebar_bg
                },
                palette.accent,
                46.0,
            );
            if rtl {
                row![text_col, av]
            } else {
                row![av, text_col]
            }
            .spacing(11)
            .align_y(Alignment::Center)
        } else {
            row![text_col].align_y(Alignment::Center)
        };

        let chat_btn = button(row_body)
            .width(Length::Fill)
            .padding([8, 10])
            .style(chat_row_button_style(palette, selected))
            .on_press(Message::SelectChat(dialog.id));

        list_col = list_col.push(chat_btn);
    }

    let mut sidebar_col = Column::new()
        .push(container(header_row).padding([10, 12]))
        .push(container(status_pill).padding([0, 8]));

    if folder_layout == FolderLayout::TopTabs {
        sidebar_col = sidebar_col.push(top_folder_tabs(palette, i18n, active_folder));
    }

    sidebar_col = sidebar_col.push(
        scrollable(list_col)
            .height(Length::Fill)
            .style(slim_scrollable_style(palette)),
    );

    let bg = palette.sidebar_bg;
    let border = palette.border;
    container(sidebar_col)
        .width(Length::Fixed(sidebar_width))
        .height(Length::Fill)
        .style(move |_| panel_style(bg, Some(border)))
        .into()
}

fn truncate_preview(s: &str, max_chars: usize) -> String {
    let single_line = s.replace('\n', " ");
    let count = single_line.chars().count();
    if count <= max_chars {
        single_line
    } else {
        let cut: String = single_line.chars().take(max_chars).collect();
        format!("{cut}…")
    }
}

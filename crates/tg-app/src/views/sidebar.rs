//! Authentic Telegram Desktop Chat List Sidebar with non-overlapping single-line rows,
//! circular avatars with Persian/English initials, read ticks, drafts, and RTL mirroring.

use std::collections::HashMap;

use iced::alignment::Horizontal;
use iced::widget::{
    Column, Space, button, column, container, mouse_area, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Font, Length};
use tg_i18n::{I18n, is_text_rtl};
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
    i18n: &'a I18n,
    dialogs: &[DialogItem],
    global_results: &[DialogItem],
    dialogs_loading: bool,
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

    // Subtle live MTProto / Demo connection strip (fully localized!)
    let (conn_label, conn_dot, conn_msg) = match auth_stage {
        AuthStage::Demo => (
            i18n.t("auth.mode_demo"),
            palette.warning,
            Message::OpenSignInScreen,
        ),
        AuthStage::Authorized(_) => (
            i18n.t("auth.connected"),
            palette.success,
            Message::RefreshDialogs,
        ),
        AuthStage::Connecting => (
            i18n.t("signin.connecting"),
            palette.accent,
            Message::OpenSettings(SettingsTab::Account),
        ),
        _ => (
            i18n.t("signin.welcome"),
            palette.accent,
            Message::OpenSignInScreen,
        ),
    };

    let status_pill = button(
        row![
            container(Space::new().width(7).height(7))
                .style(move |_| pill_badge_style(conn_dot, 4.0)),
            container(
                text(conn_label.to_string())
                    .size(11)
                    .wrapping(text::Wrapping::None)
                    .color(to_color(palette.text_secondary)),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([5, 10])
    .style(icon_button_style(palette, false))
    .on_press(conn_msg);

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

    if dialogs_loading {
        list_col = list_col.push(
            container(
                text(i18n.t("chat.loading_dialogs"))
                    .size(12.5)
                    .color(to_color(palette.accent)),
            )
            .width(Length::Fill)
            .padding([12, 10])
            .center_x(Length::Fill),
        );
    }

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
        let tick_color = if selected {
            palette.sidebar_active_text.with_alpha(0.88)
        } else if dialog.last_message_read {
            palette.read_tick
        } else {
            palette.text_muted
        };

        let mut meta_time_row = row![].spacing(3).align_y(Alignment::Center);
        if dialog.last_message_outgoing {
            meta_time_row = meta_time_row.push(
                text(if dialog.last_message_read { "✓✓" } else { "✓" })
                    .size(10.5)
                    .wrapping(text::Wrapping::None)
                    .color(to_color(tick_color)),
            );
        }
        meta_time_row = meta_time_row.push(
            text(time_str)
                .size(11)
                .wrapping(text::Wrapping::None)
                .color(to_color(if selected {
                    palette.sidebar_active_text.with_alpha(0.88)
                } else {
                    palette.text_muted
                })),
        );

        let title_display = truncate_preview(&dialog.title, 20);
        let title_rtl = is_text_rtl(&dialog.title);
        let title_text = text(if title_rtl {
            format!("\u{200F}{title_display}")
        } else {
            title_display
        })
        .size(13.5)
        .wrapping(text::Wrapping::None)
        .font(Font {
            weight: iced::font::Weight::Bold,
            ..Font::with_name("Vazirmatn")
        })
        .color(to_color(title_color));

        let mut title_group = row![title_text].spacing(4).align_y(Alignment::Center);
        if dialog.verified {
            title_group = title_group.push(icons::verified(
                13.5,
                if selected {
                    palette.sidebar_active_text
                } else {
                    palette.accent
                },
            ));
        }

        // Clipped fill container ensures title NEVER collides with timestamp
        let title_slot = container(title_group)
            .width(Length::Fill)
            .align_x(if rtl {
                Horizontal::Right
            } else {
                Horizontal::Left
            })
            .clip(true);

        let top_line = if rtl {
            row![meta_time_row, title_slot]
        } else {
            row![title_slot, meta_time_row]
        }
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center);

        // Preview line (Draft takes priority like Telegram Desktop!)
        let preview_widget: Element<'a, Message> = if let Some(draft) = drafts.get(&dialog.id) {
            row![
                text(format!("{} ", i18n.t("chat.draft")))
                    .size(12)
                    .wrapping(text::Wrapping::None)
                    .color(to_color(if selected {
                        palette.sidebar_active_text
                    } else {
                        palette.danger
                    })),
                text(truncate_preview(draft, 22))
                    .size(12)
                    .wrapping(text::Wrapping::None)
                    .color(to_color(sub_color)),
            ]
            .align_y(Alignment::Center)
            .into()
        } else if let Some(sender) = &dialog.last_message_sender {
            let preview_str = truncate_preview(&dialog.last_message_preview, 20);
            row![
                text(format!("{sender}: "))
                    .size(12)
                    .wrapping(text::Wrapping::None)
                    .color(to_color(if selected {
                        palette.sidebar_active_text
                    } else {
                        palette.accent
                    })),
                text(preview_str)
                    .size(12)
                    .wrapping(text::Wrapping::None)
                    .color(to_color(sub_color)),
            ]
            .align_y(Alignment::Center)
            .into()
        } else {
            let p_str = truncate_preview(&dialog.last_message_preview, 26);
            text(if is_text_rtl(&p_str) {
                format!("\u{200F}{p_str}")
            } else {
                p_str
            })
            .size(12)
            .wrapping(text::Wrapping::None)
            .color(to_color(sub_color))
            .into()
        };

        let preview_slot = container(preview_widget)
            .width(Length::Fill)
            .align_x(if rtl {
                Horizontal::Right
            } else {
                Horizontal::Left
            })
            .clip(true);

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
                    .wrapping(text::Wrapping::None)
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
            row![badge_widget, preview_slot]
        } else {
            row![preview_slot, badge_widget]
        }
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center);

        let text_col = column![top_line, bottom_line]
            .spacing(4)
            .width(Length::Fill);

        let row_body = if show_avatars {
            let av = avatar_widget(
                dialog.id,
                dialog.avatar_initials.clone(),
                dialog.avatar_path.as_deref(),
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
            .width(Length::Fill)
            .align_y(Alignment::Center)
        } else {
            row![text_col].width(Length::Fill).align_y(Alignment::Center)
        };

        let chat_btn = mouse_area(
            button(row_body)
                .width(Length::Fill)
                .padding([8, 10])
                .style(chat_row_button_style(palette, selected))
                .on_press(Message::SelectChat(dialog.id)),
        )
        .on_right_press(Message::OpenChatContextMenu(dialog.id));

        list_col = list_col.push(chat_btn);
    }

    // Global Telegram Search Results (live MTProto `contacts.search`)
    if !q.is_empty() && !global_results.is_empty() {
        list_col = list_col.push(
            container(
                text(i18n.t("chat.global_results"))
                    .size(11.5)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(palette.accent)),
            )
            .padding([10, 10]),
        );
        for peer in global_results {
            if dialogs.iter().any(|d| d.id == peer.id) {
                continue;
            }
            let av = avatar_widget(
                peer.id,
                peer.avatar_initials.clone(),
                peer.avatar_path.as_deref(),
                peer.kind,
                peer.online,
                palette.online_dot,
                palette.sidebar_bg,
                palette.accent,
                40.0,
            );
            let meta = column![
                text(peer.title.clone())
                    .size(13)
                    .wrapping(text::Wrapping::None)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(palette.text_primary)),
                text(peer.last_message_preview.clone())
                    .size(11.5)
                    .wrapping(text::Wrapping::None)
                    .color(to_color(palette.text_secondary)),
            ]
            .spacing(2)
            .width(Length::Fill);

            list_col = list_col.push(
                button(row![av, meta].spacing(10).align_y(Alignment::Center))
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(chat_row_button_style(palette, false))
                    .on_press(Message::SelectGlobalPeer(peer.id)),
            );
        }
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

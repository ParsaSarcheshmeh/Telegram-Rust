//! Telegram Desktop Modals & Overlays:
//! - Hamburger Navigation Drawer
//! - Anti-Delete Vault Viewer
//! - Full 6-Tab Settings Modal (Account & Live MTProto + QR Login, Chat Customization,
//!   Language & Jalali/RTL, Privacy & Power, Advanced & Proxy + Live RAM Telemetry, Raw TL API)

use iced::widget::{
    Column, Row, Space, button, checkbox, column, container, image, mouse_area, qr_code, row,
    scrollable, slider, text, text_input,
};
use iced::{Alignment, ContentFit, Element, Font, Length};
use tg_i18n::{I18n, Language};
use tg_mtproto::{AccountProfile, AuthStage, ChatKind, DialogItem, TL_LAYER};
use tg_storage::{AppSettings, ProxyKind, VaultEntry};
use tg_theme::{
    ACCENT_PRESETS, FolderLayout, MessageDensity, TelegramPalette, ThemePreset, WallpaperStyle,
};

use crate::message::{Message, SettingsTab};
use crate::style::{
    accent_button_style, card_style, icon_button_style, modal_card_style, panel_style,
    pill_badge_style, slim_scrollable_style, subtle_chip_button_style, telegram_input_style,
    to_color,
};
use crate::widgets::{avatar::avatar_widget, icons};

pub fn navigation_drawer<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    me: &AccountProfile,
    ghost_mode: bool,
    vault_count: usize,
) -> Element<'a, Message> {
    let header_bg = palette.accent.mix(palette.sidebar_bg, 0.35);
    let av = avatar_widget(
        me.id,
        tg_mtproto::DialogItem::initials_from_title(&me.display_name),
        None,
        ChatKind::Private,
        true,
        palette.online_dot,
        header_bg,
        palette.accent,
        54.0,
    );

    let hero = container(
        column![
            row![
                av,
                Space::new().width(Length::Fill),
                button(text("✕").size(15).color(to_color(tg_theme::Rgba::rgb(255, 255, 255))))
                    .padding([4, 8])
                    .style(icon_button_style(palette, false))
                    .on_press(Message::ToggleDrawer),
            ]
            .align_y(Alignment::Start),
            text(me.display_name.clone())
                .size(16)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::with_name("Vazirmatn")
                })
                .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
            text(
                me.username
                    .as_deref()
                    .map(|u| format!("@{u}"))
                    .unwrap_or_else(|| "Private Account".into()),
            )
            .size(12)
            .color(to_color(tg_theme::Rgba::rgba(255, 255, 255, 210))),
        ]
        .spacing(6),
    )
    .width(Length::Fill)
    .padding([18, 16])
    .style(move |_| panel_style(header_bg, None));

    let items = column![
        drawer_item(palette, "★", i18n.t("nav.saved_messages"), Message::SelectChat(1)),
        drawer_item(palette, "👥", i18n.t("nav.new_group"), Message::CreateNewGroup),
        drawer_item(palette, "📢", i18n.t("nav.new_channel"), Message::CreateNewChannel),
        drawer_item(
            palette,
            "🛡",
            &format!("{} ({})", i18n.t("nav.vault"), i18n.fmt_number(vault_count)),
            Message::OpenVault,
        ),
        drawer_item(
            palette,
            "👻",
            &format!(
                "{}: {}",
                i18n.t("nav.ghost_mode"),
                if ghost_mode { "ON" } else { "OFF" }
            ),
            Message::ToggleGhostMode(!ghost_mode),
        ),
        drawer_item(palette, "🌙", i18n.t("nav.night_mode"), Message::ToggleQuickNightMode),
        drawer_item(
            palette,
            "⚙",
            i18n.t("nav.settings"),
            Message::OpenSettings(SettingsTab::Appearance),
        ),
        drawer_item(
            palette,
            "🌐",
            i18n.t("settings.tab.language"),
            Message::OpenSettings(SettingsTab::Language),
        ),
        drawer_item(
            palette,
            "🔐",
            i18n.t("signin.welcome"),
            Message::OpenSignInScreen,
        ),
    ]
    .spacing(3)
    .padding([10, 10]);

    let footer = container(
        text(format!(
            "Telegram-Rust v{} • MTProto TL Layer {}",
            env!("CARGO_PKG_VERSION"),
            TL_LAYER
        ))
        .size(11)
        .color(to_color(palette.text_muted)),
    )
    .padding([12, 16]);

    let drawer_bg = palette.modal_bg;
    let border = palette.border;
    let panel = container(
        column![hero, items, Space::new().height(Length::Fill), footer].height(Length::Fill),
    )
    .width(Length::Fixed(295.0))
    .height(Length::Fill)
    .style(move |_| panel_style(drawer_bg, Some(border)));

    let backdrop = palette.modal_backdrop;
    let dismiss = button(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_theme, _status| iced::widget::button::Style {
            background: Some(iced::Background::Color(to_color(backdrop))),
            ..Default::default()
        })
        .on_press(Message::ToggleDrawer);

    if i18n.is_rtl() {
        row![dismiss, panel]
    } else {
        row![panel, dismiss]
    }
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn drawer_item<'a>(
    palette: &TelegramPalette,
    emoji: &str,
    label: &str,
    msg: Message,
) -> Element<'a, Message> {
    button(
        row![
            text(emoji.to_string()).size(16),
            text(label.to_string())
                .size(13.5)
                .color(to_color(palette.text_primary)),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 12])
    .style(icon_button_style(palette, false))
    .on_press(msg)
    .into()
}

pub fn vault_modal<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    entries: &[VaultEntry],
) -> Element<'a, Message> {
    let header = row![
        icons::shield(20.0, palette.warning),
        text(i18n.t("vault.title"))
            .size(17)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Vazirmatn")
            })
            .color(to_color(palette.text_primary)),
        Space::new().width(Length::Fill),
        button(text(i18n.t("settings.close")).size(12))
            .padding([6, 12])
            .style(subtle_chip_button_style(palette, false))
            .on_press(Message::CloseVault),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let mut list = Column::new().spacing(8);
    if entries.is_empty() {
        list = list.push(
            text(i18n.t("vault.empty"))
                .size(13)
                .color(to_color(palette.text_secondary)),
        );
    } else {
        for e in entries {
            let tag = if e.event_kind == "deleted" {
                i18n.t("vault.deleted_tag")
            } else {
                i18n.t("vault.edited_tag")
            };
            let tag_bg = if e.event_kind == "deleted" {
                palette.danger
            } else {
                palette.warning
            };
            let card_bg = palette.input_bg;
            let border = palette.border;
            list = list.push(
                container(
                    column![
                        row![
                            container(
                                text(tag).size(10).color(to_color(tg_theme::Rgba::rgb(255, 255, 255)))
                            )
                            .padding([2, 7])
                            .style(move |_| pill_badge_style(tag_bg, 6.0)),
                            text(format!("{} • {}", e.chat_title, e.sender_name))
                                .size(12)
                                .font(Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Font::with_name("Vazirmatn")
                                })
                                .color(to_color(palette.text_primary)),
                            Space::new().width(Length::Fill),
                            text(i18n.fmt_time(e.captured_at))
                                .size(11)
                                .color(to_color(palette.text_muted)),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(e.original_text.clone())
                            .size(13)
                            .color(to_color(palette.text_primary)),
                    ]
                    .spacing(6),
                )
                .padding([10, 12])
                .width(Length::Fill)
                .style(move |_| card_style(card_bg, border, 10.0)),
            );
        }
    }

    let modal_p = palette.clone();
    let card = container(
        column![
            header,
            scrollable(list)
                .height(Length::Fixed(420.0))
                .style(slim_scrollable_style(palette)),
        ]
        .spacing(14),
    )
    .width(Length::Fixed(600.0))
    .padding(20)
    .style(move |_| modal_card_style(&modal_p));

    let backdrop = palette.modal_backdrop;
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(move |_| panel_style(backdrop, None))
        .into()
}

#[allow(clippy::too_many_arguments)]
pub fn settings_modal<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    tab: SettingsTab,
    settings: &AppSettings,
    auth_stage: &AuthStage,
    qr_data: Option<&'a qr_code::Data>,
    login_code: &str,
    password_2fa: &str,
    custom_accent_hex: &str,
    proxy_port_str: &str,
    raw_resolve_input: &str,
    raw_api_output: &str,
    rss_mb: f64,
    data_dir_label: &str,
) -> Element<'a, Message> {
    let title_bar = row![
        icons::settings(20.0, palette.accent),
        text(i18n.t("settings.title"))
            .size(18)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Vazirmatn")
            })
            .color(to_color(palette.text_primary)),
        Space::new().width(Length::Fill),
        button(text(i18n.t("settings.close")).size(12))
            .padding([6, 14])
            .style(subtle_chip_button_style(palette, false))
            .on_press(Message::CloseSettings),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let tab_rail = column![
        settings_tab_btn(palette, i18n.t("settings.tab.account"), SettingsTab::Account, tab),
        settings_tab_btn(palette, i18n.t("settings.tab.appearance"), SettingsTab::Appearance, tab),
        settings_tab_btn(palette, i18n.t("settings.tab.language"), SettingsTab::Language, tab),
        settings_tab_btn(palette, i18n.t("settings.tab.privacy"), SettingsTab::Privacy, tab),
        settings_tab_btn(palette, i18n.t("settings.tab.advanced"), SettingsTab::Advanced, tab),
        settings_tab_btn(palette, i18n.t("settings.tab.api"), SettingsTab::RawApi, tab),
    ]
    .spacing(5)
    .width(Length::Fixed(185.0));

    let body: Element<'a, Message> = match tab {
        SettingsTab::Account => account_tab(
            palette,
            i18n,
            settings,
            auth_stage,
            qr_data,
            login_code,
            password_2fa,
        ),
        SettingsTab::Appearance => appearance_tab(palette, i18n, settings, custom_accent_hex),
        SettingsTab::Language => language_tab(palette, i18n, settings),
        SettingsTab::Privacy => privacy_tab(palette, i18n, settings),
        SettingsTab::Advanced => advanced_tab(palette, i18n, settings, proxy_port_str, rss_mb, data_dir_label),
        SettingsTab::RawApi => raw_api_tab(palette, i18n, raw_resolve_input, raw_api_output),
    };

    let content_row = row![
        tab_rail,
        scrollable(container(body).padding([0, 10]).width(Length::Fill))
            .height(Length::Fixed(470.0))
            .width(Length::Fill)
            .style(slim_scrollable_style(palette)),
    ]
    .spacing(16);

    let modal_p = palette.clone();
    let card = container(column![title_bar, content_row].spacing(16))
        .width(Length::Fixed(820.0))
        .padding(22)
        .style(move |_| modal_card_style(&modal_p));

    let backdrop = palette.modal_backdrop;
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(move |_| panel_style(backdrop, None))
        .into()
}

fn settings_tab_btn<'a>(
    palette: &TelegramPalette,
    label: &str,
    tab: SettingsTab,
    active: SettingsTab,
) -> Element<'a, Message> {
    button(text(label.to_string()).size(13))
        .width(Length::Fill)
        .padding([10, 12])
        .style(subtle_chip_button_style(palette, tab == active))
        .on_press(Message::OpenSettings(tab))
        .into()
}

fn section_title<'a>(palette: &TelegramPalette, title: &str) -> Element<'a, Message> {
    text(title.to_string())
        .size(14)
        .font(Font {
            weight: iced::font::Weight::Bold,
            ..Font::with_name("Vazirmatn")
        })
        .color(to_color(palette.accent))
        .into()
}

fn account_tab<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    settings: &AppSettings,
    auth_stage: &AuthStage,
    qr_data: Option<&'a qr_code::Data>,
    login_code: &str,
    password_2fa: &str,
) -> Element<'a, Message> {
    let status_text = match auth_stage {
        AuthStage::SignIn => i18n.t("signin.welcome").to_string(),
        AuthStage::Demo => i18n.t("auth.mode_demo").to_string(),
        AuthStage::Connecting => i18n.t("signin.connecting").to_string(),
        AuthStage::AwaitingPhone => "Connected! Enter phone number or start QR Login.".into(),
        AuthStage::AwaitingCode { .. } => "Verification code sent to your Telegram app".into(),
        AuthStage::Awaiting2FA { hint } => format!("2FA Password required (hint: {hint})"),
        AuthStage::AwaitingQr { .. } => i18n.t("auth.qr_hint").to_string(),
        AuthStage::Authorized(acc) => format!(
            "{} — {} (DC {}, TL Layer {})",
            i18n.t("auth.connected"),
            acc.display_name,
            acc.dc_id,
            acc.tl_layer
        ),
    };

    let mut col = Column::new()
        .spacing(12)
        .push(section_title(palette, i18n.t("auth.title")))
        .push(
            text(status_text)
                .size(13)
                .color(to_color(palette.text_primary)),
        );

    if let Some(qr) = qr_data {
        let qr_widget = container(qr_code(qr).cell_size(5))
            .padding(14)
            .style(|_| pill_badge_style(tg_theme::Rgba::rgb(255, 255, 255), 12.0));
        col = col.push(
            column![
                qr_widget,
                text(i18n.t("auth.qr_hint"))
                    .size(12)
                    .color(to_color(palette.text_secondary)),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        );
    }

    col = col
        .push(text(i18n.t("auth.api_id")).size(12).color(to_color(palette.text_secondary)))
        .push(
            text_input("e.g. 12345678", &settings.api_id)
                .on_input(Message::ApiIdChanged)
                .padding([8, 12])
                .style(telegram_input_style(palette, 10.0)),
        )
        .push(text(i18n.t("auth.api_hash")).size(12).color(to_color(palette.text_secondary)))
        .push(
            text_input("32-character hex API hash", &settings.api_hash)
                .secure(true)
                .on_input(Message::ApiHashChanged)
                .padding([8, 12])
                .style(telegram_input_style(palette, 10.0)),
        )
        .push(text(i18n.t("auth.phone")).size(12).color(to_color(palette.text_secondary)))
        .push(
            text_input(i18n.t("signin.phone_local"), &settings.last_phone)
                .on_input(Message::PhoneChanged)
                .padding([8, 12])
                .style(telegram_input_style(palette, 10.0)),
        )
        .push(
            row![
                button(text(i18n.t("auth.connect")).size(13))
                    .padding([9, 14])
                    .style(accent_button_style(palette))
                    .on_press(Message::ConnectLiveMtProto),
                button(text(i18n.t("auth.qr_login")).size(13))
                    .padding([9, 14])
                    .style(subtle_chip_button_style(palette, false))
                    .on_press(Message::StartQrLogin),
                button(text(i18n.t("auth.switch_demo")).size(12))
                    .padding([9, 12])
                    .style(subtle_chip_button_style(palette, false))
                    .on_press(Message::SwitchToDemoMode),
            ]
            .spacing(8),
        );

    if matches!(auth_stage, AuthStage::AwaitingPhone) {
        col = col.push(
            button(text("Send SMS / Telegram Code").size(13))
                .padding([8, 14])
                .style(accent_button_style(palette))
                .on_press(Message::RequestLoginCode),
        );
    }

    if matches!(auth_stage, AuthStage::AwaitingCode { .. }) {
        col = col.push(
            row![
                text_input(i18n.t("auth.code"), login_code)
                    .on_input(Message::LoginCodeChanged)
                    .on_submit(Message::SubmitLoginCode)
                    .padding([8, 12])
                    .style(telegram_input_style(palette, 10.0)),
                button(text(i18n.t("auth.verify_code")).size(13))
                    .padding([8, 14])
                    .style(accent_button_style(palette))
                    .on_press(Message::SubmitLoginCode),
            ]
            .spacing(8),
        );
    }

    if matches!(auth_stage, AuthStage::Awaiting2FA { .. }) {
        col = col.push(
            row![
                text_input(i18n.t("auth.password"), password_2fa)
                    .secure(true)
                    .on_input(Message::Password2FAChanged)
                    .on_submit(Message::Submit2FAPassword)
                    .padding([8, 12])
                    .style(telegram_input_style(palette, 10.0)),
                button(text(i18n.t("auth.verify_2fa")).size(13))
                    .padding([8, 14])
                    .style(accent_button_style(palette))
                    .on_press(Message::Submit2FAPassword),
            ]
            .spacing(8),
        );
    }

    if matches!(auth_stage, AuthStage::Authorized(_)) {
        col = col.push(
            button(text(i18n.t("auth.sign_out")).size(12))
                .padding([8, 14])
                .style(subtle_chip_button_style(palette, false))
                .on_press(Message::SignOutLive),
        );
    }

    col.into()
}

fn appearance_tab<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    settings: &AppSettings,
    custom_accent_hex: &str,
) -> Element<'a, Message> {
    let c = &settings.customization;

    let mut presets = Row::new().spacing(8);
    for &preset in ThemePreset::ALL {
        presets = presets.push(
            button(text(preset.label()).size(12))
                .padding([8, 12])
                .style(subtle_chip_button_style(palette, c.preset == preset))
                .on_press(Message::SelectThemePreset(preset)),
        );
    }

    let mut swatches_row1 = Row::new().spacing(8);
    let mut swatches_row2 = Row::new().spacing(8);
    swatches_row1 = swatches_row1.push(
        button(text("Default").size(11.5))
            .padding([6, 11])
            .style(subtle_chip_button_style(palette, c.custom_accent.is_none()))
            .on_press(Message::SelectAccentColor(None)),
    );
    for (idx, &(name, color)) in ACCENT_PRESETS.iter().enumerate() {
        let selected = c.custom_accent == Some(color);
        let btn = button(
            row![
                container(Space::new().width(10).height(10))
                    .style(move |_| pill_badge_style(color, 5.0)),
                text(name).size(11.5),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .style(subtle_chip_button_style(palette, selected))
        .on_press(Message::SelectAccentColor(Some(color)));
        if idx < 4 {
            swatches_row1 = swatches_row1.push(btn);
        } else {
            swatches_row2 = swatches_row2.push(btn);
        }
    }
    let swatches_grid = column![swatches_row1, swatches_row2].spacing(8);

    let hex_row = row![
        text_input("#2aabee", custom_accent_hex)
            .on_input(Message::CustomAccentHexChanged)
            .on_submit(Message::ApplyCustomAccentHex)
            .width(Length::Fixed(160.0))
            .padding([7, 10])
            .style(telegram_input_style(palette, 8.0)),
        button(text(i18n.t("settings.apply")).size(12))
            .padding([7, 14])
            .style(accent_button_style(palette))
            .on_press(Message::ApplyCustomAccentHex),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut wallpapers = Row::new().spacing(8);
    for &wp in WallpaperStyle::ALL {
        wallpapers = wallpapers.push(
            button(text(wp.label()).size(12))
                .padding([7, 11])
                .style(subtle_chip_button_style(palette, c.wallpaper == wp))
                .on_press(Message::SelectWallpaper(wp)),
        );
    }

    let mut densities = Row::new().spacing(8);
    for &d in MessageDensity::ALL {
        densities = densities.push(
            button(text(d.label()).size(12))
                .padding([7, 12])
                .style(subtle_chip_button_style(palette, c.density == d))
                .on_press(Message::SelectDensity(d)),
        );
    }

    let folder_layouts = row![
        button(text(i18n.t("settings.folder_left")).size(12))
            .padding([7, 12])
            .style(subtle_chip_button_style(
                palette,
                c.folder_layout == FolderLayout::LeftRail,
            ))
            .on_press(Message::SelectFolderLayout(FolderLayout::LeftRail)),
        button(text(i18n.t("settings.folder_top")).size(12))
            .padding([7, 12])
            .style(subtle_chip_button_style(
                palette,
                c.folder_layout == FolderLayout::TopTabs,
            ))
            .on_press(Message::SelectFolderLayout(FolderLayout::TopTabs)),
    ]
    .spacing(8);

    column![
        section_title(palette, i18n.t("settings.theme_preset")),
        presets,
        section_title(palette, i18n.t("settings.accent_color")),
        swatches_grid,
        text(i18n.t("settings.custom_hex"))
            .size(11.5)
            .color(to_color(palette.text_secondary)),
        hex_row,
        section_title(
            palette,
            &format!(
                "{}: {}px",
                i18n.t("settings.bubble_radius"),
                i18n.fmt_number(c.bubble_radius.round() as i32)
            )
        ),
        slider(4.0..=24.0, c.bubble_radius, Message::BubbleRadiusChanged).step(1.0_f32),
        section_title(
            palette,
            &format!(
                "{}: {}px",
                i18n.t("settings.font_size"),
                i18n.fmt_number(c.font_size.round() as i32)
            )
        ),
        slider(11.0..=20.0, c.font_size, Message::FontSizeChanged).step(0.5_f32),
        section_title(palette, i18n.t("settings.density")),
        densities,
        section_title(palette, i18n.t("settings.wallpaper")),
        wallpapers,
        section_title(palette, i18n.t("settings.folder_layout")),
        folder_layouts,
        row![
            button(text(i18n.t("settings.import_theme")).size(12))
                .padding([8, 12])
                .style(subtle_chip_button_style(palette, false))
                .on_press(Message::ImportThemeFile),
            button(text(i18n.t("settings.export_theme")).size(12))
                .padding([8, 12])
                .style(accent_button_style(palette))
                .on_press(Message::ExportThemeFile),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .into()
}

fn language_tab<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    settings: &AppSettings,
) -> Element<'a, Message> {
    let mut langs_col = Column::new().spacing(6);
    for &lang in Language::ALL {
        let selected = settings.language == lang;
        langs_col = langs_col.push(
            button(
                row![
                    text(lang.native_name()).size(13),
                    Space::new().width(Length::Fill),
                    text(if lang.is_rtl() { "RTL" } else { "LTR" })
                        .size(11)
                        .color(to_color(if selected {
                            tg_theme::Rgba::rgb(255, 255, 255)
                        } else {
                            palette.text_muted
                        })),
                ]
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(subtle_chip_button_style(palette, selected))
            .on_press(Message::SelectLanguage(lang)),
        );
    }

    column![
        section_title(palette, i18n.t("settings.language_select")),
        langs_col,
        Space::new().height(6),
        checkbox(settings.use_jalali_calendar)
            .label(i18n.t("settings.jalali_calendar"))
            .on_toggle(Message::ToggleJalaliCalendar),
        checkbox(settings.use_persian_digits)
            .label(i18n.t("settings.persian_digits"))
            .on_toggle(Message::TogglePersianDigits),
        checkbox(settings.auto_rtl)
            .label(i18n.t("settings.rtl_auto"))
            .on_toggle(Message::ToggleAutoRtl),
        Space::new().height(4),
        row![
            button(text(i18n.t("settings.import_lang")).size(12))
                .padding([8, 12])
                .style(subtle_chip_button_style(palette, false))
                .on_press(Message::ImportLanguagePack),
            button(text(i18n.t("settings.export_lang")).size(12))
                .padding([8, 12])
                .style(accent_button_style(palette))
                .on_press(Message::ExportLanguagePack),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .into()
}

fn privacy_tab<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    settings: &AppSettings,
) -> Element<'a, Message> {
    let p = &settings.privacy;
    column![
        section_title(palette, i18n.t("settings.tab.privacy")),
        checkbox(p.ghost_mode)
            .label(format!(
                "{} — {}",
                i18n.t("nav.ghost_mode"),
                i18n.t("settings.ghost_mode_desc")
            ))
            .on_toggle(Message::ToggleGhostMode),
        checkbox(p.anti_delete_vault)
            .label(format!(
                "{} — {}",
                i18n.t("nav.vault"),
                i18n.t("settings.antidelete_desc")
            ))
            .on_toggle(Message::ToggleAntiDeleteVault),
        checkbox(p.send_read_receipts)
            .label("Send Read Receipts (✓✓)")
            .on_toggle(Message::ToggleReadReceipts),
        checkbox(p.send_typing_status)
            .label("Send Typing Indicator")
            .on_toggle(Message::ToggleTypingStatus),
        checkbox(p.hide_sensitive_info)
            .label("Hide Phone Numbers, API Keys & Sensitive Data (Privacy Mode)")
            .on_toggle(Message::ToggleHideSensitiveInfo),
        Space::new().height(8),
        button(text(i18n.t("nav.vault")).size(13))
            .padding([9, 16])
            .style(accent_button_style(palette))
            .on_press(Message::OpenVault),
    ]
    .spacing(12)
    .into()
}

fn advanced_tab<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    settings: &AppSettings,
    proxy_port_str: &str,
    rss_mb: f64,
    data_dir_label: &str,
) -> Element<'a, Message> {
    let mut proxy_kinds = Row::new().spacing(8);
    for &kind in ProxyKind::ALL {
        let label = match kind {
            ProxyKind::Direct => i18n.t("settings.proxy_direct"),
            ProxyKind::Socks5 => i18n.t("settings.proxy_socks5"),
            ProxyKind::Http => i18n.t("settings.proxy_http"),
            ProxyKind::MtProto => i18n.t("settings.proxy_mtproto"),
        };
        proxy_kinds = proxy_kinds.push(
            button(text(label).size(12))
                .padding([7, 10])
                .style(subtle_chip_button_style(palette, settings.proxy.kind == kind))
                .on_press(Message::SelectProxyKind(kind)),
        );
    }

    let bg = palette.input_bg;
    let border = palette.border;
    let perf_card = container(
        column![
            text(format!(
                "Live Process RAM (RSS): {:.1} MB",
                rss_mb
            ))
            .size(13)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Vazirmatn")
            })
            .color(to_color(palette.success)),
            text(format!("Engine: Pure Rust MTProto 2.0 (TL Layer {TL_LAYER}) + iced GPU (wgpu/tiny-skia)"))
                .size(11.5)
                .color(to_color(palette.text_secondary)),
            text(format!("Storage Path: {data_dir_label}"))
                .size(11)
                .color(to_color(palette.text_muted)),
        ]
        .spacing(4),
    )
    .padding(12)
    .width(Length::Fill)
    .style(move |_| card_style(bg, border, 10.0));

    column![
        section_title(palette, i18n.t("settings.proxy_type")),
        proxy_kinds,
        row![
            text_input(i18n.t("settings.proxy_host"), &settings.proxy.host)
                .on_input(Message::ProxyHostChanged)
                .padding([8, 10])
                .style(telegram_input_style(palette, 8.0)),
            text_input(i18n.t("settings.proxy_port"), proxy_port_str)
                .on_input(Message::ProxyPortChanged)
                .width(Length::Fixed(100.0))
                .padding([8, 10])
                .style(telegram_input_style(palette, 8.0)),
        ]
        .spacing(8),
        row![
            text_input(i18n.t("settings.proxy_user"), &settings.proxy.username)
                .on_input(Message::ProxyUserChanged)
                .padding([8, 10])
                .style(telegram_input_style(palette, 8.0)),
            text_input(i18n.t("settings.proxy_pass"), &settings.proxy.password)
                .secure(true)
                .on_input(Message::ProxyPassChanged)
                .padding([8, 10])
                .style(telegram_input_style(palette, 8.0)),
        ]
        .spacing(8),
        button(text(i18n.t("settings.apply")).size(12))
            .padding([8, 14])
            .style(accent_button_style(palette))
            .on_press(Message::ApplyProxySettings),
        Space::new().height(8),
        section_title(palette, i18n.t("settings.memory_stats")),
        perf_card,
        button(text(i18n.t("settings.clear_cache")).size(12))
            .padding([8, 14])
            .style(subtle_chip_button_style(palette, false))
            .on_press(Message::ClearLocalCache),
    ]
    .spacing(10)
    .into()
}

fn raw_api_tab<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    resolve_input: &str,
    output: &str,
) -> Element<'a, Message> {
    let bg = palette.input_bg;
    let border = palette.border;
    column![
        section_title(palette, i18n.t("api.title")),
        text(format!(
            "{} (Compiled TL Schema Layer: {})",
            i18n.t("api.desc"),
            TL_LAYER
        ))
        .size(12)
        .color(to_color(palette.text_secondary)),
        row![
            button(text(i18n.t("api.ping")).size(12))
                .padding([8, 12])
                .style(accent_button_style(palette))
                .on_press(Message::InvokeRawPing),
            button(text(i18n.t("api.get_config")).size(12))
                .padding([8, 12])
                .style(subtle_chip_button_style(palette, false))
                .on_press(Message::InvokeRawGetConfig),
        ]
        .spacing(8),
        row![
            text_input("@telegram", resolve_input)
                .on_input(Message::RawResolveInputChanged)
                .on_submit(Message::InvokeRawResolve)
                .padding([8, 10])
                .style(telegram_input_style(palette, 8.0)),
            button(text(i18n.t("api.resolve")).size(12))
                .padding([8, 12])
                .style(accent_button_style(palette))
                .on_press(Message::InvokeRawResolve),
        ]
        .spacing(8),
        container(
            scrollable(
                text(if output.is_empty() {
                    format!("Ready. Full grammers-tl-types Layer {TL_LAYER} compiled in.")
                } else {
                    output.to_string()
                })
                .size(11.5)
                .color(to_color(palette.text_primary)),
            )
            .height(Length::Fixed(220.0))
            .style(slim_scrollable_style(palette)),
        )
        .width(Length::Fill)
        .padding(10)
        .style(move |_| card_style(bg, border, 10.0)),
    ]
    .spacing(10)
    .into()
}

/// Telegram Desktop Forward-to-Chat Picker Modal.
pub fn forward_modal<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    dialogs: &[DialogItem],
    search_query: &str,
) -> Element<'a, Message> {
    let q = search_query.trim().to_lowercase();
    let mut list = Column::new().spacing(4);
    for d in dialogs.iter().filter(|d| {
        q.is_empty()
            || d.title.to_lowercase().contains(&q)
            || d.username
                .as_deref()
                .map(|u| u.to_lowercase().contains(&q))
                .unwrap_or(false)
    }) {
        let av = avatar_widget(
            d.id,
            d.avatar_initials.clone(),
            d.avatar_path.as_deref(),
            d.kind,
            d.online,
            palette.online_dot,
            palette.modal_bg,
            palette.accent,
            36.0,
        );
        let row_btn = button(
            row![
                av,
                column![
                    text(d.title.clone())
                        .size(13.5)
                        .font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        })
                        .color(to_color(palette.text_primary)),
                    text(d.status_text.clone())
                        .size(11)
                        .color(to_color(palette.text_secondary)),
                ]
                .spacing(1)
                .width(Length::Fill),
                text("↪").size(15).color(to_color(palette.accent)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(icon_button_style(palette, false))
        .on_press(Message::ForwardToChat(d.id));
        list = list.push(row_btn);
    }

    let card = container(
        column![
            row![
                text(i18n.t("forward.title"))
                    .size(16)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(palette.text_primary)),
                Space::new().width(Length::Fill),
                button(text("✕").size(14))
                    .padding([4, 9])
                    .style(icon_button_style(palette, false))
                    .on_press(Message::CloseForwardModal),
            ]
            .align_y(Alignment::Center),
            text_input(i18n.t("forward.search"), search_query)
                .on_input(Message::ForwardSearchChanged)
                .padding([9, 12])
                .size(13)
                .style(telegram_input_style(palette, 16.0)),
            scrollable(list)
                .height(Length::Fixed(340.0))
                .style(slim_scrollable_style(palette)),
        ]
        .spacing(12)
        .padding(18),
    )
    .width(Length::Fixed(390.0))
    .style({
        let p = palette.clone();
        move |_| modal_card_style(&p)
    });

    let backdrop = palette.modal_backdrop;
    mouse_area(
        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(move |_| panel_style(backdrop, None)),
    )
    .on_press(Message::CloseForwardModal)
    .into()
}

/// Full-Screen Telegram Media Lightbox (Photos & Live Animated GIFs).
pub fn media_lightbox_modal<'a>(
    palette: &TelegramPalette,
    handle: image::Handle,
    title: &str,
    caption: &str,
    is_animated: bool,
) -> Element<'a, Message> {
    let mut header = row![
        text(title.to_string())
            .size(14.5)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Vazirmatn")
            })
            .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    if is_animated {
        header = header.push(
            container(
                text("GIF")
                    .size(10.5)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..Font::with_name("Vazirmatn")
                    })
                    .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
            )
            .padding([2, 7])
            .style({
                let acc = palette.accent;
                move |_| pill_badge_style(acc, 6.0)
            }),
        );
    }

    header = header.push(Space::new().width(Length::Fill)).push(
        button(
            text("✕")
                .size(16)
                .color(to_color(tg_theme::Rgba::rgb(255, 255, 255))),
        )
        .padding([6, 12])
        .style(icon_button_style(palette, false))
        .on_press(Message::CloseLightbox),
    );

    let mut body = column![
        container(header).width(Length::Fill).padding([12, 20]),
        container(
            image(handle)
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Contain),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([12, 48])
        .center_x(Length::Fill)
        .center_y(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    if !caption.is_empty() {
        body = body.push(
            container(
                text(caption.to_string())
                    .size(13.5)
                    .color(to_color(tg_theme::Rgba::rgb(240, 244, 248))),
            )
            .width(Length::Fill)
            .center_x(Length::Fill)
            .padding([12, 24]),
        );
    }

    mouse_area(
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| panel_style(tg_theme::Rgba::rgba(8, 12, 18, 232), None)),
    )
    .on_press(Message::CloseLightbox)
    .into()
}

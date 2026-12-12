//! Authentic Full-Screen Telegram Desktop Sign-In View.
//!
//! Shown automatically on launch when no saved Telegram session exists:
//! - Crisp embedded Telegram-Rust blue paper-plane icon
//! - Instant QR Code Login (`auth.exportLoginToken` + auto polling)
//! - Full Phone Number -> Verification Code -> 2FA Cloud Password flow
//! - Top-bar Proxy Settings button (essential for SOCKS5 networks), Theme toggle & Persian/English switcher
//! - Collapsible optional Custom API ID/Hash override
//! - Optional secondary "Preview UI Offline (Demo)" link

use std::sync::OnceLock;

use iced::widget::{
    Column, Space, button, column, container, image, pick_list, qr_code, row, scrollable, text,
    text_input,
};
use iced::{Alignment, ContentFit, Element, Font, Length};
use tg_i18n::{I18n, Language};
use tg_mtproto::{
    AuthStage, COUNTRIES, Country, TL_LAYER, normalize_phone_number,
};
use tg_storage::AppSettings;
use tg_theme::TelegramPalette;

use crate::desktop::ICON_PNG_BYTES;
use crate::message::{Message, SettingsTab};
use crate::style::{
    accent_button_style, card_style, icon_button_style, modal_card_style, panel_style,
    pill_badge_style, slim_scrollable_style, subtle_chip_button_style, telegram_input_style,
    to_color,
};
use crate::widgets::icons;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInMethod {
    Phone,
    QrCode,
}

#[allow(clippy::too_many_arguments)]
pub fn sign_in_view<'a>(
    palette: &TelegramPalette,
    i18n: &'a I18n,
    settings: &AppSettings,
    auth_stage: &AuthStage,
    method: SignInMethod,
    selected_country: Option<Country>,
    country_code: &str,
    qr_data: Option<&'a qr_code::Data>,
    login_code: &str,
    password_2fa: &str,
    show_api_fields: bool,
) -> Element<'a, Message> {
    let is_fa = i18n.language() == Language::Persian;
    let next_lang = if is_fa {
        Language::English
    } else {
        Language::Persian
    };
    let lang_switch_label = if is_fa {
        "Continue in English"
    } else {
        "ادامه به زبان فارسی"
    };

    // Top utility bar (Proxy, Language, Night Mode) — just like official Telegram Desktop!
    let proxy_label = match settings.proxy.kind {
        tg_storage::ProxyKind::Direct => i18n.t("signin.proxy_btn").to_string(),
        _ => format!(
            "{} ({}:{})",
            i18n.t("signin.proxy_btn"),
            settings.proxy.host,
            settings.proxy.port
        ),
    };

    let top_bar = row![
        button(
            row![
                icons::shield(15.0, palette.accent),
                text(proxy_label).size(12.5),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([7, 13])
        .style(subtle_chip_button_style(
            palette,
            settings.proxy.kind != tg_storage::ProxyKind::Direct,
        ))
        .on_press(Message::OpenSettings(SettingsTab::Advanced)),
        Space::new().width(Length::Fill),
        button(text(lang_switch_label).size(12.5))
            .padding([7, 13])
            .style(subtle_chip_button_style(palette, false))
            .on_press(Message::SelectLanguage(next_lang)),
        button(
            container(icons::moon(17.0, palette.text_secondary))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .width(Length::Fixed(36.0))
        .height(Length::Fixed(36.0))
        .style(icon_button_style(palette, false))
        .on_press(Message::ToggleQuickNightMode),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .padding([14, 20]);

    // Centered official Telegram Logo (cached Handle so it never flickers on redraw)
    static LOGO_HANDLE: OnceLock<image::Handle> = OnceLock::new();
    let handle = LOGO_HANDLE
        .get_or_init(|| image::Handle::from_bytes(ICON_PNG_BYTES))
        .clone();
    let logo = image(handle)
        .width(Length::Fixed(86.0))
        .height(Length::Fixed(86.0))
        .content_fit(ContentFit::Contain);

    let hero = column![
        logo,
        text(i18n.t("signin.welcome"))
            .size(23)
            .font(Font {
                weight: iced::font::Weight::Bold,
                ..Font::with_name("Vazirmatn")
            })
            .color(to_color(palette.text_primary)),
        text(i18n.t("signin.subtitle"))
            .size(13)
            .color(to_color(palette.text_secondary)),
    ]
    .spacing(8)
    .align_x(Alignment::Center);

    // Method tabs (Phone Number vs QR Code Login)
    let method_tabs = row![
        button(text(i18n.t("signin.phone_tab")).size(13))
            .width(Length::Fill)
            .padding([9, 14])
            .style(subtle_chip_button_style(palette, method == SignInMethod::Phone))
            .on_press(Message::SelectSignInMethod(SignInMethod::Phone)),
        button(text(i18n.t("signin.qr_tab")).size(13))
            .width(Length::Fill)
            .padding([9, 14])
            .style(subtle_chip_button_style(palette, method == SignInMethod::QrCode))
            .on_press(Message::SelectSignInMethod(SignInMethod::QrCode)),
    ]
    .spacing(10)
    .width(Length::Fill);

    // Main flow content depending on AuthStage + SignInMethod
    let mut body = Column::new().spacing(12).width(Length::Fill);

    match auth_stage {
        AuthStage::Connecting => {
            body = body.push(
                container(
                    column![
                        text(i18n.t("signin.connecting"))
                            .size(15)
                            .font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            })
                            .color(to_color(palette.accent)),
                        text("MTProto 2.0 • Encrypted Handshake")
                            .size(12)
                            .color(to_color(palette.text_secondary)),
                    ]
                    .spacing(6)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([24, 16])
                .center_x(Length::Fill),
            );
        }

        AuthStage::AwaitingCode { .. } => {
            body = body
                .push(
                    text("Enter the verification code sent to your Telegram app / SMS")
                        .size(13.5)
                        .color(to_color(palette.text_primary)),
                )
                .push(
                    text_input(i18n.t("auth.code"), login_code)
                        .on_input(Message::LoginCodeChanged)
                        .on_submit(Message::SubmitLoginCode)
                        .padding([11, 14])
                        .size(16)
                        .style(telegram_input_style(palette, 10.0)),
                )
                .push(
                    button(
                        container(text(i18n.t("auth.verify_code")).size(14).font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        }))
                        .center_x(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([11, 16])
                    .style(accent_button_style(palette))
                    .on_press(Message::SubmitLoginCode),
                )
                .push(
                    button(
                        container(text("← Back").size(12.5)).center_x(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([7, 12])
                    .style(icon_button_style(palette, false))
                    .on_press(Message::OpenSignInScreen),
                );
        }

        AuthStage::Awaiting2FA { hint } => {
            let hint_line = if hint.is_empty() {
                "Two-Step Verification password required".to_string()
            } else {
                format!("Two-Step Verification (Hint: {hint})")
            };
            body = body
                .push(
                    text(hint_line)
                        .size(13.5)
                        .color(to_color(palette.text_primary)),
                )
                .push(
                    text_input(i18n.t("auth.password"), password_2fa)
                        .secure(true)
                        .on_input(Message::Password2FAChanged)
                        .on_submit(Message::Submit2FAPassword)
                        .padding([11, 14])
                        .size(15)
                        .style(telegram_input_style(palette, 10.0)),
                )
                .push(
                    button(
                        container(text(i18n.t("auth.verify_2fa")).size(14).font(Font {
                            weight: iced::font::Weight::Bold,
                            ..Font::with_name("Vazirmatn")
                        }))
                        .center_x(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([11, 16])
                    .style(accent_button_style(palette))
                    .on_press(Message::Submit2FAPassword),
                )
                .push(
                    button(
                        container(text("← Back").size(12.5)).center_x(Length::Fill),
                    )
                    .width(Length::Fill)
                    .padding([7, 12])
                    .style(icon_button_style(palette, false))
                    .on_press(Message::OpenSignInScreen),
                );
        }

        _ => match method {
            SignInMethod::QrCode => {
                if let Some(qr) = qr_data {
                    let qr_box = container(qr_code(qr).cell_size(5))
                        .padding(14)
                        .style(|_| pill_badge_style(tg_theme::Rgba::rgb(255, 255, 255), 14.0));
                    body = body.push(
                        column![
                            qr_box,
                            text(i18n.t("signin.qr_step1"))
                                .size(12.5)
                                .color(to_color(palette.text_primary)),
                            text(i18n.t("signin.qr_step2"))
                                .size(12.5)
                                .color(to_color(palette.text_primary)),
                            text(i18n.t("signin.qr_step3"))
                                .size(12.5)
                                .color(to_color(palette.text_secondary)),
                            button(text(i18n.t("signin.refresh_qr")).size(12))
                                .padding([7, 14])
                                .style(subtle_chip_button_style(palette, false))
                                .on_press(Message::StartQrLogin),
                        ]
                        .spacing(8)
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                    );
                } else {
                    body = body.push(
                        column![
                            text(i18n.t("signin.qr_step1"))
                                .size(12.5)
                                .color(to_color(palette.text_secondary)),
                            text(i18n.t("signin.qr_step2"))
                                .size(12.5)
                                .color(to_color(palette.text_secondary)),
                            text(i18n.t("signin.qr_step3"))
                                .size(12.5)
                                .color(to_color(palette.text_secondary)),
                            Space::new().height(4),
                            button(
                                container(text(i18n.t("signin.generate_qr")).size(14).font(Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Font::with_name("Vazirmatn")
                                }))
                                .center_x(Length::Fill),
                            )
                            .width(Length::Fill)
                            .padding([11, 16])
                            .style(accent_button_style(palette))
                            .on_press(Message::ConnectWithQr),
                        ]
                        .spacing(8)
                        .align_x(Alignment::Center)
                        .width(Length::Fill),
                    );
                }
            }
            SignInMethod::Phone => {
                let country_picker = pick_list(
                    COUNTRIES,
                    selected_country,
                    Message::CountrySelected,
                )
                .placeholder(i18n.t("signin.country"))
                .width(Length::Fill)
                .padding([10, 14]);

                let code_input = text_input("+98", country_code)
                    .on_input(Message::CountryCodeChanged)
                    .width(Length::Fixed(86.0))
                    .padding([11, 12])
                    .size(15)
                    .style(telegram_input_style(palette, 10.0));

                let local_placeholder = match selected_country.map(|c| c.iso) {
                    Some("IR") => "912 345 6789 (or 0912...)",
                    Some("US") | Some("CA") => "415 555 0194",
                    Some("GB") => "7700 900123",
                    _ => "Phone number",
                };

                let phone_input = text_input(local_placeholder, &settings.last_phone)
                    .secure(settings.privacy.hide_sensitive_info)
                    .on_input(Message::PhoneChanged)
                    .on_submit(Message::ConnectLiveMtProto)
                    .padding([11, 14])
                    .size(15)
                    .style(telegram_input_style(palette, 10.0));

                let (preview_str, preview_col) = if settings.last_phone.trim().is_empty() {
                    (
                        format!(
                            "Country code {} active • Phone input masked for privacy",
                            country_code
                        ),
                        palette.text_muted,
                    )
                } else {
                    match normalize_phone_number(country_code, &settings.last_phone) {
                        Ok(_) => {
                            let c_label = selected_country
                                .map(|c| c.to_string())
                                .unwrap_or_else(|| country_code.to_string());
                            (format!("✓ Valid {c_label} number (hidden for privacy)"), palette.success)
                        }
                        Err(err) => (err.to_string(), palette.warning),
                    }
                };
                let preview_row = text(preview_str).size(11.5).color(to_color(preview_col));

                body = body
                    .push(
                        text(i18n.t("signin.country"))
                            .size(12)
                            .color(to_color(palette.text_secondary)),
                    )
                    .push(country_picker)
                    .push(
                        text(i18n.t("signin.phone_local"))
                            .size(12)
                            .color(to_color(palette.text_secondary)),
                    )
                    .push(row![code_input, phone_input].spacing(8).align_y(Alignment::Center))
                    .push(preview_row)
                    .push(
                        button(
                            container(text(i18n.t("signin.next")).size(14).font(Font {
                                weight: iced::font::Weight::Bold,
                                ..Font::with_name("Vazirmatn")
                            }))
                            .center_x(Length::Fill),
                        )
                        .width(Length::Fill)
                        .padding([11, 16])
                        .style(accent_button_style(palette))
                        .on_press(Message::ConnectLiveMtProto),
                    );
            }
        },
    }

    // Optional expandable custom API credentials box
    let api_toggle = button(
        text(format!(
            "{} {}",
            if show_api_fields { "▾" } else { "▸" },
            i18n.t("signin.api_advanced")
        ))
        .size(11.5)
        .color(to_color(palette.text_muted)),
    )
    .padding([4, 8])
    .style(icon_button_style(palette, false))
    .on_press(Message::ToggleSignInApiFields);

    let mut card_col = column![hero, Space::new().height(4), method_tabs, body, api_toggle]
        .spacing(12)
        .align_x(Alignment::Center)
        .width(Length::Fill);

    if show_api_fields {
        let bg = palette.input_bg;
        let border = palette.border;
        let api_box = container(
            column![
                text(i18n.t("auth.api_id"))
                    .size(11.5)
                    .color(to_color(palette.text_secondary)),
                text_input("2040", &settings.api_id)
                    .on_input(Message::ApiIdChanged)
                    .padding([8, 10])
                    .size(13)
                    .style(telegram_input_style(palette, 8.0)),
                text(i18n.t("auth.api_hash"))
                    .size(11.5)
                    .color(to_color(palette.text_secondary)),
                text_input("API Hash", &settings.api_hash)
                    .secure(true)
                    .on_input(Message::ApiHashChanged)
                    .padding([8, 10])
                    .size(13)
                    .style(telegram_input_style(palette, 8.0)),
            ]
            .spacing(6),
        )
        .padding(12)
        .width(Length::Fill)
        .style(move |_| card_style(bg, border, 10.0));
        card_col = card_col.push(api_box);
    }

    // Subtle secondary Demo Preview button & version badge
    card_col = card_col.push(
        row![
            button(
                text(i18n.t("signin.try_demo"))
                    .size(12)
                    .color(to_color(palette.text_secondary)),
            )
            .padding([6, 12])
            .style(icon_button_style(palette, false))
            .on_press(Message::SwitchToDemoMode),
        ]
        .align_y(Alignment::Center),
    );

    card_col = card_col.push(
        text(format!(
            "Telegram-Rust v{} • Pure Rust MTProto 2.0 (TL Layer {TL_LAYER})",
            env!("CARGO_PKG_VERSION")
        ))
        .size(11)
        .color(to_color(palette.text_muted)),
    );

    let modal_p = palette.clone();
    let card = container(card_col)
        .width(Length::Fixed(460.0))
        .padding([26, 28])
        .style(move |_| modal_card_style(&modal_p));

    let bg = palette.chat_bg;
    container(
        column![
            top_bar,
            scrollable(
                container(card)
                    .width(Length::Fill)
                    .padding([20, 20])
                    .center_x(Length::Fill)
            )
            .height(Length::Fill)
            .style(slim_scrollable_style(palette)),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| panel_style(bg, None))
    .into()
}

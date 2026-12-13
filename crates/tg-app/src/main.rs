//! Telegram-Rust — Full Native Telegram Desktop Port in Pure Rust.
//!
//! Architecture:
//! - Pure-Rust MTProto 2.0 + Full TL Schema via `tg-mtproto` (`grammers-client 0.12`)
//! - GPU-accelerated zero-WebView Desktop UI via `iced 0.14` (wgpu + tiny-skia + cosmic-text)
//! - Embedded Telegram-Rust app icon + Wayland `application_id` + XDG desktop integration
//! - Real full-screen Telegram Sign-In flow (QR Code + Phone/Code/2FA + Proxy) & auto-reconnect
//! - Real dialogs, message pagination, inline photo/avatar downloads, document downloads & global search
//! - Embedded Vazirmatn Regular & Bold fonts + Jalali calendar + Persian/English/Global i18n
//! - Exact Telegram Desktop themes + deep customization + `.tdesktop-theme` import
//! - Low-memory SQLite settings, drafts & Anti-Delete Vault

mod desktop;
mod message;
mod style;
mod views;
mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::Utc;
use iced::widget::{Row, Stack, button, container, qr_code, row, text};
use iced::{Alignment, Element, Font, Length, Point, Size, Subscription, Task, Theme};
use tg_i18n::I18n;
use tg_mtproto::session::FileSession;
use tg_mtproto::{
    AccountProfile, AuthStage, COUNTRIES, ChatFolder, ChatKind, ChatMessage, Country, DialogItem,
    MediaAttachment, ReactionCount, SavedGifItem, StickerPack, TelegramCommand, TelegramEvent,
    build_demo_dataset, detect_country_from_international, find_country_by_code,
    normalize_phone_number, spawn_mtproto_actor,
};
use tg_storage::{AppSettings, LocalStore, VaultEntry};
use tg_theme::{FolderLayout, Rgba, ThemePreset};
use tokio::sync::mpsc;

use crate::message::{ContextMenuTarget, InfoMediaTab, Message, PickerTab, SettingsTab};
use crate::style::{iced_theme_from_palette, pill_badge_style, to_color};
use crate::views::auth::SignInMethod;
use crate::views::{auth, chat, context_menu, info_panel, modals, rail, sidebar};
use crate::widgets::media_player::{AnimatedMediaCache, decode_async_media};
use crate::widgets::reactions::{ReactionBurst, reaction_burst_overlay};

const VAZIRMATN_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Vazirmatn-Regular.ttf");
const VAZIRMATN_BOLD: &[u8] = include_bytes!("../../../assets/fonts/Vazirmatn-Bold.ttf");

fn main() -> iced::Result {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,tg_mtproto=info")),
        )
        .try_init();

    // Ensure Wayland/XDG icon and .desktop integration exist so the dock shows our Telegram icon
    desktop::ensure_linux_desktop_integration();

    iced::application(TelegramApp::boot, TelegramApp::update, TelegramApp::view)
        .title(TelegramApp::title)
        .theme(TelegramApp::theme)
        .subscription(TelegramApp::subscription)
        .font(VAZIRMATN_REGULAR)
        .font(VAZIRMATN_BOLD)
        .default_font(Font::with_name("Vazirmatn"))
        .window(desktop::window_settings())
        .antialiasing(true)
        .run()
}

#[derive(Debug, Clone)]
struct LightboxState {
    key: String,
    title: String,
    caption: String,
    is_animated: bool,
}

struct TelegramApp {
    store: Option<LocalStore>,
    settings: AppSettings,
    i18n: I18n,
    auth_stage: AuthStage,
    sign_in_method: SignInMethod,
    selected_country: Option<Country>,
    country_code: String,
    show_sign_in_api_fields: bool,
    me: AccountProfile,

    // Live MTProto async actor channels
    cmd_tx: mpsc::UnboundedSender<TelegramCommand>,
    evt_rx: Arc<Mutex<mpsc::UnboundedReceiver<TelegramEvent>>>,

    // Telegram data state
    dialogs: Vec<DialogItem>,
    global_results: Vec<DialogItem>,
    dialogs_loading: bool,
    histories: HashMap<i64, Vec<ChatMessage>>,
    history_loading_chat: Option<i64>,
    chats_with_more: HashSet<i64>,
    drafts: HashMap<i64, String>,
    vault_entries: Vec<VaultEntry>,

    // Navigation & UI state
    active_folder: ChatFolder,
    selected_chat_id: Option<i64>,
    search_query: String,
    chat_search_open: bool,
    chat_search_query: String,
    info_panel_open: bool,
    info_media_tab: InfoMediaTab,
    drawer_open: bool,
    settings_open: Option<SettingsTab>,
    vault_open: bool,

    // Composer & Real Telegram Media Picker state
    composer_text: String,
    reply_to_id: Option<i32>,
    editing_msg_id: Option<i32>,
    silent_send: bool,
    show_emoji_picker: bool,
    picker_tab: PickerTab,
    sticker_packs: Vec<StickerPack>,
    selected_sticker_pack_id: Option<i64>,
    saved_gifs: Vec<SavedGifItem>,

    // GIF / WebP Sticker Decoder Cache + 60fps GPU Reaction Animations
    media_cache: AnimatedMediaCache,
    anim_started_at: Instant,
    anim_now: Instant,
    reaction_bursts: Vec<ReactionBurst>,

    // Floating Right-Click Context Menus, Forward Picker & Full-Screen Lightbox
    cursor_pos: Point,
    window_size: Size,
    context_menu: Option<(ContextMenuTarget, Point)>,
    forward_modal_msg_id: Option<i32>,
    forward_search_query: String,
    lightbox: Option<LightboxState>,

    // Auth / Customization / Raw API input buffers
    login_code: String,
    password_2fa: String,
    qr_data: Option<qr_code::Data>,
    custom_accent_hex: String,
    proxy_port_str: String,
    raw_resolve_input: String,
    raw_api_output: String,

    // Transient notification toast
    toast: Option<(String, bool)>,
    next_local_msg_id: i32,

    // Optional built-in E2E visual verification mode (--e2e-capture <dir>)
    e2e_capture_dir: Option<std::path::PathBuf>,
    e2e_stage: u8,
    e2e_waiting_shot: bool,
}

impl TelegramApp {
    fn boot() -> (Self, Task<Message>) {
        let mut e2e_capture_dir: Option<std::path::PathBuf> = None;
        let args: Vec<String> = std::env::args().collect();
        if let Some(pos) = args.iter().position(|a| a == "--e2e-capture") {
            if let Some(dir) = args.get(pos + 1) {
                let p = std::path::PathBuf::from(dir);
                let _ = std::fs::create_dir_all(&p);
                e2e_capture_dir = Some(p);
            }
        }

        let store = if e2e_capture_dir.is_some() {
            None
        } else {
            LocalStore::open_default().ok()
        };
        let settings = store
            .as_ref()
            .map(LocalStore::load_settings)
            .unwrap_or_default();
        let drafts = store
            .as_ref()
            .map(LocalStore::load_drafts)
            .unwrap_or_default();
        let vault_entries = store
            .as_ref()
            .map(|s| s.list_vault_entries(100))
            .unwrap_or_default();

        let mut i18n = I18n::new(settings.language);
        i18n.use_jalali_calendar = settings.use_jalali_calendar;
        i18n.use_persian_digits = settings.use_persian_digits;
        i18n.auto_rtl = settings.auto_rtl;

        let (cmd_tx, evt_rx) = spawn_mtproto_actor();
        let custom_accent_hex = settings
            .customization
            .custom_accent
            .map(Rgba::to_hex)
            .unwrap_or_else(|| "#2aabee".into());
        let proxy_port_str = settings.proxy.port.to_string();

        // Auto-reconnect if the user already has a saved authorized Telegram session!
        let mut initial_stage = AuthStage::SignIn;
        if e2e_capture_dir.is_none() {
            if let Some(st) = store.as_ref() {
                if st.has_saved_session(&settings.active_account) {
                    let sess_path = st.session_path(&settings.active_account);
                    if FileSession::open(&sess_path)
                        .map(|s| s.has_auth_key())
                        .unwrap_or(false)
                    {
                        if let Ok(api_id) = settings.api_id.trim().parse::<i32>() {
                            initial_stage = AuthStage::Connecting;
                            let _ = cmd_tx.send(TelegramCommand::Connect {
                                api_id,
                                api_hash: settings.api_hash.trim().to_string(),
                                session_path: sess_path,
                                media_cache_dir: st.media_cache_dir(),
                                proxy: settings.proxy.clone(),
                                lang_code: settings.language.code().to_string(),
                                start_qr: false,
                            });
                        }
                    }
                }
            }
        }

        let me = AccountProfile {
            id: 0,
            display_name: "Telegram User".into(),
            username: None,
            phone: settings.last_phone.clone(),
            dc_id: 2,
            tl_layer: tg_mtproto::TL_LAYER,
        };

        // Smart initial country detection from saved phone or default to Iran (+98)
        let (selected_country, country_code) =
            if let Some((c, _)) = detect_country_from_international(&settings.last_phone) {
                (Some(c), format!("+{}", c.dial_code))
            } else {
                let default_c = COUNTRIES[0]; // Iran (+98)
                (Some(default_c), format!("+{}", default_c.dial_code))
            };

        let app = Self {
            store,
            settings,
            i18n,
            auth_stage: initial_stage,
            sign_in_method: SignInMethod::Phone,
            selected_country,
            country_code,
            show_sign_in_api_fields: false,
            me,
            cmd_tx,
            evt_rx: Arc::new(Mutex::new(evt_rx)),
            dialogs: Vec::new(),
            global_results: Vec::new(),
            dialogs_loading: false,
            histories: HashMap::new(),
            history_loading_chat: None,
            chats_with_more: HashSet::new(),
            drafts,
            vault_entries,
            active_folder: ChatFolder::All,
            selected_chat_id: None,
            search_query: String::new(),
            chat_search_open: false,
            chat_search_query: String::new(),
            info_panel_open: false,
            info_media_tab: InfoMediaTab::Media,
            drawer_open: false,
            settings_open: None,
            vault_open: false,
            composer_text: String::new(),
            reply_to_id: None,
            editing_msg_id: None,
            silent_send: false,
            show_emoji_picker: false,
            picker_tab: PickerTab::Emoji,
            sticker_packs: Vec::new(),
            selected_sticker_pack_id: None,
            saved_gifs: Vec::new(),
            media_cache: AnimatedMediaCache::new(),
            anim_started_at: Instant::now(),
            anim_now: Instant::now(),
            reaction_bursts: Vec::new(),
            cursor_pos: Point::new(560.0, 420.0),
            window_size: Size::new(1280.0, 820.0),
            context_menu: None,
            forward_modal_msg_id: None,
            forward_search_query: String::new(),
            lightbox: None,
            login_code: String::new(),
            password_2fa: String::new(),
            qr_data: None,
            custom_accent_hex,
            proxy_port_str,
            raw_resolve_input: "@telegram".into(),
            raw_api_output: String::new(),
            toast: None,
            next_local_msg_id: 10_000,
            e2e_capture_dir,
            e2e_stage: 0,
            e2e_waiting_shot: false,
        };

        (app, Task::none())
    }

    fn title(&self) -> String {
        let unread: u32 = self
            .dialogs
            .iter()
            .filter(|d| !d.archived)
            .map(|d| d.unread_count)
            .sum();
        if unread > 0 {
            format!(
                "{} ({})",
                self.i18n.t("app.name"),
                self.i18n.fmt_number(unread)
            )
        } else {
            self.i18n.t("app.name").to_string()
        }
    }

    fn theme(&self) -> Theme {
        iced_theme_from_palette(&self.settings.customization.resolved_palette())
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            iced::time::every(Duration::from_millis(90)).map(|_| Message::PollEvents),
            iced::event::listen_with(|event, _status, _id| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                    Some(Message::CursorMoved(position))
                }
                iced::Event::Window(iced::window::Event::Resized(size)) => {
                    Some(Message::WindowResized(size))
                }
                _ => None,
            }),
        ];

        // 60fps tick ONLY while GPU reaction particle bursts are active;
        // ~15fps tick ONLY while an animated GIF/video sticker is visible on screen;
        // 0% idle CPU/GPU when nothing is animating!
        if !self.reaction_bursts.is_empty() {
            subs.push(iced::time::every(Duration::from_millis(16)).map(|_| Message::AnimTick));
        } else if self.has_visible_animation() {
            subs.push(iced::time::every(Duration::from_millis(65)).map(|_| Message::AnimTick));
        }

        if matches!(self.auth_stage, AuthStage::AwaitingQr { .. }) {
            subs.push(iced::time::every(Duration::from_millis(2500)).map(|_| Message::QrPollTick));
        }
        if self.e2e_capture_dir.is_some() {
            subs.push(iced::time::every(Duration::from_millis(450)).map(|_| Message::E2eTick));
        }
        Subscription::batch(subs)
    }

    fn has_visible_animation(&self) -> bool {
        if !self.is_in_main_shell() {
            return false;
        }
        if self.show_emoji_picker
            && matches!(self.picker_tab, PickerTab::Gifs | PickerTab::Stickers)
        {
            return true;
        }
        if self.lightbox.as_ref().is_some_and(|l| l.is_animated) {
            return true;
        }
        if let Some(chat_id) = self.selected_chat_id {
            if let Some(msgs) = self.histories.get(&chat_id) {
                let keys: Vec<String> = msgs
                    .iter()
                    .filter_map(|m| match &m.media {
                        Some(MediaAttachment::Animation { local_path: Some(p), .. })
                        | Some(MediaAttachment::Sticker { local_path: Some(p), .. }) => {
                            Some(p.to_string_lossy().to_string())
                        }
                        _ => None,
                    })
                    .collect();
                if self
                    .media_cache
                    .has_any_animated_for_keys(keys.iter().map(String::as_str))
                {
                    return true;
                }
            }
        }
        false
    }

    fn media_cache_dir(&self) -> PathBuf {
        self.store
            .as_ref()
            .map(LocalStore::media_cache_dir)
            .unwrap_or_else(|| LocalStore::default_data_dir().join("media_cache"))
    }

    fn ensure_media_decoded(&mut self, path: &std::path::Path, target_px: u32) -> Task<Message> {
        let key = path.to_string_lossy().to_string();
        let needs_async = self.media_cache.ensure_loaded_path(path);
        if needs_async && self.media_cache.mark_pending_async(&key) {
            let p = path.to_path_buf();
            let frames_root = self.media_cache_dir().join("frames");
            let k = key.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        decode_async_media(&p, &frames_root, target_px)
                    })
                    .await
                    .unwrap_or_else(|e| Err(format!("join error: {e}")))
                },
                move |res| Message::VideoFramesDecoded(k.clone(), res),
            );
        }
        Task::none()
    }

    fn persist_settings(&self) {
        if let Some(store) = &self.store {
            let _ = store.save_settings(&self.settings);
        }
    }

    fn is_live(&self) -> bool {
        matches!(self.auth_stage, AuthStage::Authorized(_))
    }

    fn is_in_main_shell(&self) -> bool {
        matches!(self.auth_stage, AuthStage::Authorized(_) | AuthStage::Demo)
    }

    fn show_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some((msg.into(), is_error));
    }

    fn start_mtproto_connect(&mut self, start_qr: bool) {
        let Ok(api_id) = self.settings.api_id.trim().parse::<i32>() else {
            self.show_toast("Enter a valid numeric Telegram API ID", true);
            return;
        };
        if self.settings.api_hash.trim().is_empty() {
            self.show_toast("Enter a valid Telegram API Hash", true);
            return;
        }
        let session_path = self
            .store
            .as_ref()
            .map(|s| s.session_path(&self.settings.active_account))
            .unwrap_or_else(|| {
                LocalStore::default_data_dir().join("session_default.session.json")
            });
        let media_cache_dir = self
            .store
            .as_ref()
            .map(LocalStore::media_cache_dir)
            .unwrap_or_else(|| LocalStore::default_data_dir().join("media_cache"));

        let _ = self.cmd_tx.send(TelegramCommand::Connect {
            api_id,
            api_hash: self.settings.api_hash.trim().to_string(),
            session_path,
            media_cache_dir,
            proxy: self.settings.proxy.clone(),
            lang_code: self.settings.language.code().to_string(),
            start_qr,
        });
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::PollEvents => {
                let mut drained = Vec::new();
                if let Ok(mut rx) = self.evt_rx.try_lock() {
                    while let Ok(evt) = rx.try_recv() {
                        drained.push(evt);
                    }
                }
                let mut tasks = Vec::new();
                for evt in drained {
                    let t = self.handle_mtproto_event(evt);
                    tasks.push(t);
                }
                if !tasks.is_empty() {
                    return Task::batch(tasks);
                }
            }
            Message::QrPollTick => {
                if matches!(self.auth_stage, AuthStage::AwaitingQr { .. }) {
                    let _ = self.cmd_tx.send(TelegramCommand::PollQrLogin);
                }
            }
            Message::AnimTick => {
                let now = Instant::now();
                self.anim_now = now;
                self.reaction_bursts.retain(|b| !b.is_finished(now));
            }
            Message::CursorMoved(pos) => {
                self.cursor_pos = pos;
            }
            Message::WindowResized(size) => {
                self.window_size = size;
            }
            Message::VideoFramesDecoded(key, res) => match res {
                Ok(anim) => self.media_cache.insert(key, anim),
                Err(_) => self.media_cache.mark_failed(&key),
            },

            // Right-Click Context Menus, Forward Picker & Media Lightbox
            Message::OpenMessageContextMenu(msg_id) => {
                self.context_menu = Some((ContextMenuTarget::Message(msg_id), self.cursor_pos));
            }
            Message::OpenChatContextMenu(chat_id) => {
                self.context_menu = Some((ContextMenuTarget::Chat(chat_id), self.cursor_pos));
            }
            Message::CloseContextMenu => {
                self.context_menu = None;
            }
            Message::CopyMessageText(msg_id) => {
                self.context_menu = None;
                if let Some(chat_id) = self.selected_chat_id {
                    if let Some(text) = self
                        .histories
                        .get(&chat_id)
                        .and_then(|l| l.iter().find(|m| m.id == msg_id))
                        .map(|m| m.text.clone())
                    {
                        self.show_toast(self.i18n.t("chat.copied").to_string(), false);
                        return iced::clipboard::write(text);
                    }
                }
            }
            Message::UnpinMessage(msg_id) => {
                self.context_menu = None;
                if let Some(chat_id) = self.selected_chat_id {
                    if let Some(list) = self.histories.get_mut(&chat_id) {
                        if let Some(m) = list.iter_mut().find(|m| m.id == msg_id) {
                            m.pinned = false;
                        }
                    }
                    if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                        d.pinned_message_preview = None;
                    }
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::UnpinMessage {
                            chat_id,
                            message_id: msg_id,
                        });
                    }
                }
            }
            Message::OpenForwardModal(msg_id) => {
                self.context_menu = None;
                self.forward_modal_msg_id = Some(msg_id);
                self.forward_search_query.clear();
            }
            Message::CloseForwardModal => {
                self.forward_modal_msg_id = None;
                self.forward_search_query.clear();
            }
            Message::ForwardSearchChanged(q) => {
                self.forward_search_query = q;
            }
            Message::ForwardToChat(target_chat_id) => {
                if let (Some(src_chat_id), Some(msg_id)) =
                    (self.selected_chat_id, self.forward_modal_msg_id.take())
                {
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::ForwardMessage {
                            from_chat_id: src_chat_id,
                            message_id: msg_id,
                            to_chat_id: target_chat_id,
                        });
                    } else if let Some(orig) = self
                        .histories
                        .get(&src_chat_id)
                        .and_then(|l| l.iter().find(|m| m.id == msg_id))
                        .cloned()
                    {
                        let new_id = self.next_local_msg_id;
                        self.next_local_msg_id += 1;
                        let now = Utc::now().timestamp();
                        let fwd_msg = ChatMessage {
                            id: new_id,
                            chat_id: target_chat_id,
                            sender_id: self.me.id,
                            sender_name: self.me.display_name.clone(),
                            outgoing: true,
                            text: orig.text.clone(),
                            timestamp: now,
                            edited: false,
                            read: true,
                            pinned: false,
                            silent: false,
                            views: None,
                            reply_to_id: None,
                            reply_preview: None,
                            forwarded_from: Some(orig.sender_name),
                            media: orig.media,
                            reactions: vec![],
                            deleted_in_vault: false,
                        };
                        self.histories.entry(target_chat_id).or_default().push(fwd_msg);
                        if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == target_chat_id) {
                            d.last_message_preview = if orig.text.is_empty() {
                                "Forwarded media".into()
                            } else {
                                orig.text
                            };
                            d.last_message_time = now;
                            d.last_message_outgoing = true;
                        }
                        self.show_toast("Message forwarded!", false);
                    }
                }
                self.forward_search_query.clear();
            }
            Message::ToggleMarkUnread(chat_id) => {
                self.context_menu = None;
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    if d.unread_count > 0 {
                        d.unread_count = 0;
                        if self.is_live() {
                            let _ = self.cmd_tx.send(TelegramCommand::MarkRead {
                                chat_id,
                                ghost_mode: self.settings.privacy.ghost_mode,
                            });
                        }
                    } else {
                        d.unread_count = 1;
                    }
                }
            }
            Message::InspectChatInfo(chat_id) => {
                self.context_menu = None;
                self.info_panel_open = true;
                if self.selected_chat_id != Some(chat_id) {
                    return self.update(Message::SelectChat(chat_id));
                }
            }
            Message::OpenLightbox {
                key,
                title,
                caption,
                is_animated,
            } => {
                self.context_menu = None;
                self.lightbox = Some(LightboxState {
                    key,
                    title,
                    caption,
                    is_animated,
                });
            }
            Message::CloseLightbox => {
                self.lightbox = None;
            }
            Message::PlayVoiceNote(path) => {
                if path.exists() {
                    let _ = std::process::Command::new("ffplay")
                        .args(["-nodisp", "-autoexit", "-loglevel", "quiet"])
                        .arg(&path)
                        .spawn();
                } else {
                    self.show_toast("Voice note is still downloading...", false);
                }
            }

            Message::SelectFolder(folder) => {
                self.active_folder = folder;
            }
            Message::SelectChat(chat_id) => {
                if let Some(prev_id) = self.selected_chat_id {
                    self.save_chat_draft(prev_id, &self.composer_text.clone());
                }
                self.selected_chat_id = Some(chat_id);
                self.drawer_open = false;
                self.reply_to_id = None;
                self.editing_msg_id = None;
                self.composer_text = self.drafts.get(&chat_id).cloned().unwrap_or_default();

                if !self.settings.privacy.ghost_mode {
                    if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                        d.unread_count = 0;
                    }
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::MarkRead {
                            chat_id,
                            ghost_mode: self.settings.privacy.ghost_mode,
                        });
                    }
                }

                if self.is_live() && !self.histories.contains_key(&chat_id) {
                    self.history_loading_chat = Some(chat_id);
                    let _ = self.cmd_tx.send(TelegramCommand::LoadHistory {
                        chat_id,
                        offset_id: None,
                        limit: 50,
                    });
                } else if let Some(paths) = self.histories.get(&chat_id).map(|msgs| {
                    msgs.iter()
                        .filter_map(|m| match &m.media {
                            Some(MediaAttachment::Animation { local_path: Some(p), .. })
                            | Some(MediaAttachment::Sticker { local_path: Some(p), .. }) => {
                                Some(p.clone())
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                }) {
                    let tasks: Vec<Task<Message>> = paths
                        .iter()
                        .map(|p| self.ensure_media_decoded(p, 180))
                        .collect();
                    if !tasks.is_empty() {
                        return Task::batch(tasks);
                    }
                }
            }
            Message::SelectGlobalPeer(peer_id) => {
                if let Some(peer) = self.global_results.iter().find(|p| p.id == peer_id).cloned() {
                    if !self.dialogs.iter().any(|d| d.id == peer.id) {
                        self.dialogs.insert(0, peer);
                    }
                    self.search_query.clear();
                    self.global_results.clear();
                    return self.update(Message::SelectChat(peer_id));
                }
            }
            Message::RefreshDialogs => {
                if self.is_live() {
                    self.dialogs_loading = true;
                    let _ = self.cmd_tx.send(TelegramCommand::RefreshDialogs);
                }
            }
            Message::LoadOlderMessages => {
                if self.is_live() {
                    if let Some(chat_id) = self.selected_chat_id {
                        let oldest_id = self
                            .histories
                            .get(&chat_id)
                            .and_then(|list| list.first())
                            .map(|m| m.id);
                        if let Some(oid) = oldest_id {
                            self.history_loading_chat = Some(chat_id);
                            let _ = self.cmd_tx.send(TelegramCommand::LoadHistory {
                                chat_id,
                                offset_id: Some(oid),
                                limit: 50,
                            });
                        }
                    }
                }
            }
            Message::DownloadDocument(message_id, file_name) => {
                if let Some(chat_id) = self.selected_chat_id {
                    // If already cached locally, open directly
                    if let Some(existing) = self
                        .histories
                        .get(&chat_id)
                        .and_then(|list| list.iter().find(|m| m.id == message_id))
                        .and_then(|m| match &m.media {
                            Some(MediaAttachment::Document { local_path, .. }) => {
                                local_path.clone()
                            }
                            _ => None,
                        })
                        .filter(|p| p.exists())
                    {
                        let _ = std::process::Command::new("xdg-open").arg(&existing).spawn();
                    } else if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::DownloadDocument {
                            chat_id,
                            message_id,
                            file_name,
                        });
                    } else {
                        self.show_toast(
                            "Sign in to your Telegram account to download real cloud files",
                            false,
                        );
                    }
                }
            }
            Message::SearchChanged(q) => {
                self.search_query = q.clone();
                if self.is_live() {
                    if q.trim().len() >= 3 {
                        let _ = self.cmd_tx.send(TelegramCommand::SearchGlobal { query: q });
                    } else {
                        self.global_results.clear();
                    }
                }
            }
            Message::ToggleChatSearch => {
                self.chat_search_open = !self.chat_search_open;
                if !self.chat_search_open {
                    self.chat_search_query.clear();
                }
            }
            Message::ChatSearchChanged(q) => self.chat_search_query = q,
            Message::ToggleInfoPanel => self.info_panel_open = !self.info_panel_open,
            Message::SelectInfoMediaTab(tab) => self.info_media_tab = tab,
            Message::ToggleDrawer => self.drawer_open = !self.drawer_open,
            Message::OpenSettings(tab) => {
                self.drawer_open = false;
                self.settings_open = Some(tab);
            }
            Message::CloseSettings => self.settings_open = None,
            Message::OpenVault => {
                self.drawer_open = false;
                self.settings_open = None;
                if let Some(store) = &self.store {
                    self.vault_entries = store.list_vault_entries(120);
                }
                self.vault_open = true;
            }
            Message::CloseVault => self.vault_open = false,
            Message::DismissToast => self.toast = None,

            Message::ComposerChanged(val) => {
                self.composer_text = val;
                if let Some(chat_id) = self.selected_chat_id {
                    self.save_chat_draft(chat_id, &self.composer_text.clone());
                }
            }
            Message::SendMessage => {
                let text = self.composer_text.trim().to_string();
                let Some(chat_id) = self.selected_chat_id else {
                    return Task::none();
                };
                if text.is_empty() {
                    return Task::none();
                }

                if let Some(edit_id) = self.editing_msg_id.take() {
                    let mut vault_capture: Option<(String, String)> = None;
                    if let Some(msgs) = self.histories.get_mut(&chat_id) {
                        if let Some(m) = msgs.iter_mut().find(|m| m.id == edit_id) {
                            if self.settings.privacy.anti_delete_vault {
                                vault_capture = Some((m.sender_name.clone(), m.text.clone()));
                            }
                            m.text = text.clone();
                            m.edited = true;
                        }
                    }
                    if let Some((sender, orig)) = vault_capture {
                        let title = self.chat_title(chat_id);
                        self.record_vault(chat_id, &title, edit_id, &sender, &orig, "edited");
                    }
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::EditMessage {
                            chat_id,
                            message_id: edit_id,
                            new_text: text,
                        });
                    }
                } else {
                    let reply_to = self.reply_to_id.take();
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::SendMessage {
                            chat_id,
                            text: text.clone(),
                            reply_to,
                            silent: self.silent_send,
                        });
                    } else {
                        let reply_preview = reply_to.and_then(|rid| {
                            self.histories.get(&chat_id).and_then(|list| {
                                list.iter()
                                    .find(|m| m.id == rid)
                                    .map(|m| (m.sender_name.clone(), m.text.clone()))
                            })
                        });
                        let new_id = self.next_local_msg_id;
                        self.next_local_msg_id += 1;
                        let now = Utc::now().timestamp();
                        let msg = ChatMessage {
                            id: new_id,
                            chat_id,
                            sender_id: self.me.id,
                            sender_name: self.me.display_name.clone(),
                            outgoing: true,
                            text: text.clone(),
                            timestamp: now,
                            edited: false,
                            read: true,
                            pinned: false,
                            silent: self.silent_send,
                            views: None,
                            reply_to_id: reply_to,
                            reply_preview,
                            forwarded_from: None,
                            media: None,
                            reactions: vec![],
                            deleted_in_vault: false,
                        };
                        self.histories.entry(chat_id).or_default().push(msg);
                        if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                            d.last_message_preview = text;
                            d.last_message_sender = None;
                            d.last_message_time = now;
                            d.last_message_outgoing = true;
                            d.last_message_read = true;
                        }
                    }
                }

                self.composer_text.clear();
                self.save_chat_draft(chat_id, "");
                self.show_emoji_picker = false;
            }
            Message::ToggleSilentSend => self.silent_send = !self.silent_send,
            Message::ToggleEmojiPicker => {
                self.show_emoji_picker = !self.show_emoji_picker;
                if self.show_emoji_picker && self.is_live() {
                    if self.sticker_packs.is_empty() {
                        let _ = self.cmd_tx.send(TelegramCommand::LoadStickerPacks);
                    }
                    if self.saved_gifs.is_empty() {
                        let _ = self.cmd_tx.send(TelegramCommand::LoadSavedGifs);
                    }
                }
            }
            Message::SelectPickerTab(tab) => {
                self.picker_tab = tab;
                if self.is_live() {
                    if tab == PickerTab::Stickers && self.sticker_packs.is_empty() {
                        let _ = self.cmd_tx.send(TelegramCommand::LoadStickerPacks);
                    } else if tab == PickerTab::Gifs && self.saved_gifs.is_empty() {
                        let _ = self.cmd_tx.send(TelegramCommand::LoadSavedGifs);
                    }
                }
            }
            Message::InsertEmoji(emoji) => self.composer_text.push_str(&emoji),
            Message::SelectStickerPack(pack_id) => {
                self.selected_sticker_pack_id = Some(pack_id);
                if self.is_live() {
                    if let Some(pack) = self.sticker_packs.iter().find(|p| p.id == pack_id) {
                        if !pack.loaded {
                            let _ = self.cmd_tx.send(TelegramCommand::LoadStickerPackStickers {
                                pack_id: pack.id,
                                access_hash: pack.access_hash,
                            });
                        } else {
                            let paths: Vec<PathBuf> = pack
                                .stickers
                                .iter()
                                .filter_map(|s| s.local_path.clone())
                                .collect();
                            let tasks: Vec<Task<Message>> = paths
                                .iter()
                                .map(|p| self.ensure_media_decoded(p, 96))
                                .collect();
                            if !tasks.is_empty() {
                                return Task::batch(tasks);
                            }
                        }
                    }
                }
            }
            Message::SendRealDocument(doc_ref) => {
                self.show_emoji_picker = false;
                if self.is_live() {
                    if let Some(chat_id) = self.selected_chat_id {
                        let _ = self.cmd_tx.send(TelegramCommand::SendStickerOrGif {
                            chat_id,
                            doc_ref,
                            silent: self.silent_send,
                        });
                    }
                }
            }
            Message::RefreshStickersAndGifs => {
                if self.is_live() {
                    let _ = self.cmd_tx.send(TelegramCommand::LoadStickerPacks);
                    let _ = self.cmd_tx.send(TelegramCommand::LoadSavedGifs);
                }
            }
            Message::AttachFile => {
                if let Some(chat_id) = self.selected_chat_id {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        if self.is_live() {
                            let _ = self.cmd_tx.send(TelegramCommand::SendFile {
                                chat_id,
                                path,
                                caption: self.composer_text.clone(),
                                silent: self.silent_send,
                            });
                            self.composer_text.clear();
                        } else {
                            let file_name = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("attachment")
                                .to_string();
                            let bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                            let size_label = if bytes >= 1024 * 1024 {
                                format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                            } else {
                                format!("{} KB", (bytes / 1024).max(1))
                            };
                            let id = self.next_local_msg_id;
                            self.next_local_msg_id += 1;
                            let now = Utc::now().timestamp();
                            let msg = ChatMessage {
                                id,
                                chat_id,
                                sender_id: self.me.id,
                                sender_name: self.me.display_name.clone(),
                                outgoing: true,
                                text: self.composer_text.clone(),
                                timestamp: now,
                                edited: false,
                                read: true,
                                pinned: false,
                                silent: self.silent_send,
                                views: None,
                                reply_to_id: None,
                                reply_preview: None,
                                forwarded_from: None,
                                media: Some(MediaAttachment::Document {
                                    file_name: file_name.clone(),
                                    size_label,
                                    mime: "application/octet-stream".into(),
                                    local_path: Some(path),
                                }),
                                reactions: vec![],
                                deleted_in_vault: false,
                            };
                            self.histories.entry(chat_id).or_default().push(msg);
                            if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                                d.last_message_preview = file_name;
                                d.last_message_time = now;
                            }
                            self.composer_text.clear();
                        }
                    }
                }
            }
            Message::StartReply(msg_id) => {
                self.context_menu = None;
                self.editing_msg_id = None;
                self.reply_to_id = Some(msg_id);
            }
            Message::CancelReplyOrEdit => {
                self.reply_to_id = None;
                self.editing_msg_id = None;
            }
            Message::StartEdit(msg_id) => {
                self.context_menu = None;
                if let Some(chat_id) = self.selected_chat_id {
                    if let Some(m) = self
                        .histories
                        .get(&chat_id)
                        .and_then(|list| list.iter().find(|m| m.id == msg_id))
                    {
                        self.reply_to_id = None;
                        self.editing_msg_id = Some(msg_id);
                        self.composer_text = m.text.clone();
                    }
                }
            }
            Message::DeleteMessage(msg_id) => {
                self.context_menu = None;
                if let Some(chat_id) = self.selected_chat_id {
                    let chat_title = self.chat_title(chat_id);
                    let mut vault_capture: Option<(i32, String, String)> = None;
                    if let Some(list) = self.histories.get_mut(&chat_id) {
                        if let Some(pos) = list.iter().position(|m| m.id == msg_id) {
                            if self.settings.privacy.anti_delete_vault {
                                let captured = &list[pos];
                                vault_capture = Some((
                                    captured.id,
                                    captured.sender_name.clone(),
                                    captured.text.clone(),
                                ));
                                list[pos].deleted_in_vault = true;
                            } else {
                                list.remove(pos);
                            }
                        }
                    }
                    if let Some((mid, sender, orig)) = vault_capture {
                        self.record_vault(chat_id, &chat_title, mid, &sender, &orig, "deleted");
                    }
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::DeleteMessage {
                            chat_id,
                            message_id: msg_id,
                            revoke: true,
                        });
                    }
                }
            }
            Message::PinMessage(msg_id) => {
                self.context_menu = None;
                if let Some(chat_id) = self.selected_chat_id {
                    let mut preview = None;
                    if let Some(list) = self.histories.get_mut(&chat_id) {
                        if let Some(m) = list.iter_mut().find(|m| m.id == msg_id) {
                            m.pinned = true;
                            preview = Some(if m.text.is_empty() {
                                "Pinned Media".to_string()
                            } else {
                                m.text.clone()
                            });
                        }
                    }
                    if let (Some(p), Some(d)) =
                        (preview, self.dialogs.iter_mut().find(|d| d.id == chat_id))
                    {
                        d.pinned_message_preview = Some(p);
                    }
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::PinMessage {
                            chat_id,
                            message_id: msg_id,
                        });
                    }
                }
            }
            Message::ToggleReaction(msg_id, emoji) => {
                self.context_menu = None;
                let mut spawned_chosen = false;
                if let Some(chat_id) = self.selected_chat_id {
                    if let Some(list) = self.histories.get_mut(&chat_id) {
                        if let Some(m) = list.iter_mut().find(|m| m.id == msg_id) {
                            if let Some(r) = m.reactions.iter_mut().find(|r| r.emoji == emoji) {
                                if r.chosen {
                                    r.chosen = false;
                                    r.count = r.count.saturating_sub(1);
                                } else {
                                    r.chosen = true;
                                    r.count += 1;
                                    spawned_chosen = true;
                                }
                            } else {
                                m.reactions.push(ReactionCount {
                                    emoji: emoji.clone(),
                                    count: 1,
                                    chosen: true,
                                });
                                spawned_chosen = true;
                            }
                            m.reactions.retain(|r| r.count > 0);
                        }
                    }
                    if spawned_chosen {
                        let accent = to_color(self.settings.customization.resolved_palette().accent);
                        self.anim_now = Instant::now();
                        self.reaction_bursts.push(ReactionBurst::spawn(
                            self.cursor_pos,
                            emoji.clone(),
                            accent,
                        ));
                    }
                    if self.is_live() {
                        let _ = self.cmd_tx.send(TelegramCommand::SendReaction {
                            chat_id,
                            message_id: msg_id,
                            emoji,
                        });
                    }
                }
            }
            Message::VotePoll(msg_id, opt_idx) => {
                if let Some(chat_id) = self.selected_chat_id {
                    if let Some(list) = self.histories.get_mut(&chat_id) {
                        if let Some(m) = list.iter_mut().find(|m| m.id == msg_id) {
                            if let Some(MediaAttachment::Poll {
                                options,
                                total_voters,
                                ..
                            }) = m.media.as_mut()
                            {
                                let prev = options.iter().position(|o| o.chosen);
                                if prev != Some(opt_idx) {
                                    if let Some(p) = prev {
                                        options[p].chosen = false;
                                        options[p].votes = options[p].votes.saturating_sub(1);
                                        *total_voters = total_voters.saturating_sub(1);
                                    }
                                    if let Some(opt) = options.get_mut(opt_idx) {
                                        opt.chosen = true;
                                        opt.votes += 1;
                                        *total_voters += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Message::ToggleMuteChat(chat_id) => {
                self.context_menu = None;
                let mut now_muted = None;
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    d.muted = !d.muted;
                    now_muted = Some(d.muted);
                }
                if let (true, Some(muted)) = (self.is_live(), now_muted) {
                    let _ = self
                        .cmd_tx
                        .send(TelegramCommand::ToggleMuteDialog { chat_id, muted });
                }
            }
            Message::TogglePinChat(chat_id) => {
                self.context_menu = None;
                let mut now_pinned = None;
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    d.pinned = !d.pinned;
                    now_pinned = Some(d.pinned);
                }
                if let (true, Some(pinned)) = (self.is_live(), now_pinned) {
                    let _ = self
                        .cmd_tx
                        .send(TelegramCommand::TogglePinDialog { chat_id, pinned });
                }
            }
            Message::ToggleArchiveChat(chat_id) => {
                self.context_menu = None;
                let mut now_archived = None;
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    d.archived = !d.archived;
                    now_archived = Some(d.archived);
                }
                if let (true, Some(archived)) = (self.is_live(), now_archived) {
                    let _ = self.cmd_tx.send(TelegramCommand::ToggleArchiveDialog {
                        chat_id,
                        archived,
                    });
                }
            }
            Message::CreateNewGroup => {
                self.drawer_open = false;
                let id = 900 + self.dialogs.len() as i64;
                let now = Utc::now().timestamp();
                self.dialogs.push(DialogItem {
                    id,
                    title: "New Rust Group".into(),
                    username: None,
                    phone: None,
                    bio: Some("Created with Telegram-Rust".into()),
                    kind: ChatKind::Group,
                    verified: false,
                    online: false,
                    status_text: "1 member".into(),
                    member_count: Some(1),
                    unread_count: 0,
                    pinned: false,
                    muted: false,
                    archived: false,
                    last_message_preview: "Group created".into(),
                    last_message_sender: None,
                    last_message_time: now,
                    last_message_outgoing: true,
                    last_message_read: true,
                    pinned_message_preview: None,
                    avatar_initials: "NG".into(),
                    avatar_path: None,
                    custom_folders: vec![],
                });
                self.selected_chat_id = Some(id);
            }
            Message::CreateNewChannel => {
                self.drawer_open = false;
                let id = 950 + self.dialogs.len() as i64;
                let now = Utc::now().timestamp();
                self.dialogs.push(DialogItem {
                    id,
                    title: "New Broadcast Channel".into(),
                    username: None,
                    phone: None,
                    bio: Some("Broadcast channel created in Telegram-Rust".into()),
                    kind: ChatKind::Channel,
                    verified: false,
                    online: false,
                    status_text: "1 subscriber".into(),
                    member_count: Some(1),
                    unread_count: 0,
                    pinned: false,
                    muted: false,
                    archived: false,
                    last_message_preview: "Channel created".into(),
                    last_message_sender: None,
                    last_message_time: now,
                    last_message_outgoing: true,
                    last_message_read: true,
                    pinned_message_preview: None,
                    avatar_initials: "NC".into(),
                    avatar_path: None,
                    custom_folders: vec![],
                });
                self.selected_chat_id = Some(id);
            }

            // Theme & Deep Customization
            Message::SelectThemePreset(preset) => {
                self.settings.customization.preset = preset;
                self.settings.customization.custom_palette_override = None;
                self.persist_settings();
            }
            Message::ToggleQuickNightMode => {
                let next = if self.settings.customization.preset.is_dark() {
                    ThemePreset::DayClassic
                } else {
                    ThemePreset::Tinted
                };
                self.settings.customization.preset = next;
                self.settings.customization.custom_palette_override = None;
                self.persist_settings();
            }
            Message::SelectAccentColor(accent) => {
                self.settings.customization.custom_accent = accent;
                self.settings.customization.custom_palette_override = None;
                if let Some(c) = accent {
                    self.custom_accent_hex = c.to_hex();
                }
                self.persist_settings();
            }
            Message::CustomAccentHexChanged(s) => self.custom_accent_hex = s,
            Message::ApplyCustomAccentHex => {
                if let Some(rgba) = Rgba::from_hex(&self.custom_accent_hex) {
                    self.settings.customization.custom_accent = Some(rgba);
                    self.settings.customization.custom_palette_override = None;
                    self.persist_settings();
                    self.show_toast(format!("Applied custom accent {}", rgba.to_hex()), false);
                } else {
                    self.show_toast("Invalid hex color (use #RRGGBB)", true);
                }
            }
            Message::BubbleRadiusChanged(r) => {
                self.settings.customization.bubble_radius = r;
                self.persist_settings();
            }
            Message::FontSizeChanged(s) => {
                self.settings.customization.font_size = s;
                self.persist_settings();
            }
            Message::SelectDensity(d) => {
                self.settings.customization.density = d;
                self.persist_settings();
            }
            Message::SelectWallpaper(w) => {
                self.settings.customization.wallpaper = w;
                self.persist_settings();
            }
            Message::SelectFolderLayout(l) => {
                self.settings.customization.folder_layout = l;
                self.persist_settings();
            }
            Message::ImportThemeFile => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter(
                        "Telegram Theme",
                        &["json", "tdesktop-theme", "tdesktop-palette"],
                    )
                    .pick_file()
                {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("")
                        .to_lowercase();
                    if ext == "json" {
                        match std::fs::read_to_string(&path)
                            .ok()
                            .and_then(|s| tg_theme::CustomizationConfig::import_json(&s).ok())
                        {
                            Some(cfg) => {
                                self.settings.customization = cfg;
                                self.persist_settings();
                                self.show_toast("Imported custom theme JSON!", false);
                            }
                            None => self.show_toast("Invalid theme JSON file", true),
                        }
                    } else {
                        let mut pal = self.settings.customization.resolved_palette();
                        match pal.apply_tdesktop_file(&path) {
                            Ok(()) => {
                                self.settings.customization.custom_palette_override = Some(pal);
                                self.persist_settings();
                                self.show_toast("Applied .tdesktop-theme palette!", false);
                            }
                            Err(e) => self.show_toast(format!("Theme error: {e}"), true),
                        }
                    }
                }
            }
            Message::ExportThemeFile => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("telegram-rust-theme.json")
                    .save_file()
                {
                    match self
                        .settings
                        .customization
                        .export_json()
                        .and_then(|j| std::fs::write(&path, j).map_err(tg_theme::ThemeError::Io))
                    {
                        Ok(()) => self.show_toast("Theme exported to JSON!", false),
                        Err(e) => self.show_toast(format!("Export failed: {e}"), true),
                    }
                }
            }

            // Language & Regional
            Message::SelectLanguage(lang) => {
                self.settings.language = lang;
                self.i18n.set_language(lang);
                self.settings.use_jalali_calendar = self.i18n.use_jalali_calendar;
                self.settings.use_persian_digits = self.i18n.use_persian_digits;
                self.persist_settings();
            }
            Message::ToggleJalaliCalendar(v) => {
                self.settings.use_jalali_calendar = v;
                self.i18n.use_jalali_calendar = v;
                self.persist_settings();
            }
            Message::TogglePersianDigits(v) => {
                self.settings.use_persian_digits = v;
                self.i18n.use_persian_digits = v;
                self.persist_settings();
            }
            Message::ToggleAutoRtl(v) => {
                self.settings.auto_rtl = v;
                self.i18n.auto_rtl = v;
                self.persist_settings();
            }
            Message::ImportLanguagePack => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Language Pack JSON", &["json"])
                    .pick_file()
                {
                    match self.i18n.load_pack_from_file(&path) {
                        Ok(()) => self.show_toast("Loaded custom language pack!", false),
                        Err(e) => self.show_toast(format!("Language pack error: {e}"), true),
                    }
                }
            }
            Message::ExportLanguagePack => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name(format!("lang-{}.json", self.settings.language.code()))
                    .save_file()
                {
                    let pack = self.i18n.export_current_pack();
                    match serde_json::to_string_pretty(&pack)
                        .ok()
                        .and_then(|s| std::fs::write(&path, s).ok())
                    {
                        Some(()) => self.show_toast("Exported language pack JSON!", false),
                        None => self.show_toast("Failed to export language pack", true),
                    }
                }
            }

            // Privacy & Power
            Message::ToggleGhostMode(v) => {
                self.settings.privacy.ghost_mode = v;
                self.persist_settings();
            }
            Message::ToggleAntiDeleteVault(v) => {
                self.settings.privacy.anti_delete_vault = v;
                self.persist_settings();
            }
            Message::ToggleReadReceipts(v) => {
                self.settings.privacy.send_read_receipts = v;
                self.persist_settings();
            }
            Message::ToggleTypingStatus(v) => {
                self.settings.privacy.send_typing_status = v;
                self.persist_settings();
            }
            Message::ToggleHideSensitiveInfo(v) => {
                self.settings.privacy.hide_sensitive_info = v;
                self.persist_settings();
            }

            // Live MTProto 2.0 Auth & Sign-In Screen
            Message::SelectSignInMethod(method) => {
                self.sign_in_method = method;
            }
            Message::CountrySelected(country) => {
                self.selected_country = Some(country);
                self.country_code = format!("+{}", country.dial_code);
            }
            Message::CountryCodeChanged(code) => {
                let clean = if code.starts_with('+') || code.is_empty() {
                    code
                } else {
                    format!("+{code}")
                };
                self.selected_country = find_country_by_code(&clean);
                self.country_code = clean;
            }
            Message::ToggleSignInApiFields => {
                self.show_sign_in_api_fields = !self.show_sign_in_api_fields;
            }
            Message::OpenSignInScreen => {
                self.drawer_open = false;
                self.settings_open = None;
                self.auth_stage = AuthStage::SignIn;
                self.qr_data = None;
            }
            Message::ApiIdChanged(v) => {
                self.settings.api_id = v;
                self.persist_settings();
            }
            Message::ApiHashChanged(v) => {
                self.settings.api_hash = v;
                self.persist_settings();
            }
            Message::PhoneChanged(v) => {
                // Auto-detect country if the user types/pastes a full international number (`+98...` or `0098...`)
                if let Some((country, remainder)) = detect_country_from_international(&v) {
                    self.selected_country = Some(country);
                    self.country_code = format!("+{}", country.dial_code);
                    self.settings.last_phone = remainder;
                } else {
                    self.settings.last_phone = v;
                }
                self.persist_settings();
            }
            Message::LoginCodeChanged(v) => self.login_code = v,
            Message::Password2FAChanged(v) => self.password_2fa = v,
            Message::ConnectLiveMtProto => {
                match normalize_phone_number(&self.country_code, &self.settings.last_phone) {
                    Ok(e164) => {
                        if matches!(self.auth_stage, AuthStage::AwaitingPhone) {
                            let _ = self
                                .cmd_tx
                                .send(TelegramCommand::RequestLoginCode { phone: e164 });
                        } else {
                            self.start_mtproto_connect(false);
                        }
                    }
                    Err(err) => {
                        self.show_toast(err, true);
                    }
                }
            }
            Message::ConnectWithQr => {
                self.sign_in_method = SignInMethod::QrCode;
                self.start_mtproto_connect(true);
            }
            Message::RequestLoginCode => {
                match normalize_phone_number(&self.country_code, &self.settings.last_phone) {
                    Ok(e164) => {
                        let _ = self
                            .cmd_tx
                            .send(TelegramCommand::RequestLoginCode { phone: e164 });
                    }
                    Err(err) => {
                        self.show_toast(err, true);
                    }
                }
            }
            Message::SubmitLoginCode => {
                let code = self.login_code.trim().to_string();
                let _ = self.cmd_tx.send(TelegramCommand::SubmitLoginCode { code });
            }
            Message::Submit2FAPassword => {
                let pw = self.password_2fa.clone();
                let _ = self
                    .cmd_tx
                    .send(TelegramCommand::Submit2FAPassword { password: pw });
            }
            Message::StartQrLogin => {
                if matches!(self.auth_stage, AuthStage::SignIn | AuthStage::Demo) {
                    self.start_mtproto_connect(true);
                } else {
                    let _ = self.cmd_tx.send(TelegramCommand::StartQrLogin);
                }
            }
            Message::SwitchToDemoMode => {
                let _ = self.cmd_tx.send(TelegramCommand::Disconnect);
                let demo = build_demo_dataset();
                self.auth_stage = AuthStage::Demo;
                self.me = demo.me;
                self.dialogs = demo.dialogs;
                self.histories = demo.histories;
                self.selected_chat_id = self.dialogs.get(1).map(|d| d.id).or(Some(1));
                self.qr_data = None;
                self.settings_open = None;
                self.dialogs_loading = false;
                self.history_loading_chat = None;
            }
            Message::SignOutLive => {
                let _ = self.cmd_tx.send(TelegramCommand::SignOut);
                self.qr_data = None;
                self.dialogs.clear();
                self.histories.clear();
                self.selected_chat_id = None;
                self.settings_open = None;
            }

            // Proxy & Advanced
            Message::SelectProxyKind(kind) => {
                self.settings.proxy.kind = kind;
                self.persist_settings();
            }
            Message::ProxyHostChanged(v) => self.settings.proxy.host = v,
            Message::ProxyPortChanged(v) => {
                self.proxy_port_str = v.clone();
                if let Ok(port) = v.parse::<u16>() {
                    self.settings.proxy.port = port;
                }
            }
            Message::ProxyUserChanged(v) => self.settings.proxy.username = v,
            Message::ProxyPassChanged(v) => self.settings.proxy.password = v,
            Message::ApplyProxySettings => {
                self.persist_settings();
                self.show_toast("Proxy configuration saved!", false);
            }
            Message::ClearLocalCache => {
                if let Some(store) = &self.store {
                    let _ = store.clear_cache();
                }
                self.drafts.clear();
                self.show_toast("Local cache & drafts vacuumed!", false);
            }

            // Raw Telegram TL API Explorer
            Message::RawResolveInputChanged(v) => self.raw_resolve_input = v,
            Message::InvokeRawPing => {
                let _ = self.cmd_tx.send(TelegramCommand::InvokeRawPing);
            }
            Message::InvokeRawGetConfig => {
                let _ = self.cmd_tx.send(TelegramCommand::InvokeRawGetConfig);
            }
            Message::InvokeRawResolve => {
                let _ = self.cmd_tx.send(TelegramCommand::ResolveUsername {
                    username: self.raw_resolve_input.clone(),
                });
            }

            // Built-in GPU E2E visual verification runner
            Message::E2eTick => {
                if self.e2e_capture_dir.is_none() || self.e2e_waiting_shot {
                    return Task::none();
                }
                match self.e2e_stage {
                    0 => {
                        self.e2e_stage = 1;
                    }
                    1 => {
                        // 00: Live Sign-In screen
                        self.e2e_waiting_shot = true;
                        let name = "00_signin_screen.png".to_string();
                        return iced::window::oldest()
                            .and_then(iced::window::screenshot)
                            .map(move |shot| Message::E2eScreenshotSaved(name.clone(), shot));
                    }
                    2 => {
                        // Switch into Demo sandbox in Persian RTL — shows live animated GIF + borderless WebP sticker!
                        let _ = self.update(Message::SwitchToDemoMode);
                        let _ = self.update(Message::SelectLanguage(tg_i18n::Language::Persian));
                        self.e2e_stage = 3;
                    }
                    3 => {
                        self.e2e_waiting_shot = true;
                        let name = "01_fa_rtl_gifs_stickers.png".to_string();
                        return iced::window::oldest()
                            .and_then(iced::window::screenshot)
                            .map(move |shot| Message::E2eScreenshotSaved(name.clone(), shot));
                    }
                    4 => {
                        // Open Right-Click Message Context Menu + Full-Color Emoji Picker!
                        self.show_emoji_picker = true;
                        self.picker_tab = PickerTab::Emoji;
                        self.cursor_pos = Point::new(420.0, 220.0);
                        self.context_menu = Some((ContextMenuTarget::Message(204), self.cursor_pos));
                        self.e2e_stage = 5;
                    }
                    5 => {
                        self.e2e_waiting_shot = true;
                        let name = "02_context_menu_and_emoji_picker.png".to_string();
                        return iced::window::oldest()
                            .and_then(iced::window::screenshot)
                            .map(move |shot| Message::E2eScreenshotSaved(name.clone(), shot));
                    }
                    6 => {
                        // Trigger GPU Reaction Burst animation + Chat/Channel Right-Click Menu (Pin to Top, Mute, Archive)
                        self.show_emoji_picker = true;
                        self.picker_tab = PickerTab::Stickers;
                        let accent = to_color(self.settings.customization.resolved_palette().accent);
                        self.anim_now = Instant::now();
                        let mut burst = ReactionBurst::spawn(
                            Point::new(560.0, 380.0),
                            "🔥".into(),
                            accent,
                        );
                        burst.started_at = Instant::now() - Duration::from_millis(210);
                        self.reaction_bursts = vec![burst];
                        self.context_menu = Some((
                            ContextMenuTarget::Chat(3),
                            Point::new(920.0, 250.0),
                        ));
                        self.e2e_stage = 7;
                    }
                    7 => {
                        self.e2e_waiting_shot = true;
                        let name = "03_reaction_burst_and_chat_menu.png".to_string();
                        return iced::window::oldest()
                            .and_then(iced::window::screenshot)
                            .map(move |shot| Message::E2eScreenshotSaved(name.clone(), shot));
                    }
                    8 => {
                        self.context_menu = None;
                        self.reaction_bursts.clear();
                        self.show_emoji_picker = false;
                        let _ = self.update(Message::SelectLanguage(tg_i18n::Language::English));
                        let _ = self.update(Message::SelectThemePreset(ThemePreset::DayClassic));
                        self.info_panel_open = true;
                        self.e2e_stage = 9;
                    }
                    9 => {
                        self.e2e_waiting_shot = true;
                        let name = "04_day_classic_info.png".to_string();
                        return iced::window::oldest()
                            .and_then(iced::window::screenshot)
                            .map(move |shot| Message::E2eScreenshotSaved(name.clone(), shot));
                    }
                    _ => {
                        return iced::exit();
                    }
                }
            }
            Message::E2eScreenshotSaved(name, shot) => {
                if let Some(dir) = &self.e2e_capture_dir {
                    let path = dir.join(&name);
                    if let Some(buf) = image::RgbaImage::from_raw(
                        shot.size.width,
                        shot.size.height,
                        shot.rgba.to_vec(),
                    ) {
                        let _ = buf.save(&path);
                    }
                }
                self.e2e_waiting_shot = false;
                self.e2e_stage += 1;
            }
        }
        Task::none()
    }

    fn handle_mtproto_event(&mut self, event: TelegramEvent) -> Task<Message> {
        match event {
            TelegramEvent::AuthStageChanged(stage) => {
                if let AuthStage::AwaitingQr { ref login_url, .. } = stage {
                    self.qr_data = qr_code::Data::new(login_url).ok();
                } else {
                    self.qr_data = None;
                }
                if let AuthStage::Authorized(ref profile) = stage {
                    self.me = profile.clone();
                    // Wipe transient credentials from memory immediately after login
                    self.settings.last_phone.clear();
                    self.login_code.clear();
                    self.password_2fa.clear();
                    self.settings_open = None;
                    self.dialogs_loading = true;
                    // Sync real Telegram installed sticker packs & saved GIFs automatically!
                    let _ = self.cmd_tx.send(TelegramCommand::LoadStickerPacks);
                    let _ = self.cmd_tx.send(TelegramCommand::LoadSavedGifs);
                    self.show_toast("Signed in via live Telegram MTProto 2.0!", false);
                }
                if matches!(stage, AuthStage::AwaitingPhone) {
                    if let Ok(e164) =
                        normalize_phone_number(&self.country_code, &self.settings.last_phone)
                    {
                        let _ = self
                            .cmd_tx
                            .send(TelegramCommand::RequestLoginCode { phone: e164 });
                    }
                }
                self.auth_stage = stage;
            }
            TelegramEvent::DialogsLoading => {
                self.dialogs_loading = true;
            }
            TelegramEvent::DialogsLoaded(dialogs) => {
                self.dialogs_loading = false;
                self.dialogs = dialogs;
                if self.selected_chat_id.is_none() {
                    if let Some(first) = self.dialogs.first() {
                        let id = first.id;
                        self.selected_chat_id = Some(id);
                        self.history_loading_chat = Some(id);
                        let _ = self.cmd_tx.send(TelegramCommand::LoadHistory {
                            chat_id: id,
                            offset_id: None,
                            limit: 50,
                        });
                    }
                }
            }
            TelegramEvent::GlobalSearchResults(results) => {
                self.global_results = results;
            }
            TelegramEvent::HistoryLoading { chat_id } => {
                self.history_loading_chat = Some(chat_id);
            }
            TelegramEvent::HistoryLoaded {
                chat_id,
                messages,
                append_older,
                has_more,
            } => {
                if self.history_loading_chat == Some(chat_id) {
                    self.history_loading_chat = None;
                }
                if has_more {
                    self.chats_with_more.insert(chat_id);
                } else {
                    self.chats_with_more.remove(&chat_id);
                }
                let mut decode_tasks = Vec::new();
                for m in &messages {
                    if let Some(p) = match &m.media {
                        Some(MediaAttachment::Animation { local_path: Some(p), .. })
                        | Some(MediaAttachment::Sticker { local_path: Some(p), .. }) => Some(p.clone()),
                        _ => None,
                    } {
                        decode_tasks.push(self.ensure_media_decoded(&p, 180));
                    }
                }
                if append_older {
                    let entry = self.histories.entry(chat_id).or_default();
                    let mut combined = messages;
                    combined.extend(entry.drain(..));
                    *entry = combined;
                } else {
                    self.histories.insert(chat_id, messages);
                }
                if !decode_tasks.is_empty() {
                    return Task::batch(decode_tasks);
                }
            }
            TelegramEvent::AvatarDownloaded { chat_id, path } => {
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    d.avatar_path = Some(path);
                }
            }
            TelegramEvent::MediaDownloaded {
                chat_id,
                message_id,
                path,
            } => {
                let mut should_decode = false;
                if let Some(list) = self.histories.get_mut(&chat_id) {
                    if let Some(m) = list.iter_mut().find(|m| m.id == message_id) {
                        match m.media.as_mut() {
                            Some(MediaAttachment::Photo { local_path, .. }) => {
                                *local_path = Some(path.clone());
                            }
                            Some(MediaAttachment::Animation { local_path, .. }) => {
                                *local_path = Some(path.clone());
                                should_decode = true;
                            }
                            Some(MediaAttachment::Sticker { local_path, .. }) => {
                                *local_path = Some(path.clone());
                                should_decode = true;
                            }
                            Some(MediaAttachment::VoiceNote { local_path, .. }) => {
                                *local_path = Some(path.clone());
                            }
                            Some(MediaAttachment::Document { local_path, .. }) => {
                                *local_path = Some(path.clone());
                            }
                            _ => {}
                        }
                    }
                }
                if should_decode {
                    return self.ensure_media_decoded(&path, 180);
                }
            }
            TelegramEvent::MessageIncoming(msg) => {
                let chat_id = msg.chat_id;
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    d.last_message_preview = if msg.text.is_empty() {
                        "Media".into()
                    } else {
                        msg.text.clone()
                    };
                    d.last_message_time = msg.timestamp;
                    d.last_message_outgoing = msg.outgoing;
                    if self.selected_chat_id != Some(chat_id) && !msg.outgoing {
                        d.unread_count += 1;
                    }
                }
                let decode_path = match &msg.media {
                    Some(MediaAttachment::Animation { local_path: Some(p), .. })
                    | Some(MediaAttachment::Sticker { local_path: Some(p), .. }) => Some(p.clone()),
                    _ => None,
                };
                let list = self.histories.entry(chat_id).or_default();
                if !list.iter().any(|m| m.id == msg.id) {
                    list.push(msg);
                }
                if let Some(p) = decode_path {
                    return self.ensure_media_decoded(&p, 180);
                }
            }
            TelegramEvent::MessageEdited(edited) => {
                let chat_title = self.chat_title(edited.chat_id);
                let mut vault_capture: Option<(i32, String, String)> = None;
                let edited_chat_id = edited.chat_id;
                if let Some(list) = self.histories.get_mut(&edited_chat_id) {
                    if let Some(m) = list.iter_mut().find(|m| m.id == edited.id) {
                        if self.settings.privacy.anti_delete_vault {
                            vault_capture = Some((m.id, m.sender_name.clone(), m.text.clone()));
                        }
                        *m = edited;
                    }
                }
                if let Some((mid, sender, orig)) = vault_capture {
                    self.record_vault(edited_chat_id, &chat_title, mid, &sender, &orig, "edited");
                }
            }
            TelegramEvent::MessageDeleted {
                chat_id,
                message_ids,
            } => {
                let ids: Vec<i64> = match chat_id {
                    Some(cid) => vec![cid],
                    None => self.histories.keys().copied().collect(),
                };
                for cid in ids {
                    let title = self.chat_title(cid);
                    let mut captured = Vec::new();
                    if let Some(list) = self.histories.get_mut(&cid) {
                        for m in list.iter_mut() {
                            if message_ids.contains(&m.id) && self.settings.privacy.anti_delete_vault {
                                captured.push((m.id, m.sender_name.clone(), m.text.clone()));
                                m.deleted_in_vault = true;
                            }
                        }
                        if !self.settings.privacy.anti_delete_vault {
                            list.retain(|m| !message_ids.contains(&m.id));
                        }
                    }
                    for (mid, sender, txt) in captured {
                        self.record_vault(cid, &title, mid, &sender, &txt, "deleted");
                    }
                }
            }
            TelegramEvent::UserStatusChanged {
                user_id,
                online,
                status_text,
            } => {
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == user_id) {
                    d.online = online;
                    d.status_text = status_text;
                }
            }
            TelegramEvent::ChatTyping { chat_id, status } => {
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    d.status_text = status;
                }
            }
            TelegramEvent::MessagesReadOutbox { chat_id, max_id } => {
                if let Some(d) = self.dialogs.iter_mut().find(|d| d.id == chat_id) {
                    d.last_message_read = true;
                }
                if let Some(list) = self.histories.get_mut(&chat_id) {
                    for m in list.iter_mut() {
                        if m.outgoing && m.id <= max_id {
                            m.read = true;
                        }
                    }
                }
            }
            TelegramEvent::StickerPacksLoaded(packs) => {
                if self.selected_sticker_pack_id.is_none() {
                    self.selected_sticker_pack_id = packs.first().map(|p| p.id);
                }
                self.sticker_packs = packs;
            }
            TelegramEvent::StickerPackStickersLoaded { pack_id, stickers } => {
                let mut tasks = Vec::new();
                for s in &stickers {
                    if let Some(p) = &s.local_path {
                        tasks.push(self.ensure_media_decoded(p, 96));
                    }
                }
                if let Some(pack) = self.sticker_packs.iter_mut().find(|p| p.id == pack_id) {
                    pack.stickers = stickers;
                    pack.loaded = true;
                }
                if !tasks.is_empty() {
                    return Task::batch(tasks);
                }
            }
            TelegramEvent::PackStickerDownloaded {
                pack_id,
                doc_id,
                path,
            } => {
                if let Some(pack) = self.sticker_packs.iter_mut().find(|p| p.id == pack_id) {
                    if let Some(st) = pack.stickers.iter_mut().find(|s| s.doc_ref.id == doc_id) {
                        st.local_path = Some(path.clone());
                    }
                }
                return self.ensure_media_decoded(&path, 96);
            }
            TelegramEvent::SavedGifsLoaded(gifs) => {
                let mut tasks = Vec::new();
                for g in &gifs {
                    if let Some(p) = &g.local_path {
                        tasks.push(self.ensure_media_decoded(p, 160));
                    }
                }
                self.saved_gifs = gifs;
                if !tasks.is_empty() {
                    return Task::batch(tasks);
                }
            }
            TelegramEvent::SavedGifDownloaded { doc_id, path } => {
                if let Some(g) = self.saved_gifs.iter_mut().find(|g| g.doc_ref.id == doc_id) {
                    g.local_path = Some(path.clone());
                }
                return self.ensure_media_decoded(&path, 160);
            }
            TelegramEvent::RawApiResponse { method, output } => {
                self.raw_api_output = format!(">>> {method}\n\n{output}");
            }
            TelegramEvent::Toast { message, is_error } => {
                self.show_toast(message, is_error);
            }
        }
        Task::none()
    }

    fn chat_title(&self, chat_id: i64) -> String {
        self.dialogs
            .iter()
            .find(|d| d.id == chat_id)
            .map(|d| d.title.clone())
            .unwrap_or_else(|| format!("Chat #{chat_id}"))
    }

    fn save_chat_draft(&mut self, chat_id: i64, text: &str) {
        if text.trim().is_empty() {
            self.drafts.remove(&chat_id);
        } else {
            self.drafts.insert(chat_id, text.to_string());
        }
        if let Some(store) = &self.store {
            let _ = store.save_draft(chat_id, text);
        }
    }

    fn record_vault(
        &mut self,
        chat_id: i64,
        chat_title: &str,
        message_id: i32,
        sender_name: &str,
        original_text: &str,
        event_kind: &str,
    ) {
        if let Some(store) = &self.store {
            let _ = store.record_vault_entry(
                chat_id,
                chat_title,
                message_id,
                sender_name,
                original_text,
                event_kind,
            );
            self.vault_entries = store.list_vault_entries(120);
        } else {
            self.vault_entries.insert(
                0,
                VaultEntry {
                    id: self.vault_entries.len() as i64 + 1,
                    chat_id,
                    chat_title: chat_title.to_string(),
                    message_id,
                    sender_name: sender_name.to_string(),
                    original_text: original_text.to_string(),
                    event_kind: event_kind.to_string(),
                    captured_at: Utc::now().timestamp(),
                },
            );
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let palette = self.settings.customization.resolved_palette();

        let base_layer: Element<'_, Message> = if !self.is_in_main_shell() {
            auth::sign_in_view(
                &palette,
                &self.i18n,
                &self.settings,
                &self.auth_stage,
                self.sign_in_method,
                self.selected_country,
                &self.country_code,
                self.qr_data.as_ref(),
                &self.login_code,
                &self.password_2fa,
                self.show_sign_in_api_fields,
            )
        } else {
            let rtl = self.i18n.is_rtl();
            let selected_dialog = self
                .selected_chat_id
                .and_then(|id| self.dialogs.iter().find(|d| d.id == id));
            let empty_msgs: &[ChatMessage] = &[];
            let messages = self
                .selected_chat_id
                .and_then(|id| self.histories.get(&id).map(Vec::as_slice))
                .unwrap_or(empty_msgs);
            let history_loading = self.selected_chat_id.is_some()
                && self.history_loading_chat == self.selected_chat_id;
            let has_more_history = self
                .selected_chat_id
                .map(|id| self.chats_with_more.contains(&id))
                .unwrap_or(false);

            let reply_target = self
                .reply_to_id
                .and_then(|rid| messages.iter().find(|m| m.id == rid));
            let edit_target = self
                .editing_msg_id
                .and_then(|eid| messages.iter().find(|m| m.id == eid));

            let show_rail = self.settings.customization.folder_layout == FolderLayout::LeftRail;

            let sidebar_pane = sidebar::sidebar_view(
                &palette,
                &self.i18n,
                &self.dialogs,
                &self.global_results,
                self.dialogs_loading,
                &self.drafts,
                &self.active_folder,
                self.settings.customization.folder_layout,
                self.selected_chat_id,
                &self.search_query,
                &self.auth_stage,
                self.settings.customization.sidebar_width,
                self.settings.customization.show_chat_avatars,
            );

            let anim_elapsed_ms = self
                .anim_now
                .saturating_duration_since(self.anim_started_at)
                .as_millis() as u64;

            let chat_pane = chat::chat_view(
                &palette,
                &self.settings.customization,
                &self.i18n,
                selected_dialog,
                messages,
                history_loading,
                has_more_history,
                &self.composer_text,
                reply_target,
                edit_target,
                self.silent_send,
                self.show_emoji_picker,
                self.picker_tab,
                self.is_live(),
                &self.sticker_packs,
                self.selected_sticker_pack_id,
                &self.saved_gifs,
                &self.media_cache,
                anim_elapsed_ms,
                self.chat_search_open,
                &self.chat_search_query,
                self.info_panel_open,
                self.settings.privacy.ghost_mode,
            );

            let mut main_row = Row::new().width(Length::Fill).height(Length::Fill);

            if rtl {
                if self.info_panel_open {
                    if let Some(d) = selected_dialog {
                        main_row = main_row.push(info_panel::info_panel_view(
                            &palette,
                            &self.i18n,
                            d,
                            messages,
                            self.info_media_tab,
                        ));
                    }
                }
                main_row = main_row.push(chat_pane).push(sidebar_pane);
                if show_rail {
                    main_row = main_row.push(rail::folder_rail_view(
                        &palette,
                        &self.i18n,
                        &self.dialogs,
                        &self.active_folder,
                        self.settings.privacy.ghost_mode,
                        self.vault_entries.len(),
                    ));
                }
            } else {
                if show_rail {
                    main_row = main_row.push(rail::folder_rail_view(
                        &palette,
                        &self.i18n,
                        &self.dialogs,
                        &self.active_folder,
                        self.settings.privacy.ghost_mode,
                        self.vault_entries.len(),
                    ));
                }
                main_row = main_row.push(sidebar_pane).push(chat_pane);
                if self.info_panel_open {
                    if let Some(d) = selected_dialog {
                        main_row = main_row.push(info_panel::info_panel_view(
                            &palette,
                            &self.i18n,
                            d,
                            messages,
                            self.info_media_tab,
                        ));
                    }
                }
            }

            main_row.into()
        };

        let mut layers = Stack::new()
            .push(base_layer)
            .width(Length::Fill)
            .height(Length::Fill);

        if self.drawer_open && self.is_in_main_shell() {
            layers = layers.push(modals::navigation_drawer(
                &palette,
                &self.i18n,
                &self.me,
                self.settings.privacy.ghost_mode,
                self.vault_entries.len(),
            ));
        }

        if let Some(tab) = self.settings_open {
            let data_dir_label = if self.settings.privacy.hide_sensitive_info {
                "~/.local/share/TelegramRust (hidden for privacy)".to_string()
            } else {
                self.store
                    .as_ref()
                    .map(|s| s.data_dir().display().to_string())
                    .unwrap_or_else(|| "In-Memory".into())
            };
            layers = layers.push(modals::settings_modal(
                &palette,
                &self.i18n,
                tab,
                &self.settings,
                &self.auth_stage,
                self.qr_data.as_ref(),
                &self.login_code,
                &self.password_2fa,
                &self.custom_accent_hex,
                &self.proxy_port_str,
                &self.raw_resolve_input,
                &self.raw_api_output,
                current_process_rss_mb(),
                &data_dir_label,
            ));
        }

        if self.vault_open {
            layers = layers.push(modals::vault_modal(
                &palette,
                &self.i18n,
                &self.vault_entries,
            ));
        }

        if self.forward_modal_msg_id.is_some() {
            layers = layers.push(modals::forward_modal(
                &palette,
                &self.i18n,
                &self.dialogs,
                &self.forward_search_query,
            ));
        }

        if let Some(lb) = &self.lightbox {
            let anim_elapsed_ms = self
                .anim_now
                .saturating_duration_since(self.anim_started_at)
                .as_millis() as u64;
            let handle = self
                .media_cache
                .frame_for(&lb.key, anim_elapsed_ms)
                .unwrap_or_else(|| iced::widget::image::Handle::from_path(&lb.key));
            layers = layers.push(modals::media_lightbox_modal(
                &palette,
                handle,
                &lb.title,
                &lb.caption,
                lb.is_animated,
            ));
        }

        if let Some((target, anchor)) = self.context_menu {
            match target {
                ContextMenuTarget::Message(msg_id) => {
                    if let Some(msg) = self
                        .selected_chat_id
                        .and_then(|cid| self.histories.get(&cid))
                        .and_then(|list| list.iter().find(|m| m.id == msg_id))
                    {
                        layers = layers.push(context_menu::message_context_menu(
                            &palette,
                            &self.i18n,
                            msg,
                            anchor,
                            self.window_size,
                        ));
                    }
                }
                ContextMenuTarget::Chat(chat_id) => {
                    if let Some(dialog) = self.dialogs.iter().find(|d| d.id == chat_id) {
                        layers = layers.push(context_menu::chat_context_menu(
                            &palette,
                            &self.i18n,
                            dialog,
                            anchor,
                            self.window_size,
                        ));
                    }
                }
            }
        }

        if let Some((msg, is_error)) = &self.toast {
            let bg = if *is_error {
                palette.danger
            } else {
                palette.accent
            };
            let toast_pill = container(
                row![
                    text(msg.clone())
                        .size(12.5)
                        .color(to_color(Rgba::rgb(255, 255, 255))),
                    button(text("✕").size(12).color(to_color(Rgba::rgb(255, 255, 255))))
                        .padding([2, 6])
                        .style(move |_, _| iced::widget::button::Style {
                            background: None,
                            text_color: iced::Color::WHITE,
                            ..Default::default()
                        })
                        .on_press(Message::DismissToast),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .padding([8, 16])
            .style(move |_| pill_badge_style(bg, 18.0));

            layers = layers.push(
                container(toast_pill)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Bottom)
                    .padding(24),
            );
        }

        // Topmost 60fps GPU Reaction Particle Burst overlay (only mounted while bursts are active!)
        if !self.reaction_bursts.is_empty() {
            layers = layers.push(reaction_burst_overlay(&self.reaction_bursts, self.anim_now));
        }

        layers.into()
    }
}

/// Read live process resident memory (RSS) in MiB on Linux (zero dependencies).
fn current_process_rss_mb() -> f64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm") {
            if let Some(rss_pages) = statm
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u64>().ok())
            {
                return (rss_pages * 4096) as f64 / (1024.0 * 1024.0);
            }
        }
    }
    0.0
}

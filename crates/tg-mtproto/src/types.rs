//! Core Telegram domain models and async UI <-> MTProto actor protocol.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tg_storage::ProxySettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChatKind {
    SavedMessages,
    Private,
    Group,
    Channel,
    Bot,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ChatFolder {
    All,
    Personal,
    Groups,
    Channels,
    Bots,
    Unread,
    Archived,
    Custom(String),
}

impl ChatFolder {
    pub const BUILTIN: &'static [ChatFolder] = &[
        ChatFolder::All,
        ChatFolder::Personal,
        ChatFolder::Groups,
        ChatFolder::Channels,
        ChatFolder::Bots,
        ChatFolder::Unread,
        ChatFolder::Archived,
    ];

    pub fn i18n_key(&self) -> &str {
        match self {
            ChatFolder::All => "nav.all_chats",
            ChatFolder::Personal => "nav.personal",
            ChatFolder::Groups => "nav.groups",
            ChatFolder::Channels => "nav.channels",
            ChatFolder::Bots => "nav.bots",
            ChatFolder::Unread => "nav.unread",
            ChatFolder::Archived => "nav.archived",
            ChatFolder::Custom(name) => name.as_str(),
        }
    }

    pub fn matches(&self, d: &DialogItem) -> bool {
        match self {
            ChatFolder::All => !d.archived,
            ChatFolder::Personal => {
                !d.archived && matches!(d.kind, ChatKind::Private | ChatKind::SavedMessages)
            }
            ChatFolder::Groups => !d.archived && d.kind == ChatKind::Group,
            ChatFolder::Channels => !d.archived && d.kind == ChatKind::Channel,
            ChatFolder::Bots => !d.archived && d.kind == ChatKind::Bot,
            ChatFolder::Unread => !d.archived && d.unread_count > 0,
            ChatFolder::Archived => d.archived,
            ChatFolder::Custom(tag) => d.custom_folders.iter().any(|f| f == tag),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogItem {
    pub id: i64,
    pub title: String,
    pub username: Option<String>,
    pub phone: Option<String>,
    pub bio: Option<String>,
    pub kind: ChatKind,
    pub verified: bool,
    pub online: bool,
    pub status_text: String,
    pub member_count: Option<u32>,
    pub unread_count: u32,
    pub pinned: bool,
    pub muted: bool,
    pub archived: bool,
    pub last_message_preview: String,
    pub last_message_sender: Option<String>,
    pub last_message_time: i64,
    pub last_message_outgoing: bool,
    pub last_message_read: bool,
    pub pinned_message_preview: Option<String>,
    pub avatar_initials: String,
    pub avatar_path: Option<PathBuf>,
    pub custom_folders: Vec<String>,
}

impl DialogItem {
    pub fn initials_from_title(title: &str) -> String {
        let mut chars = Vec::new();
        for word in title.split_whitespace().take(2) {
            if let Some(c) = word.chars().next() {
                chars.push(c);
            }
        }
        if chars.is_empty() {
            "T".into()
        } else {
            chars.into_iter().collect::<String>().to_uppercase()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionCount {
    pub emoji: String,
    pub count: u32,
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollOption {
    pub text: String,
    pub votes: u32,
    pub chosen: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MediaAttachment {
    Photo {
        caption_hint: String,
        width: u32,
        height: u32,
        local_path: Option<PathBuf>,
    },
    Animation {
        file_name: String,
        width: u32,
        height: u32,
        duration_secs: u32,
        mime: String,
        local_path: Option<PathBuf>,
    },
    Document {
        file_name: String,
        size_label: String,
        mime: String,
        local_path: Option<PathBuf>,
    },
    VoiceNote {
        duration_secs: u32,
        waveform: Vec<u8>,
        local_path: Option<PathBuf>,
    },
    Sticker {
        emoji: String,
        pack_name: String,
        mime: String,
        local_path: Option<PathBuf>,
    },
    Poll {
        question: String,
        options: Vec<PollOption>,
        total_voters: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: i32,
    pub chat_id: i64,
    pub sender_id: i64,
    pub sender_name: String,
    pub outgoing: bool,
    pub text: String,
    pub timestamp: i64,
    pub edited: bool,
    pub read: bool,
    pub pinned: bool,
    pub silent: bool,
    pub views: Option<u32>,
    pub reply_to_id: Option<i32>,
    pub reply_preview: Option<(String, String)>,
    pub forwarded_from: Option<String>,
    pub media: Option<MediaAttachment>,
    pub reactions: Vec<ReactionCount>,
    pub deleted_in_vault: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub id: i64,
    pub display_name: String,
    pub username: Option<String>,
    pub phone: String,
    pub dc_id: i32,
    pub tl_layer: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthStage {
    /// Not signed in yet — displays the full-screen Telegram Sign-In screen (QR / Phone).
    SignIn,
    /// Optional offline UI preview sandbox.
    Demo,
    /// Establishing MTProto 2.0 encrypted transport to Telegram DC.
    Connecting,
    /// Connected to DC, waiting for user to enter phone or scan QR code.
    AwaitingPhone,
    /// Verification code sent via Telegram app / SMS.
    AwaitingCode { phone: String },
    /// Two-Step Verification (2FA SRP) cloud password required.
    Awaiting2FA { hint: String },
    /// Live scannable QR code login token active.
    AwaitingQr { login_url: String, expires_unix: i64 },
    /// Fully signed in via live Telegram MTProto 2.0!
    Authorized(AccountProfile),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelegramDocRef {
    pub id: i64,
    pub access_hash: i64,
    pub file_reference: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StickerItem {
    pub doc_ref: TelegramDocRef,
    pub emoji: String,
    pub mime: String,
    pub ext: String,
    pub local_path: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StickerPack {
    pub id: i64,
    pub access_hash: i64,
    pub short_name: String,
    pub title: String,
    pub stickers: Vec<StickerItem>,
    pub loaded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedGifItem {
    pub doc_ref: TelegramDocRef,
    pub width: u32,
    pub height: u32,
    pub mime: String,
    pub local_path: Option<PathBuf>,
}

/// Commands sent from UI to the background MTProto actor.
#[derive(Debug, Clone)]
pub enum TelegramCommand {
    Connect {
        api_id: i32,
        api_hash: String,
        session_path: PathBuf,
        media_cache_dir: PathBuf,
        proxy: ProxySettings,
        lang_code: String,
        start_qr: bool,
    },
    RequestLoginCode {
        phone: String,
    },
    SubmitLoginCode {
        code: String,
    },
    Submit2FAPassword {
        password: String,
    },
    StartQrLogin,
    PollQrLogin,
    RefreshDialogs,
    LoadHistory {
        chat_id: i64,
        offset_id: Option<i32>,
        limit: usize,
    },
    SearchGlobal {
        query: String,
    },
    SendMessage {
        chat_id: i64,
        text: String,
        reply_to: Option<i32>,
        silent: bool,
    },
    SendFile {
        chat_id: i64,
        path: PathBuf,
        caption: String,
        silent: bool,
    },
    DownloadDocument {
        chat_id: i64,
        message_id: i32,
        file_name: String,
    },
    EditMessage {
        chat_id: i64,
        message_id: i32,
        new_text: String,
    },
    DeleteMessage {
        chat_id: i64,
        message_id: i32,
        revoke: bool,
    },
    PinMessage {
        chat_id: i64,
        message_id: i32,
    },
    UnpinMessage {
        chat_id: i64,
        message_id: i32,
    },
    ForwardMessage {
        from_chat_id: i64,
        message_id: i32,
        to_chat_id: i64,
    },
    TogglePinDialog {
        chat_id: i64,
        pinned: bool,
    },
    ToggleMuteDialog {
        chat_id: i64,
        muted: bool,
    },
    ToggleArchiveDialog {
        chat_id: i64,
        archived: bool,
    },
    SendReaction {
        chat_id: i64,
        message_id: i32,
        emoji: String,
    },
    MarkRead {
        chat_id: i64,
        ghost_mode: bool,
    },
    LoadStickerPacks,
    LoadStickerPackStickers {
        pack_id: i64,
        access_hash: i64,
    },
    LoadSavedGifs,
    SendStickerOrGif {
        chat_id: i64,
        doc_ref: TelegramDocRef,
        silent: bool,
    },
    InvokeRawPing,
    InvokeRawGetConfig,
    ResolveUsername {
        username: String,
    },
    SignOut,
    Disconnect,
}

/// Events streamed from the MTProto actor back to the UI.
#[derive(Debug, Clone)]
pub enum TelegramEvent {
    AuthStageChanged(AuthStage),
    DialogsLoading,
    DialogsLoaded(Vec<DialogItem>),
    GlobalSearchResults(Vec<DialogItem>),
    HistoryLoading {
        chat_id: i64,
    },
    HistoryLoaded {
        chat_id: i64,
        messages: Vec<ChatMessage>,
        append_older: bool,
        has_more: bool,
    },
    AvatarDownloaded {
        chat_id: i64,
        path: PathBuf,
    },
    MediaDownloaded {
        chat_id: i64,
        message_id: i32,
        path: PathBuf,
    },
    MessageIncoming(ChatMessage),
    MessageEdited(ChatMessage),
    MessageDeleted {
        chat_id: Option<i64>,
        message_ids: Vec<i32>,
    },
    UserStatusChanged {
        user_id: i64,
        online: bool,
        status_text: String,
    },
    ChatTyping {
        chat_id: i64,
        status: String,
    },
    MessagesReadOutbox {
        chat_id: i64,
        max_id: i32,
    },
    StickerPacksLoaded(Vec<StickerPack>),
    StickerPackStickersLoaded {
        pack_id: i64,
        stickers: Vec<StickerItem>,
    },
    PackStickerDownloaded {
        pack_id: i64,
        doc_id: i64,
        path: PathBuf,
    },
    SavedGifsLoaded(Vec<SavedGifItem>),
    SavedGifDownloaded {
        doc_id: i64,
        path: PathBuf,
    },
    RawApiResponse {
        method: String,
        output: String,
    },
    Toast {
        message: String,
        is_error: bool,
    },
}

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
    Document {
        file_name: String,
        size_label: String,
        mime: String,
        local_path: Option<PathBuf>,
    },
    VoiceNote {
        duration_secs: u32,
        waveform: Vec<u8>,
    },
    Sticker {
        emoji: String,
        pack_name: String,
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
    Demo,
    Disconnected,
    Connecting,
    AwaitingPhone,
    AwaitingCode { phone: String },
    Awaiting2FA { hint: String },
    AwaitingQr { login_url: String, expires_unix: i64 },
    Authorized(AccountProfile),
}

/// Commands sent from UI to the background MTProto actor.
#[derive(Debug, Clone)]
pub enum TelegramCommand {
    Connect {
        api_id: i32,
        api_hash: String,
        session_path: PathBuf,
        proxy: ProxySettings,
        lang_code: String,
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
    RefreshDialogs,
    LoadHistory {
        chat_id: i64,
        limit: usize,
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
    SendReaction {
        chat_id: i64,
        message_id: i32,
        emoji: String,
    },
    MarkRead {
        chat_id: i64,
        ghost_mode: bool,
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
    DialogsLoaded(Vec<DialogItem>),
    HistoryLoaded {
        chat_id: i64,
        messages: Vec<ChatMessage>,
    },
    MessageIncoming(ChatMessage),
    MessageEdited(ChatMessage),
    MessageDeleted {
        chat_id: Option<i64>,
        message_ids: Vec<i32>,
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

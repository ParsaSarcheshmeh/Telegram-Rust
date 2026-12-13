//! Complete Elm-architecture Message enum for Telegram-Rust.

use tg_i18n::Language;
use tg_mtproto::{ChatFolder, Country, TelegramDocRef};
use tg_storage::ProxyKind;
use tg_theme::{FolderLayout, MessageDensity, Rgba, ThemePreset, WallpaperStyle};

use crate::views::auth::SignInMethod;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTab {
    Account,
    Appearance,
    Language,
    Privacy,
    Advanced,
    RawApi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfoMediaTab {
    Media,
    Files,
    Links,
    Voice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerTab {
    Emoji,
    Stickers,
    Gifs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextMenuTarget {
    Message(i32),
    Chat(i64),
}

#[derive(Debug, Clone)]
pub enum Message {
    // Tick / MTProto event polling / GPU animations / Window tracking
    PollEvents,
    QrPollTick,
    AnimTick,
    CursorMoved(iced::Point),
    WindowResized(iced::Size),
    VideoFramesDecoded(
        String,
        Result<crate::widgets::media_player::DecodedAnimation, String>,
    ),

    // Right-Click Context Menus, Forward Picker & Media Lightbox
    OpenMessageContextMenu(i32),
    OpenChatContextMenu(i64),
    CloseContextMenu,
    CopyMessageText(i32),
    UnpinMessage(i32),
    OpenForwardModal(i32),
    CloseForwardModal,
    ForwardSearchChanged(String),
    ForwardToChat(i64),
    ToggleMarkUnread(i64),
    InspectChatInfo(i64),
    OpenLightbox {
        key: String,
        title: String,
        caption: String,
        is_animated: bool,
    },
    CloseLightbox,
    PlayVoiceNote(std::path::PathBuf),

    // Navigation & Selection
    SelectFolder(ChatFolder),
    SelectChat(i64),
    SelectGlobalPeer(i64),
    RefreshDialogs,
    LoadOlderMessages,
    DownloadDocument(i32, String),
    SearchChanged(String),
    ToggleChatSearch,
    ChatSearchChanged(String),
    ToggleInfoPanel,
    SelectInfoMediaTab(InfoMediaTab),
    ToggleDrawer,
    OpenSettings(SettingsTab),
    CloseSettings,
    OpenVault,
    CloseVault,
    DismissToast,

    // Chat Composer & Messaging
    ComposerChanged(String),
    SendMessage,
    ToggleSilentSend,
    ToggleEmojiPicker,
    SelectPickerTab(PickerTab),
    InsertEmoji(String),
    SelectStickerPack(i64),
    SendRealDocument(TelegramDocRef),
    RefreshStickersAndGifs,
    AttachFile,
    StartReply(i32),
    CancelReplyOrEdit,
    StartEdit(i32),
    DeleteMessage(i32),
    PinMessage(i32),
    ToggleReaction(i32, String),
    VotePoll(i32, usize),
    ToggleMuteChat(i64),
    TogglePinChat(i64),
    ToggleArchiveChat(i64),
    CreateNewGroup,
    CreateNewChannel,

    // Theme & Deep Customization
    SelectThemePreset(ThemePreset),
    ToggleQuickNightMode,
    SelectAccentColor(Option<Rgba>),
    CustomAccentHexChanged(String),
    ApplyCustomAccentHex,
    BubbleRadiusChanged(f32),
    FontSizeChanged(f32),
    SelectDensity(MessageDensity),
    SelectWallpaper(WallpaperStyle),
    SelectFolderLayout(FolderLayout),
    ImportThemeFile,
    ExportThemeFile,

    // Language & Regional (Persian / English / Global)
    SelectLanguage(Language),
    ToggleJalaliCalendar(bool),
    TogglePersianDigits(bool),
    ToggleAutoRtl(bool),
    ImportLanguagePack,
    ExportLanguagePack,

    // Privacy & Power Features
    ToggleGhostMode(bool),
    ToggleAntiDeleteVault(bool),
    ToggleReadReceipts(bool),
    ToggleTypingStatus(bool),
    ToggleHideSensitiveInfo(bool),

    // Live MTProto Auth & Connection
    SelectSignInMethod(SignInMethod),
    CountrySelected(Country),
    CountryCodeChanged(String),
    ToggleSignInApiFields,
    OpenSignInScreen,
    ApiIdChanged(String),
    ApiHashChanged(String),
    PhoneChanged(String),
    LoginCodeChanged(String),
    Password2FAChanged(String),
    ConnectLiveMtProto,
    ConnectWithQr,
    RequestLoginCode,
    SubmitLoginCode,
    Submit2FAPassword,
    StartQrLogin,
    SwitchToDemoMode,
    SignOutLive,

    // Proxy & Advanced
    SelectProxyKind(ProxyKind),
    ProxyHostChanged(String),
    ProxyPortChanged(String),
    ProxyUserChanged(String),
    ProxyPassChanged(String),
    ApplyProxySettings,
    ClearLocalCache,

    // Raw Telegram TL API Explorer
    RawResolveInputChanged(String),
    InvokeRawPing,
    InvokeRawGetConfig,
    InvokeRawResolve,

    // Built-in GPU E2E visual verification runner (--e2e-capture <dir>)
    E2eTick,
    E2eScreenshotSaved(String, iced::window::Screenshot),
}

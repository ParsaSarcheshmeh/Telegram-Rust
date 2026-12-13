//! Pure-Rust Telegram MTProto 2.0 + Full TL Schema + Demo Sandbox crate.

pub mod demo;
pub mod live;
pub mod phone;
pub mod session;
pub mod types;

/// Direct re-export of Telegram's complete TL schema (`grammers-tl-types`).
pub use grammers_tl_types as tl;

pub use demo::{DemoDataset, build_demo_dataset};
pub use live::spawn_mtproto_actor;
pub use phone::{
    COUNTRIES, Country, detect_country_from_international, find_country_by_code,
    normalize_phone_number,
};
pub use types::{
    AccountProfile, AuthStage, ChatFolder, ChatKind, ChatMessage, DialogItem, MediaAttachment,
    PollOption, ReactionCount, SavedGifItem, StickerItem, StickerPack, TelegramCommand,
    TelegramDocRef, TelegramEvent,
};

/// Active Telegram MTProto TL Schema Layer compiled into this binary.
pub const TL_LAYER: i32 = grammers_tl_types::LAYER;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tl_layer_and_demo_dataset() {
        assert!(TL_LAYER >= 180, "Expected modern Telegram TL layer");
        let demo = build_demo_dataset();
        assert!(!demo.dialogs.is_empty());
        assert!(demo.dialogs.iter().any(|d| d.kind == ChatKind::SavedMessages));
        assert!(demo.dialogs.iter().any(|d| ChatFolder::Groups.matches(d)));
        assert!(demo.dialogs.iter().any(|d| ChatFolder::Channels.matches(d)));
        assert!(demo.dialogs.iter().any(|d| ChatFolder::Archived.matches(d)));
        assert!(demo.histories.contains_key(&2));
    }
}

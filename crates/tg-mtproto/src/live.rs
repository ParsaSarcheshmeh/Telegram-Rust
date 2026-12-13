//! Full Production Live Telegram MTProto 2.0 Engine built on `grammers-client 0.12`.
//!
//! Capabilities:
//! - Full MTProto 2.0 transport with SOCKS5 proxy support and DC migration
//! - Atomic persistent session (`FileSession`) — auto-reconnects on startup
//! - Phone + Code + 2FA SRP Password + Automatic Polling QR Code Login (`auth.exportLoginToken`)
//! - Real Dialogs loading with online statuses, verified badges, read ticks, pinned/archived flags
//! - Background real Profile Photo downloading into `media_cache/avatars/`
//! - Real Message History loading with pagination (`offset_id`), reactions, polls, replies, forwards, voice notes
//! - Automatic background real Photo downloading into `media_cache/photos/` for inline chat rendering
//! - On-demand Document downloading to `~/Downloads/Telegram-Rust/`
//! - Global Telegram peer search (`contacts.search`) to message any user/group/channel/bot
//! - Live MTProto Updates (`NewMessage`, `MessageEdited`, `MessageDeleted`, `UserStatus`, `Typing`, `ReadHistoryOutbox`)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine as _;
use grammers_client::client::{LoginToken, PasswordToken};
use grammers_client::media::Media;
use grammers_client::message::{InputMessage, InputReactions};
use grammers_client::peer::Peer;
use grammers_client::update::Update;
use grammers_client::{Client, SignInError};
use grammers_mtsender::{ConnectionParams, InvocationError, SenderPool, SenderPoolRunner, UpdatesConfiguration};
use grammers_session::Session as _;
use grammers_session::types::PeerRef;
use grammers_tl_types as tl;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::{error, info, warn};

use crate::phone::normalize_digits;
use crate::session::FileSession;
use crate::types::{
    AccountProfile, AuthStage, ChatKind, ChatMessage, DialogItem, MediaAttachment, PollOption,
    ReactionCount, SavedGifItem, StickerItem, StickerPack, TelegramCommand, TelegramDocRef,
    TelegramEvent,
};

struct ActiveConnection {
    client: Client,
    session: Arc<FileSession>,
    api_id: i32,
    api_hash: String,
    media_cache_dir: PathBuf,
    peer_refs: HashMap<i64, PeerRef>,
    login_token: Option<LoginToken>,
    password_token: Option<PasswordToken>,
    runner_task: JoinHandle<()>,
    updates_task: Option<JoinHandle<()>>,
}

/// Spawn the asynchronous MTProto 2.0 actor on the Tokio runtime.
pub fn spawn_mtproto_actor() -> (
    mpsc::UnboundedSender<TelegramCommand>,
    mpsc::UnboundedReceiver<TelegramEvent>,
) {
    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<TelegramCommand>();
    let (evt_tx, evt_rx) = mpsc::unbounded_channel::<TelegramEvent>();

    tokio::spawn(async move {
        let mut active: Option<ActiveConnection> = None;

        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                TelegramCommand::Connect {
                    api_id,
                    api_hash,
                    session_path,
                    media_cache_dir,
                    proxy,
                    lang_code,
                    start_qr,
                } => {
                    if let Some(prev) = active.take() {
                        prev.client.disconnect();
                        prev.runner_task.abort();
                        if let Some(u) = prev.updates_task {
                            u.abort();
                        }
                    }

                    let _ = std::fs::create_dir_all(media_cache_dir.join("avatars"));
                    let _ = std::fs::create_dir_all(media_cache_dir.join("photos"));
                    let _ = std::fs::create_dir_all(media_cache_dir.join("stickers"));
                    let _ = std::fs::create_dir_all(media_cache_dir.join("gifs"));
                    let _ = std::fs::create_dir_all(media_cache_dir.join("voice"));
                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::Connecting));

                    match FileSession::open(&session_path) {
                        Ok(session) => {
                            let session = Arc::new(session);
                            let mut params = ConnectionParams::default();
                            params.device_model = "Telegram-Rust Desktop".into();
                            params.system_version = std::env::consts::OS.into();
                            params.app_version = env!("CARGO_PKG_VERSION").into();
                            params.lang_code = lang_code.clone();
                            params.system_lang_code = lang_code;
                            if let Some(url) = proxy.to_url() {
                                if url.starts_with("socks5://") {
                                    params.proxy_url = Some(url);
                                }
                            }

                            let SenderPool {
                                runner,
                                handle,
                                updates,
                            } = SenderPool::with_configuration(Arc::clone(&session), api_id, params);

                            let client = Client::new(handle);
                            let runner_task = tokio::spawn(async move {
                                let r: SenderPoolRunner = runner;
                                r.run().await;
                            });

                            match client.is_authorized().await {
                                Ok(true) => {
                                    let profile = fetch_me_profile(&client).await;
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::Authorized(profile),
                                    ));
                                    let updates_task =
                                        spawn_update_listener(client.clone(), updates, evt_tx.clone());
                                    let mut conn = ActiveConnection {
                                        client,
                                        session: Arc::clone(&session),
                                        api_id,
                                        api_hash,
                                        media_cache_dir,
                                        peer_refs: HashMap::new(),
                                        login_token: None,
                                        password_token: None,
                                        runner_task,
                                        updates_task: Some(updates_task),
                                    };
                                    load_dialogs_into(&mut conn, &evt_tx).await;
                                    active = Some(conn);
                                }
                                Ok(false) => {
                                    let updates_task =
                                        spawn_update_listener(client.clone(), updates, evt_tx.clone());
                                    let mut conn = ActiveConnection {
                                        client,
                                        session: Arc::clone(&session),
                                        api_id,
                                        api_hash,
                                        media_cache_dir,
                                        peer_refs: HashMap::new(),
                                        login_token: None,
                                        password_token: None,
                                        runner_task,
                                        updates_task: Some(updates_task),
                                    };
                                    if start_qr {
                                        export_qr_login(&mut conn, &evt_tx).await;
                                    } else {
                                        let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                            AuthStage::AwaitingPhone,
                                        ));
                                    }
                                    active = Some(conn);
                                }
                                Err(e) => {
                                    error!("Authorization check failed: {e}");
                                    runner_task.abort();
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!(
                                            "Could not reach Telegram DC ({e}). Check your network or configure a SOCKS5 Proxy."
                                        ),
                                        is_error: true,
                                    });
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::SignIn,
                                    ));
                                }
                            }
                        }
                        Err(e) => {
                            let _ = evt_tx.send(TelegramEvent::Toast {
                                message: format!("Failed to open session file: {e}"),
                                is_error: true,
                            });
                            let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::SignIn));
                        }
                    }
                }

                TelegramCommand::RequestLoginCode { phone } => {
                    if let Some(conn) = active.as_mut() {
                        match conn
                            .client
                            .request_login_code(&phone, &conn.api_hash)
                            .await
                        {
                            Ok(token) => {
                                conn.login_token = Some(token);
                                let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                    AuthStage::AwaitingCode { phone },
                                ));
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: "Login code sent to your Telegram app / SMS!".into(),
                                    is_error: false,
                                });
                            }
                            Err(e) => {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Failed to request code: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    } else {
                        let _ = evt_tx.send(TelegramEvent::Toast {
                            message: "Connect to Telegram first.".into(),
                            is_error: true,
                        });
                    }
                }

                TelegramCommand::SubmitLoginCode { code } => {
                    if let Some(conn) = active.as_mut() {
                        if let Some(token) = conn.login_token.as_ref() {
                            let clean_code: String = normalize_digits(&code)
                                .chars()
                                .filter(|c| c.is_ascii_digit())
                                .collect();
                            match conn.client.sign_in(token, &clean_code).await {
                                Ok(_user) => {
                                    conn.login_token = None;
                                    let profile = fetch_me_profile(&conn.client).await;
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::Authorized(profile),
                                    ));
                                    load_dialogs_into(conn, &evt_tx).await;
                                }
                                Err(SignInError::PasswordRequired(pw_token)) => {
                                    let hint = pw_token.hint().unwrap_or("").to_string();
                                    conn.password_token = Some(pw_token);
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::Awaiting2FA { hint },
                                    ));
                                }
                                Err(SignInError::InvalidCode) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: "Invalid or expired login code. Please check and try again.".into(),
                                        is_error: true,
                                    });
                                }
                                Err(e) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: friendly_sign_in_error(&e),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                    }
                }

                TelegramCommand::Submit2FAPassword { password } => {
                    if password.is_empty() {
                        let _ = evt_tx.send(TelegramEvent::Toast {
                            message: "Please enter your Two-Step Verification password.".into(),
                            is_error: true,
                        });
                        continue;
                    }
                    if let Some(conn) = active.as_mut() {
                        // Always fetch a fresh `account.getPassword` SRP challenge right before
                        // verifying so `SRP_ID_INVALID` (expired or already-used srp_id) never occurs!
                        let fresh_token = match conn
                            .client
                            .invoke(&tl::functions::account::GetPassword {})
                            .await
                        {
                            Ok(tl::enums::account::Password::Password(pw)) => {
                                Ok(PasswordToken::new(pw))
                            }
                            Err(e) => match conn.password_token.take() {
                                Some(existing) => Ok(existing),
                                None => Err(e),
                            },
                        };

                        match fresh_token {
                            Ok(pw_token) => {
                                let hint = pw_token.hint().unwrap_or("").to_string();
                                match conn
                                    .client
                                    .check_password(pw_token, password.as_bytes())
                                    .await
                                {
                                    Ok(_user) => {
                                        conn.password_token = None;
                                        let profile = fetch_me_profile(&conn.client).await;
                                        let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                            AuthStage::Authorized(profile),
                                        ));
                                        load_dialogs_into(conn, &evt_tx).await;
                                    }
                                    Err(SignInError::InvalidPassword(pw_token)) => {
                                        let h = pw_token.hint().unwrap_or(&hint).to_string();
                                        conn.password_token = Some(pw_token);
                                        let _ = evt_tx.send(TelegramEvent::Toast {
                                            message: "Incorrect 2FA cloud password. Please try again.".into(),
                                            is_error: true,
                                        });
                                        let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                            AuthStage::Awaiting2FA { hint: h },
                                        ));
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(TelegramEvent::Toast {
                                            message: friendly_sign_in_error(&e),
                                            is_error: true,
                                        });
                                        let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                            AuthStage::Awaiting2FA { hint },
                                        ));
                                    }
                                }
                            }
                            Err(e) => {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Could not fetch 2FA parameters: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::StartQrLogin | TelegramCommand::PollQrLogin => {
                    if let Some(conn) = active.as_mut() {
                        export_qr_login(conn, &evt_tx).await;
                    }
                }

                TelegramCommand::RefreshDialogs => {
                    if let Some(conn) = active.as_mut() {
                        load_dialogs_into(conn, &evt_tx).await;
                    }
                }

                TelegramCommand::LoadHistory {
                    chat_id,
                    offset_id,
                    limit,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let _ = evt_tx.send(TelegramEvent::HistoryLoading { chat_id });
                            let mut iter = conn.client.iter_messages(peer_ref).limit(limit);
                            if let Some(oid) = offset_id {
                                iter = iter.offset_id(oid);
                            }
                            let mut raw_msgs = Vec::new();
                            while let Ok(Some(m)) = iter.next().await {
                                raw_msgs.push(m);
                            }
                            let has_more = raw_msgs.len() >= limit;
                            let mut converted: Vec<ChatMessage> = raw_msgs
                                .iter()
                                .map(|m| convert_message(chat_id, m, &conn.media_cache_dir))
                                .collect();

                            // Resolve reply previews within the fetched batch
                            let lookup: HashMap<i32, (String, String)> = converted
                                .iter()
                                .map(|m| (m.id, (m.sender_name.clone(), m.text.clone())))
                                .collect();
                            for m in &mut converted {
                                if let Some(rid) = m.reply_to_id {
                                    if let Some(prev) = lookup.get(&rid) {
                                        m.reply_preview = Some(prev.clone());
                                    }
                                }
                            }

                            // Spawn background downloads for photos, stickers, GIFs, and voice notes!
                            for m in &raw_msgs {
                                spawn_media_download_if_needed(
                                    &conn.client,
                                    &evt_tx,
                                    &conn.media_cache_dir,
                                    chat_id,
                                    m,
                                );
                            }

                            converted.reverse();
                            let _ = evt_tx.send(TelegramEvent::HistoryLoaded {
                                chat_id,
                                messages: converted,
                                append_older: offset_id.is_some(),
                                has_more,
                            });
                        }
                    }
                }

                TelegramCommand::SearchGlobal { query } => {
                    if let Some(conn) = active.as_mut() {
                        let q = query.trim().to_string();
                        if q.len() < 2 {
                            continue;
                        }
                        let req = tl::functions::contacts::Search {
                            bots: false,
                            broadcasts: false,
                            q,
                            limit: 15,
                        };
                        if let Ok(tl::enums::contacts::Found::Found(found)) =
                            conn.client.invoke(&req).await
                        {
                            let mut results = Vec::new();
                            for u in found.users {
                                let peer = Peer::User(grammers_client::peer::User::from_raw(
                                    &conn.client,
                                    u,
                                ));
                                if let Some(item) =
                                    register_search_peer(conn, peer).await
                                {
                                    results.push(item);
                                }
                            }
                            for c in found.chats {
                                let peer = Peer::from_raw(&conn.client, c);
                                if let Some(item) =
                                    register_search_peer(conn, peer).await
                                {
                                    results.push(item);
                                }
                            }
                            let _ = evt_tx.send(TelegramEvent::GlobalSearchResults(results));
                        }
                    }
                }

                TelegramCommand::SendMessage {
                    chat_id,
                    text,
                    reply_to,
                    silent,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let input = InputMessage::new()
                                .markdown(&text)
                                .reply_to(reply_to)
                                .silent(silent);
                            match conn.client.send_message(peer_ref, input).await {
                                Ok(sent) => {
                                    let _ = evt_tx.send(TelegramEvent::MessageIncoming(
                                        convert_message(chat_id, &sent, &conn.media_cache_dir),
                                    ));
                                }
                                Err(e) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!("Send failed: {e}"),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                    }
                }

                TelegramCommand::SendFile {
                    chat_id,
                    path,
                    caption,
                    silent,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let _ = evt_tx.send(TelegramEvent::Toast {
                                message: "Uploading file to Telegram...".into(),
                                is_error: false,
                            });
                            match conn.client.upload_file(&path).await {
                                Ok(uploaded) => {
                                    let is_img = matches!(
                                        path.extension()
                                            .and_then(|e| e.to_str())
                                            .map(|s| s.to_lowercase())
                                            .as_deref(),
                                        Some("png" | "jpg" | "jpeg" | "webp")
                                    );
                                    let mut input =
                                        InputMessage::new().text(&caption).silent(silent);
                                    input = if is_img {
                                        input.photo(uploaded)
                                    } else {
                                        input.document(uploaded)
                                    };
                                    match conn.client.send_message(peer_ref, input).await {
                                        Ok(sent) => {
                                            let _ = evt_tx.send(TelegramEvent::MessageIncoming(
                                                convert_message(
                                                    chat_id,
                                                    &sent,
                                                    &conn.media_cache_dir,
                                                ),
                                            ));
                                        }
                                        Err(e) => {
                                            let _ = evt_tx.send(TelegramEvent::Toast {
                                                message: format!("Media send failed: {e}"),
                                                is_error: true,
                                            });
                                        }
                                    }
                                }
                                Err(e) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!("File upload failed: {e}"),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                    }
                }

                TelegramCommand::DownloadDocument {
                    chat_id,
                    message_id,
                    file_name,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let c = conn.client.clone();
                            let tx = evt_tx.clone();
                            let fallback_dir = conn.media_cache_dir.join("downloads");
                            tokio::spawn(async move {
                                let dl_dir = directories::UserDirs::new()
                                    .and_then(|u| u.download_dir().map(|d| d.join("Telegram-Rust")))
                                    .unwrap_or(fallback_dir);
                                let _ = std::fs::create_dir_all(&dl_dir);
                                let safe_name: String = file_name
                                    .chars()
                                    .map(|ch| if ch == '/' || ch == '\\' { '_' } else { ch })
                                    .collect();
                                let dest = dl_dir.join(if safe_name.is_empty() {
                                    format!("file_{message_id}")
                                } else {
                                    safe_name
                                });
                                let _ = tx.send(TelegramEvent::Toast {
                                    message: format!("Downloading {}...", dest.display()),
                                    is_error: false,
                                });
                                if let Ok(msgs) = c.get_messages_by_id(peer_ref, &[message_id]).await
                                {
                                    if let Some(Some(m)) = msgs.into_iter().next() {
                                        if let Some(media) = m.media() {
                                            match c.download_media(&media, &dest).await {
                                                Ok(()) => {
                                                    let _ = tx.send(TelegramEvent::MediaDownloaded {
                                                        chat_id,
                                                        message_id,
                                                        path: dest.clone(),
                                                    });
                                                    let _ = tx.send(TelegramEvent::Toast {
                                                        message: format!(
                                                            "Saved to {}",
                                                            dest.display()
                                                        ),
                                                        is_error: false,
                                                    });
                                                    let _ = std::process::Command::new("xdg-open")
                                                        .arg(&dest)
                                                        .spawn();
                                                }
                                                Err(e) => {
                                                    let _ = tx.send(TelegramEvent::Toast {
                                                        message: format!("Download failed: {e}"),
                                                        is_error: true,
                                                    });
                                                }
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    }
                }

                TelegramCommand::EditMessage {
                    chat_id,
                    message_id,
                    new_text,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let input = InputMessage::new().markdown(&new_text);
                            if let Err(e) =
                                conn.client.edit_message(peer_ref, message_id, input).await
                            {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Edit failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::DeleteMessage {
                    chat_id,
                    message_id,
                    revoke: _,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            if let Err(e) = conn
                                .client
                                .delete_messages(peer_ref, &[message_id])
                                .await
                            {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Delete failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::PinMessage {
                    chat_id,
                    message_id,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            if let Err(e) = conn.client.pin_message(peer_ref, message_id).await {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Pin failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::UnpinMessage {
                    chat_id,
                    message_id,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            if let Err(e) = conn.client.unpin_message(peer_ref, message_id).await {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Unpin failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::ForwardMessage {
                    from_chat_id,
                    message_id,
                    to_chat_id,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let (Some(&src), Some(&dst)) = (
                            conn.peer_refs.get(&from_chat_id),
                            conn.peer_refs.get(&to_chat_id),
                        ) {
                            match conn.client.forward_messages(dst, &[message_id], src).await {
                                Ok(_) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: "Message forwarded!".into(),
                                        is_error: false,
                                    });
                                }
                                Err(e) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!("Forward failed: {e}"),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                    }
                }

                TelegramCommand::TogglePinDialog { chat_id, pinned } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let req = tl::functions::messages::ToggleDialogPin {
                                pinned,
                                peer: tl::enums::InputDialogPeer::Peer(
                                    tl::types::InputDialogPeer {
                                        peer: peer_ref.into(),
                                    },
                                ),
                            };
                            if let Err(e) = conn.client.invoke(&req).await {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Pin chat failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::ToggleMuteDialog { chat_id, muted } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let req = tl::functions::account::UpdateNotifySettings {
                                peer: tl::enums::InputNotifyPeer::Peer(
                                    tl::types::InputNotifyPeer {
                                        peer: peer_ref.into(),
                                    },
                                ),
                                settings: tl::enums::InputPeerNotifySettings::Settings(
                                    tl::types::InputPeerNotifySettings {
                                        show_previews: Some(true),
                                        silent: Some(muted),
                                        mute_until: Some(if muted { i32::MAX } else { 0 }),
                                        sound: None,
                                        stories_muted: None,
                                        stories_hide_sender: None,
                                        stories_sound: None,
                                    },
                                ),
                            };
                            if let Err(e) = conn.client.invoke(&req).await {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Mute toggle failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::ToggleArchiveDialog { chat_id, archived } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let req = tl::functions::folders::EditPeerFolders {
                                folder_peers: vec![tl::enums::InputFolderPeer::Peer(
                                    tl::types::InputFolderPeer {
                                        peer: peer_ref.into(),
                                        folder_id: if archived { 1 } else { 0 },
                                    },
                                )],
                            };
                            if let Err(e) = conn.client.invoke(&req).await {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Archive toggle failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::SendReaction {
                    chat_id,
                    message_id,
                    emoji,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let reactions = InputReactions::emoticon(emoji);
                            if let Err(e) = conn
                                .client
                                .send_reactions(peer_ref, message_id, reactions)
                                .await
                            {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("Reaction failed: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::MarkRead {
                    chat_id,
                    ghost_mode,
                } => {
                    if ghost_mode {
                        continue;
                    }
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let _ = conn.client.mark_as_read(peer_ref).await;
                        }
                    }
                }

                TelegramCommand::LoadStickerPacks => {
                    if let Some(conn) = active.as_ref() {
                        let client = conn.client.clone();
                        let tx = evt_tx.clone();
                        let cache_dir = conn.media_cache_dir.clone();
                        tokio::spawn(async move {
                            let mut packs: Vec<StickerPack> = Vec::new();
                            let mut seen_ids = std::collections::HashSet::new();

                            // 1. User's own installed Telegram sticker packs
                            if let Ok(tl::enums::messages::AllStickers::Stickers(all)) = client
                                .invoke(&tl::functions::messages::GetAllStickers { hash: 0 })
                                .await
                            {
                                for s in all.sets {
                                    let tl::enums::StickerSet::Set(set) = s;
                                    if !set.emojis && !set.masks && seen_ids.insert(set.id) {
                                        packs.push(StickerPack {
                                            id: set.id,
                                            access_hash: set.access_hash,
                                            short_name: set.short_name,
                                            title: set.title,
                                            stickers: Vec::new(),
                                            loaded: false,
                                        });
                                    }
                                }
                            }

                            // 2. Official Telegram Featured Sticker Packs (so every account has official sets!)
                            if let Ok(tl::enums::messages::FeaturedStickers::Stickers(feat)) =
                                client
                                    .invoke(&tl::functions::messages::GetFeaturedStickers {
                                        hash: 0,
                                    })
                                    .await
                            {
                                for covered in feat.sets.into_iter().take(12) {
                                    let tl::enums::StickerSet::Set(set) = covered.set();
                                    if !set.emojis && !set.masks && seen_ids.insert(set.id) {
                                        packs.push(StickerPack {
                                            id: set.id,
                                            access_hash: set.access_hash,
                                            short_name: set.short_name,
                                            title: set.title,
                                            stickers: Vec::new(),
                                            loaded: false,
                                        });
                                    }
                                }
                            }

                            let first_pack = packs.first().map(|p| (p.id, p.access_hash));
                            let _ = tx.send(TelegramEvent::StickerPacksLoaded(packs));

                            if let Some((pid, hash)) = first_pack {
                                fetch_and_download_sticker_pack(
                                    &client,
                                    &tx,
                                    &cache_dir,
                                    pid,
                                    hash,
                                )
                                .await;
                            }
                        });
                    }
                }

                TelegramCommand::LoadStickerPackStickers {
                    pack_id,
                    access_hash,
                } => {
                    if let Some(conn) = active.as_ref() {
                        let client = conn.client.clone();
                        let tx = evt_tx.clone();
                        let cache_dir = conn.media_cache_dir.clone();
                        tokio::spawn(async move {
                            fetch_and_download_sticker_pack(
                                &client,
                                &tx,
                                &cache_dir,
                                pack_id,
                                access_hash,
                            )
                            .await;
                        });
                    }
                }

                TelegramCommand::LoadSavedGifs => {
                    if let Some(conn) = active.as_ref() {
                        let client = conn.client.clone();
                        let tx = evt_tx.clone();
                        let cache_dir = conn.media_cache_dir.clone();
                        tokio::spawn(async move {
                            if let Ok(tl::enums::messages::SavedGifs::Gifs(saved)) = client
                                .invoke(&tl::functions::messages::GetSavedGifs { hash: 0 })
                                .await
                            {
                                let gifs_dir = cache_dir.join("saved_gifs");
                                let _ = std::fs::create_dir_all(&gifs_dir);
                                let mut items = Vec::new();
                                let mut download_jobs: Vec<(i64, tl::enums::Document, PathBuf)> =
                                    Vec::new();

                                for raw_doc in saved.gifs.into_iter().take(24) {
                                    if let tl::enums::Document::Document(ref d) = raw_doc {
                                        let ext = if d.mime_type.contains("gif") {
                                            "gif"
                                        } else {
                                            "mp4"
                                        };
                                        let dest = gifs_dir.join(format!("{}.{ext}", d.id));
                                        let ready = file_non_empty(&dest);
                                        let (mut w, mut h) = (280u32, 180u32);
                                        for attr in &d.attributes {
                                            if let tl::enums::DocumentAttribute::Video(v) = attr {
                                                w = v.w.max(120) as u32;
                                                h = v.h.max(90) as u32;
                                            }
                                        }
                                        items.push(SavedGifItem {
                                            doc_ref: TelegramDocRef {
                                                id: d.id,
                                                access_hash: d.access_hash,
                                                file_reference: d.file_reference.clone(),
                                            },
                                            width: w,
                                            height: h,
                                            mime: d.mime_type.clone(),
                                            local_path: if ready { Some(dest.clone()) } else { None },
                                        });
                                        if !ready && d.size <= 10 * 1024 * 1024 {
                                            download_jobs.push((d.id, raw_doc, dest));
                                        }
                                    }
                                }

                                let _ = tx.send(TelegramEvent::SavedGifsLoaded(items));

                                for (doc_id, raw_doc, dest) in download_jobs {
                                    let doc = grammers_client::media::Document::from_raw_media(
                                        tl::types::MessageMediaDocument {
                                            nopremium: false,
                                            spoiler: false,
                                            video: false,
                                            round: false,
                                            voice: false,
                                            document: Some(raw_doc),
                                            alt_documents: None,
                                            video_cover: None,
                                            video_timestamp: None,
                                            ttl_seconds: None,
                                        },
                                    );
                                    if client.download_media(&doc, &dest).await.is_ok()
                                        && file_non_empty(&dest)
                                    {
                                        let _ = tx.send(TelegramEvent::SavedGifDownloaded {
                                            doc_id,
                                            path: dest,
                                        });
                                    }
                                }
                            }
                        });
                    }
                }

                TelegramCommand::SendStickerOrGif {
                    chat_id,
                    doc_ref,
                    silent,
                } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let random_id = chrono::Utc::now()
                                .timestamp_nanos_opt()
                                .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
                            let req = tl::functions::messages::SendMedia {
                                silent,
                                background: false,
                                clear_draft: false,
                                noforwards: false,
                                update_stickersets_order: true,
                                invert_media: false,
                                allow_paid_floodskip: false,
                                peer: peer_ref.into(),
                                reply_to: None,
                                media: tl::enums::InputMedia::Document(
                                    tl::types::InputMediaDocument {
                                        spoiler: false,
                                        id: tl::enums::InputDocument::Document(
                                            tl::types::InputDocument {
                                                id: doc_ref.id,
                                                access_hash: doc_ref.access_hash,
                                                file_reference: doc_ref.file_reference,
                                            },
                                        ),
                                        video_cover: None,
                                        video_timestamp: None,
                                        ttl_seconds: None,
                                        query: None,
                                    },
                                ),
                                message: String::new(),
                                random_id,
                                reply_markup: None,
                                entities: None,
                                schedule_date: None,
                                schedule_repeat_period: None,
                                send_as: None,
                                quick_reply_shortcut: None,
                                effect: None,
                                allow_paid_stars: None,
                                suggested_post: None,
                            };
                            match conn.client.invoke(&req).await {
                                Ok(_) => {
                                    // Immediately fetch the newly sent sticker/GIF so it renders instantaneously in chat!
                                    let mut iter = conn.client.iter_messages(peer_ref).limit(1);
                                    if let Ok(Some(sent)) = iter.next().await {
                                        spawn_media_download_if_needed(
                                            &conn.client,
                                            &evt_tx,
                                            &conn.media_cache_dir,
                                            chat_id,
                                            &sent,
                                        );
                                        let _ = evt_tx.send(TelegramEvent::MessageIncoming(
                                            convert_message(chat_id, &sent, &conn.media_cache_dir),
                                        ));
                                    }
                                }
                                Err(e) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!("Send sticker/GIF failed: {e}"),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                    }
                }

                TelegramCommand::InvokeRawPing => {
                    if let Some(conn) = active.as_ref() {
                        let ping = tl::functions::Ping {
                            ping_id: chrono::Utc::now().timestamp_millis(),
                        };
                        let res = match conn.client.invoke(&ping).await {
                            Ok(pong) => format!("{pong:#?}"),
                            Err(e) => format!("Error: {e}"),
                        };
                        let _ = evt_tx.send(TelegramEvent::RawApiResponse {
                            method: "ping".into(),
                            output: res,
                        });
                    } else {
                        let _ = evt_tx.send(TelegramEvent::RawApiResponse {
                            method: "ping".into(),
                            output: format!(
                                "Sign into a live Telegram account first.\nCompiled TL Schema Layer: {}",
                                tl::LAYER
                            ),
                        });
                    }
                }

                TelegramCommand::InvokeRawGetConfig => {
                    if let Some(conn) = active.as_ref() {
                        let req = tl::functions::help::GetConfig {};
                        let res = match conn.client.invoke(&req).await {
                            Ok(cfg) => format!("{cfg:#?}"),
                            Err(e) => format!("Error: {e}"),
                        };
                        let _ = evt_tx.send(TelegramEvent::RawApiResponse {
                            method: "help.getConfig".into(),
                            output: res,
                        });
                    } else {
                        let _ = evt_tx.send(TelegramEvent::RawApiResponse {
                            method: "help.getConfig".into(),
                            output: "Sign into a live Telegram account first.".into(),
                        });
                    }
                }

                TelegramCommand::ResolveUsername { username } => {
                    if let Some(conn) = active.as_mut() {
                        let clean = username.trim().trim_start_matches('@');
                        let res = match conn.client.resolve_username(clean).await {
                            Ok(Some(peer)) => {
                                let summary = format!(
                                    "Resolved @{clean}\nID: {:?}\nName: {}\nUsername: {:?}",
                                    peer.id(),
                                    peer.name().unwrap_or("(unnamed)"),
                                    peer.username()
                                );
                                if let Some(item) = register_search_peer(conn, peer).await {
                                    let _ = evt_tx
                                        .send(TelegramEvent::GlobalSearchResults(vec![item]));
                                }
                                summary
                            }
                            Ok(None) => format!("Username @{clean} not found"),
                            Err(e) => format!("Error: {e}"),
                        };
                        let _ = evt_tx.send(TelegramEvent::RawApiResponse {
                            method: format!("contacts.resolveUsername(@{clean})"),
                            output: res,
                        });
                    } else {
                        let _ = evt_tx.send(TelegramEvent::RawApiResponse {
                            method: "contacts.resolveUsername".into(),
                            output: "Sign into a live Telegram account first.".into(),
                        });
                    }
                }

                TelegramCommand::SignOut => {
                    if let Some(conn) = active.take() {
                        let _ = conn.client.sign_out().await;
                        conn.client.disconnect();
                        conn.runner_task.abort();
                        if let Some(u) = conn.updates_task {
                            u.abort();
                        }
                    }
                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::SignIn));
                }

                TelegramCommand::Disconnect => {
                    if let Some(conn) = active.take() {
                        conn.client.disconnect();
                        conn.runner_task.abort();
                        if let Some(u) = conn.updates_task {
                            u.abort();
                        }
                    }
                }
            }
        }
    });

    (cmd_tx, evt_rx)
}

async fn export_qr_login(
    conn: &mut ActiveConnection,
    evt_tx: &mpsc::UnboundedSender<TelegramEvent>,
) {
    let req = tl::functions::auth::ExportLoginToken {
        api_id: conn.api_id,
        api_hash: conn.api_hash.clone(),
        except_ids: vec![],
    };
    match conn.client.invoke(&req).await {
        Ok(tl::enums::auth::LoginToken::Token(tok)) => {
            let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&tok.token);
            let login_url = format!("tg://login?token={encoded}");
            let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::AwaitingQr {
                login_url,
                expires_unix: tok.expires as i64,
            }));
        }
        Ok(tl::enums::auth::LoginToken::Success(_)) => {
            let profile = fetch_me_profile(&conn.client).await;
            let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::Authorized(
                profile,
            )));
            load_dialogs_into(conn, evt_tx).await;
        }
        Ok(tl::enums::auth::LoginToken::MigrateTo(mig)) => {
            // Migrate home_dc_id FIRST so subsequent GetPassword / CheckPassword / GetDialogs hit the right DC!
            let _ = conn.session.set_home_dc_id(mig.dc_id).await;
            let import = tl::functions::auth::ImportLoginToken { token: mig.token };
            match conn.client.invoke_in_dc(mig.dc_id, &import).await {
                Ok(_) => {
                    let profile = fetch_me_profile(&conn.client).await;
                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::Authorized(
                        profile,
                    )));
                    load_dialogs_into(conn, evt_tx).await;
                }
                Err(InvocationError::Rpc(rpc)) if rpc.name == "SESSION_PASSWORD_NEEDED" => {
                    prompt_2fa_after_qr(conn, evt_tx).await;
                }
                Err(e) => {
                    let _ = evt_tx.send(TelegramEvent::Toast {
                        message: format!("QR DC migrate error: {e}"),
                        is_error: true,
                    });
                }
            }
        }
        Err(InvocationError::Rpc(rpc)) if rpc.name == "SESSION_PASSWORD_NEEDED" => {
            prompt_2fa_after_qr(conn, evt_tx).await;
        }
        Err(e) => {
            let _ = evt_tx.send(TelegramEvent::Toast {
                message: format!("QR login error: {e}"),
                is_error: true,
            });
        }
    }
}

async fn prompt_2fa_after_qr(
    conn: &mut ActiveConnection,
    evt_tx: &mpsc::UnboundedSender<TelegramEvent>,
) {
    match conn
        .client
        .invoke(&tl::functions::account::GetPassword {})
        .await
    {
        Ok(tl::enums::account::Password::Password(pw)) => {
            let hint = pw.hint.clone().unwrap_or_default();
            conn.password_token = Some(PasswordToken::new(pw));
            let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::Awaiting2FA {
                hint,
            }));
        }
        Err(e) => {
            let _ = evt_tx.send(TelegramEvent::Toast {
                message: format!("Failed to fetch 2FA info: {e}"),
                is_error: true,
            });
        }
    }
}

async fn register_search_peer(conn: &mut ActiveConnection, peer: Peer) -> Option<DialogItem> {
    let id = peer.id().bare_id()?;
    if let Ok(Some(pref)) = peer.to_ref().await {
        conn.peer_refs.insert(id, pref);
    }
    let (kind, verified, online, status_text, phone) = extract_peer_meta(&peer);
    let title = peer.name().unwrap_or("Unknown").to_string();
    let avatar_file = conn.media_cache_dir.join("avatars").join(format!("{id}.jpg"));
    let avatar_path = if avatar_file.exists() {
        Some(avatar_file)
    } else {
        None
    };
    Some(DialogItem {
        id,
        avatar_initials: DialogItem::initials_from_title(&title),
        avatar_path,
        title,
        username: peer.username().map(ToString::to_string),
        phone,
        bio: None,
        kind,
        verified,
        online,
        status_text,
        member_count: None,
        unread_count: 0,
        pinned: false,
        muted: false,
        archived: false,
        last_message_preview: peer
            .username()
            .map(|u| format!("@{u}"))
            .unwrap_or_default(),
        last_message_sender: None,
        last_message_time: chrono::Utc::now().timestamp(),
        last_message_outgoing: false,
        last_message_read: true,
        pinned_message_preview: None,
        custom_folders: vec![],
    })
}

async fn fetch_me_profile(client: &Client) -> AccountProfile {
    match client.get_me().await {
        Ok(me) => AccountProfile {
            id: me.id().bare_id().unwrap_or(0),
            display_name: me.full_name(),
            username: me.username().map(ToString::to_string),
            // Privacy-first: never expose user's raw phone number in UI state
            phone: String::new(),
            dc_id: 2,
            tl_layer: tl::LAYER,
        },
        Err(_) => AccountProfile {
            id: 0,
            display_name: "Telegram User".into(),
            username: None,
            phone: String::new(),
            dc_id: 2,
            tl_layer: tl::LAYER,
        },
    }
}

fn extract_peer_meta(peer: &Peer) -> (ChatKind, bool, bool, String, Option<String>) {
    match peer {
        Peer::User(u) => {
            let kind = if u.is_self() {
                ChatKind::SavedMessages
            } else if u.is_bot() {
                ChatKind::Bot
            } else {
                ChatKind::Private
            };
            let (online, status) = if u.is_self() {
                (true, "cloud storage".into())
            } else if u.is_bot() {
                (true, "bot".into())
            } else {
                format_user_status(u.status())
            };
            (
                kind,
                u.verified(),
                online,
                status,
                None,
            )
        }
        Peer::Group(_) => (ChatKind::Group, false, false, "group".into(), None),
        Peer::Channel(_) => (ChatKind::Channel, false, false, "channel".into(), None),
        Peer::Community(_) => (ChatKind::Group, false, false, "community".into(), None),
    }
}

fn format_user_status(status: &tl::enums::UserStatus) -> (bool, String) {
    match status {
        tl::enums::UserStatus::Online(_) => (true, "online".into()),
        tl::enums::UserStatus::Recently(_) => (false, "last seen recently".into()),
        tl::enums::UserStatus::LastWeek(_) => (false, "last seen within a week".into()),
        tl::enums::UserStatus::LastMonth(_) => (false, "last seen within a month".into()),
        tl::enums::UserStatus::Offline(_) | tl::enums::UserStatus::Empty => {
            (false, "offline".into())
        }
    }
}

async fn load_dialogs_into(
    conn: &mut ActiveConnection,
    evt_tx: &mpsc::UnboundedSender<TelegramEvent>,
) {
    let _ = evt_tx.send(TelegramEvent::DialogsLoading);
    let mut iter = conn.client.iter_dialogs().limit(100);
    let mut list = Vec::new();
    let mut avatar_jobs: Vec<(i64, Peer)> = Vec::new();
    let avatars_dir = conn.media_cache_dir.join("avatars");

    while let Ok(Some(dialog)) = iter.next().await {
        let peer = &dialog.peer;
        let id = peer.id().bare_id().unwrap_or(0);
        if let Ok(Some(pref)) = peer.to_ref().await {
            conn.peer_refs.insert(id, pref);
        }

        let (kind, verified, online, status_text, phone) = extract_peer_meta(peer);
        let title = if kind == ChatKind::SavedMessages {
            "Saved Messages".to_string()
        } else {
            peer.name().unwrap_or("Unknown").to_string()
        };

        let (unread_count, pinned, archived, muted, read_outbox_max_id) = match &dialog.raw {
            tl::enums::Dialog::Dialog(d) => {
                let tl::enums::PeerNotifySettings::Settings(ns) = &d.notify_settings;
                let now_ts = chrono::Utc::now().timestamp();
                let is_muted = ns.silent == Some(true)
                    || ns.mute_until.map(|t| (t as i64) > now_ts).unwrap_or(false);
                (
                    d.unread_count.max(0) as u32,
                    d.pinned,
                    d.folder_id == Some(1),
                    is_muted,
                    d.read_outbox_max_id,
                )
            }
            _ => (0, false, false, false, 0),
        };

        let (preview, ts, outgoing, read) = if let Some(m) = &dialog.last_message {
            let txt = if m.text().is_empty() {
                match m.media() {
                    Some(Media::Photo(_)) => "Photo".into(),
                    Some(Media::Sticker(s)) => format!("{} Sticker", s.emoji()),
                    Some(Media::Document(d)) => {
                        d.name().unwrap_or("Document").to_string()
                    }
                    Some(Media::Poll(_)) => "Poll".into(),
                    _ => "Message".into(),
                }
            } else {
                m.text().to_string()
            };
            (
                txt,
                m.date().as_second(),
                m.outgoing(),
                m.id() <= read_outbox_max_id,
            )
        } else {
            (String::new(), 0, false, true)
        };

        let avatar_file = avatars_dir.join(format!("{id}.jpg"));
        let avatar_path = if avatar_file.exists() {
            Some(avatar_file)
        } else {
            if avatar_jobs.len() < 35 && kind != ChatKind::SavedMessages {
                avatar_jobs.push((id, peer.clone()));
            }
            None
        };

        list.push(DialogItem {
            id,
            avatar_initials: DialogItem::initials_from_title(&title),
            avatar_path,
            title,
            username: peer.username().map(ToString::to_string),
            phone,
            bio: None,
            kind,
            verified,
            online,
            status_text,
            member_count: None,
            unread_count,
            pinned,
            muted,
            archived,
            last_message_preview: preview,
            last_message_sender: None,
            last_message_time: ts,
            last_message_outgoing: outgoing,
            last_message_read: read,
            pinned_message_preview: None,
            custom_folders: vec![],
        });
    }

    info!("Loaded {} live Telegram dialogs", list.len());
    let _ = evt_tx.send(TelegramEvent::DialogsLoaded(list));

    // Download profile avatars in a lightweight sequential background task
    if !avatar_jobs.is_empty() {
        let client = conn.client.clone();
        let tx = evt_tx.clone();
        tokio::spawn(async move {
            for (chat_id, peer) in avatar_jobs {
                if let Ok(Some(photo)) = peer.photo(false).await {
                    let dest = avatars_dir.join(format!("{chat_id}.jpg"));
                    if client.download_media(&photo, &dest).await.is_ok() {
                        let _ = tx.send(TelegramEvent::AvatarDownloaded {
                            chat_id,
                            path: dest,
                        });
                    }
                }
            }
        });
    }
}

fn spawn_update_listener(
    client: Client,
    updates_rx: mpsc::Receiver<grammers_session::updates::UpdatesLike>,
    evt_tx: mpsc::UnboundedSender<TelegramEvent>,
) -> JoinHandle<()> {
    let media_cache_dir = tg_storage::LocalStore::default_data_dir().join("media_cache");
    tokio::spawn(async move {
        let cfg = UpdatesConfiguration {
            catch_up: true,
            ..Default::default()
        };
        match client.stream_updates(updates_rx, cfg).await {
            Ok(mut stream) => {
                while let Ok(update) = stream.next().await {
                    match update {
                        Update::NewMessage(m) => {
                            let chat_id = m.peer_id().bare_id().unwrap_or(0);
                            spawn_media_download_if_needed(
                                &client,
                                &evt_tx,
                                &media_cache_dir,
                                chat_id,
                                &m,
                            );
                            let _ = evt_tx.send(TelegramEvent::MessageIncoming(convert_message(
                                chat_id,
                                &m,
                                &media_cache_dir,
                            )));
                        }
                        Update::MessageEdited(m) => {
                            let chat_id = m.peer_id().bare_id().unwrap_or(0);
                            let _ = evt_tx.send(TelegramEvent::MessageEdited(convert_message(
                                chat_id,
                                &m,
                                &media_cache_dir,
                            )));
                        }
                        Update::MessageDeleted(del) => {
                            let _ = evt_tx.send(TelegramEvent::MessageDeleted {
                                chat_id: del.channel_id(),
                                message_ids: del.messages().to_vec(),
                            });
                        }
                        Update::Raw(raw) => match raw.raw {
                            tl::enums::Update::UserStatus(u) => {
                                let (online, status_text) = format_user_status(&u.status);
                                let _ = evt_tx.send(TelegramEvent::UserStatusChanged {
                                    user_id: u.user_id,
                                    online,
                                    status_text,
                                });
                            }
                            tl::enums::Update::UserTyping(u) => {
                                let _ = evt_tx.send(TelegramEvent::ChatTyping {
                                    chat_id: u.user_id,
                                    status: "typing...".into(),
                                });
                            }
                            tl::enums::Update::ReadHistoryOutbox(r) => {
                                let cid = match r.peer {
                                    tl::enums::Peer::User(u) => u.user_id,
                                    tl::enums::Peer::Chat(c) => c.chat_id,
                                    tl::enums::Peer::Channel(c) => c.channel_id,
                                };
                                let _ = evt_tx.send(TelegramEvent::MessagesReadOutbox {
                                    chat_id: cid,
                                    max_id: r.max_id,
                                });
                            }
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
            Err(e) => {
                warn!("Update stream stopped: {e}");
            }
        }
    })
}

fn convert_message(
    chat_id: i64,
    m: &grammers_client::message::Message,
    media_cache_dir: &std::path::Path,
) -> ChatMessage {
    let sender_id = m.sender_id().and_then(|p| p.bare_id()).unwrap_or(0);
    let sender_name = m
        .sender()
        .and_then(|p| p.name())
        .unwrap_or("User")
        .to_string();

    let msg_id = m.id();
    let media = m.media().and_then(|med| match med {
        Media::Photo(_) => {
            let cached = media_cache_dir
                .join("photos")
                .join(format!("{chat_id}_{msg_id}.jpg"));
            Some(MediaAttachment::Photo {
                caption_hint: "Photo".into(),
                width: 800,
                height: 600,
                local_path: if file_non_empty(&cached) {
                    Some(cached)
                } else {
                    None
                },
            })
        }
        Media::Document(doc) => {
            let mime = doc.mime_type().unwrap_or("application/octet-stream");
            let file_name = doc
                .name()
                .filter(|n| !n.is_empty())
                .unwrap_or("document")
                .to_string();

            // 1. Animated GIF / Telegram MP4 loop
            if is_animated_doc(&m.raw, mime) {
                let (width, height, duration_secs) = extract_video_meta(&m.raw);
                let ext = if mime.contains("gif") { "gif" } else { "mp4" };
                let cached = media_cache_dir
                    .join("gifs")
                    .join(format!("{chat_id}_{msg_id}.{ext}"));
                return Some(MediaAttachment::Animation {
                    file_name,
                    width,
                    height,
                    duration_secs,
                    mime: mime.to_string(),
                    local_path: if file_non_empty(&cached) {
                    Some(cached)
                } else {
                    None
                },
                });
            }

            // 2. Voice notes via raw DocumentAttributeAudio
            if let tl::enums::Message::Message(raw_m) = &m.raw {
                if let Some(tl::enums::MessageMedia::Document(md)) = &raw_m.media {
                    if let Some(tl::enums::Document::Document(d)) = &md.document {
                        for attr in &d.attributes {
                            if let tl::enums::DocumentAttribute::Audio(audio) = attr {
                                if audio.voice {
                                    let wf: Vec<u8> = audio
                                        .waveform
                                        .as_deref()
                                        .map(|w| w.iter().take(24).map(|b| (*b % 20) + 4).collect())
                                        .unwrap_or_else(|| {
                                            vec![6, 12, 18, 14, 9, 17, 21, 13, 8, 15, 11, 7]
                                        });
                                    let cached = media_cache_dir
                                        .join("voice")
                                        .join(format!("{chat_id}_{msg_id}.ogg"));
                                    return Some(MediaAttachment::VoiceNote {
                                        duration_secs: audio.duration.max(1) as u32,
                                        waveform: wf,
                                        local_path: if cached.exists() {
                                            Some(cached)
                                        } else {
                                            None
                                        },
                                    });
                                }
                            }
                        }
                    }
                }
            }

            Some(MediaAttachment::Document {
                file_name,
                size_label: format_bytes(doc.size().unwrap_or(0) as u64),
                mime: mime.into(),
                local_path: None,
            })
        }
        Media::Sticker(st) => {
            let mime = st.document.mime_type().unwrap_or("image/webp").to_string();
            let name = st.document.name().unwrap_or("");
            let ext = sticker_ext(&mime, name, st.is_animated());
            let cached = media_cache_dir
                .join("stickers")
                .join(format!("{chat_id}_{msg_id}.{ext}"));
            Some(MediaAttachment::Sticker {
                emoji: st.emoji().to_string(),
                pack_name: "Sticker".into(),
                mime,
                local_path: if file_non_empty(&cached) {
                    Some(cached)
                } else {
                    None
                },
            })
        }
        Media::Poll(poll) => {
            let p = &poll.raw;
            let tl::enums::TextWithEntities::Entities(q) = &p.question;
            let poll_results = if let tl::enums::Message::Message(raw_m) = &m.raw {
                if let Some(tl::enums::MessageMedia::Poll(mp)) = &raw_m.media {
                    let tl::enums::PollResults::Results(res) = &mp.results;
                    Some(res)
                } else {
                    None
                }
            } else {
                None
            };
            let total_voters = poll_results
                .and_then(|r| r.total_voters)
                .unwrap_or(0)
                .max(0) as u32;
            let options = p
                .answers
                .iter()
                .filter_map(|a| {
                    let tl::enums::PollAnswer::Answer(ans) = a else {
                        return None;
                    };
                    let tl::enums::TextWithEntities::Entities(at) = &ans.text;
                    let (votes, chosen) = poll_results
                        .and_then(|res| res.results.as_deref())
                        .and_then(|list| {
                            list.iter().find_map(|v| {
                                let tl::enums::PollAnswerVoters::Voters(vr) = v;
                                if vr.option == ans.option {
                                    Some((vr.voters.unwrap_or(0).max(0) as u32, vr.chosen))
                                } else {
                                    None
                                }
                            })
                        })
                        .unwrap_or((0, false));
                    Some(PollOption {
                        text: at.text.clone(),
                        votes,
                        chosen,
                    })
                })
                .collect();
            Some(MediaAttachment::Poll {
                question: q.text.clone(),
                options,
                total_voters,
            })
        }
        _ => None,
    });

    // Extract real reactions & forward header from raw TL Message
    let mut reactions = Vec::new();
    let mut forwarded_from = None;
    if let tl::enums::Message::Message(raw_m) = &m.raw {
        if let Some(tl::enums::MessageReactions::Reactions(rx)) = &raw_m.reactions {
            for r in &rx.results {
                let tl::enums::ReactionCount::Count(rc) = r;
                if let tl::enums::Reaction::Emoji(em) = &rc.reaction {
                    reactions.push(ReactionCount {
                        emoji: em.emoticon.clone(),
                        count: rc.count.max(0) as u32,
                        chosen: rc.chosen_order.is_some(),
                    });
                }
            }
        }
        if let Some(tl::enums::MessageFwdHeader::Header(fwd)) = &raw_m.fwd_from {
            forwarded_from = fwd
                .from_name
                .clone()
                .or_else(|| fwd.post_author.clone())
                .or_else(|| Some("Forwarded".into()));
        }
    }

    ChatMessage {
        id: msg_id,
        chat_id,
        sender_id,
        sender_name,
        outgoing: m.outgoing(),
        text: m.text().to_string(),
        timestamp: m.date().as_second(),
        edited: m.edit_date().is_some(),
        read: !m.media_unread(),
        pinned: m.pinned(),
        silent: m.silent(),
        views: m.view_count().map(|v| v.max(0) as u32),
        reply_to_id: m.reply_to_message_id(),
        reply_preview: None,
        forwarded_from,
        media,
        reactions,
        deleted_in_vault: false,
    }
}

fn friendly_sign_in_error(err: &SignInError) -> String {
    match err {
        SignInError::InvalidCode => "Invalid verification code.".into(),
        SignInError::InvalidPassword(_) => "Incorrect Two-Step Verification password.".into(),
        SignInError::SignUpRequired => {
            "This number is not registered on Telegram. Please sign up on Telegram Mobile first."
                .into()
        }
        SignInError::PasswordRequired(_) => "Two-Step Verification password required.".into(),
        SignInError::Other(InvocationError::Rpc(rpc)) => match rpc.name.as_str() {
            "PASSWORD_HASH_INVALID" => "Incorrect Two-Step Verification password.".into(),
            "SRP_ID_INVALID" => "Password session expired. Please click Unlock again.".into(),
            "PHONE_CODE_EXPIRED" => "Verification code expired. Request a new code.".into(),
            "PHONE_CODE_INVALID" => "Invalid verification code.".into(),
            "FLOOD_WAIT" => format!(
                "Too many attempts. Please wait {} seconds before retrying.",
                rpc.value.unwrap_or(60)
            ),
            "SESSION_PASSWORD_NEEDED" => "Two-Step Verification password required.".into(),
            other => format!("Telegram auth error ({other})"),
        },
        SignInError::Other(e) => format!("Connection error: {e}"),
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn is_animated_doc(raw: &tl::enums::Message, mime: &str) -> bool {
    if mime.eq_ignore_ascii_case("image/gif") {
        return true;
    }
    if let tl::enums::Message::Message(raw_m) = raw {
        if let Some(tl::enums::MessageMedia::Document(md)) = &raw_m.media {
            if let Some(tl::enums::Document::Document(d)) = &md.document {
                for attr in &d.attributes {
                    if matches!(attr, tl::enums::DocumentAttribute::Animated) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn is_voice_doc(raw: &tl::enums::Message) -> bool {
    if let tl::enums::Message::Message(raw_m) = raw {
        if let Some(tl::enums::MessageMedia::Document(md)) = &raw_m.media {
            if let Some(tl::enums::Document::Document(d)) = &md.document {
                for attr in &d.attributes {
                    if let tl::enums::DocumentAttribute::Audio(a) = attr {
                        if a.voice {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn extract_video_meta(raw: &tl::enums::Message) -> (u32, u32, u32) {
    if let tl::enums::Message::Message(raw_m) = raw {
        if let Some(tl::enums::MessageMedia::Document(md)) = &raw_m.media {
            if let Some(tl::enums::Document::Document(d)) = &md.document {
                for attr in &d.attributes {
                    match attr {
                        tl::enums::DocumentAttribute::Video(v) => {
                            return (
                                v.w.max(120) as u32,
                                v.h.max(90) as u32,
                                v.duration.max(1.0) as u32,
                            );
                        }
                        tl::enums::DocumentAttribute::ImageSize(sz) => {
                            return (sz.w.max(120) as u32, sz.h.max(90) as u32, 2);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    (320, 240, 2)
}

fn file_non_empty(path: &std::path::Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.len() > 0)
        .unwrap_or(false)
}

fn sticker_ext(mime: &str, name: &str, is_animated: bool) -> &'static str {
    let lower_name = name.to_lowercase();
    if mime.contains("webm") || lower_name.ends_with(".webm") {
        "webm"
    } else if mime.contains("tgsticker") || lower_name.ends_with(".tgs") || is_animated {
        "tgs"
    } else {
        "webp"
    }
}

async fn fetch_and_download_sticker_pack(
    client: &Client,
    tx: &mpsc::UnboundedSender<TelegramEvent>,
    cache_dir: &std::path::Path,
    pack_id: i64,
    access_hash: i64,
) {
    let req = tl::functions::messages::GetStickerSet {
        stickerset: tl::enums::InputStickerSet::Id(tl::types::InputStickerSetId {
            id: pack_id,
            access_hash,
        }),
        hash: 0,
    };
    let Ok(tl::enums::messages::StickerSet::Set(ss)) = client.invoke(&req).await else {
        return;
    };

    let pack_dir = cache_dir.join("sticker_packs").join(pack_id.to_string());
    let _ = std::fs::create_dir_all(&pack_dir);

    let mut stickers = Vec::new();
    let mut download_jobs: Vec<(i64, tl::enums::Document, PathBuf)> = Vec::new();

    for raw_doc in ss.documents.into_iter().take(28) {
        if let tl::enums::Document::Document(ref d) = raw_doc {
            let mut emoji = String::new();
            let mut file_name = String::new();
            let mut animated = false;
            for attr in &d.attributes {
                match attr {
                    tl::enums::DocumentAttribute::Sticker(st) => emoji = st.alt.clone(),
                    tl::enums::DocumentAttribute::Filename(f) => file_name = f.file_name.clone(),
                    tl::enums::DocumentAttribute::Animated => animated = true,
                    _ => {}
                }
            }
            let ext = sticker_ext(&d.mime_type, &file_name, animated);
            let dest = pack_dir.join(format!("{}.{ext}", d.id));
            let ready = file_non_empty(&dest);
            stickers.push(StickerItem {
                doc_ref: TelegramDocRef {
                    id: d.id,
                    access_hash: d.access_hash,
                    file_reference: d.file_reference.clone(),
                },
                emoji,
                mime: d.mime_type.clone(),
                ext: ext.to_string(),
                local_path: if ready { Some(dest.clone()) } else { None },
            });
            if !ready && d.size <= 4 * 1024 * 1024 {
                download_jobs.push((d.id, raw_doc, dest));
            }
        }
    }

    let _ = tx.send(TelegramEvent::StickerPackStickersLoaded { pack_id, stickers });

    for (doc_id, raw_doc, dest) in download_jobs {
        let doc = grammers_client::media::Document::from_raw_media(
            tl::types::MessageMediaDocument {
                nopremium: false,
                spoiler: false,
                video: false,
                round: false,
                voice: false,
                document: Some(raw_doc),
                alt_documents: None,
                video_cover: None,
                video_timestamp: None,
                ttl_seconds: None,
            },
        );
        if client.download_media(&doc, &dest).await.is_ok() && file_non_empty(&dest) {
            let _ = tx.send(TelegramEvent::PackStickerDownloaded {
                pack_id,
                doc_id,
                path: dest,
            });
        }
    }
}

fn spawn_media_download_if_needed(
    client: &Client,
    evt_tx: &mpsc::UnboundedSender<TelegramEvent>,
    media_cache_dir: &std::path::Path,
    chat_id: i64,
    m: &grammers_client::message::Message,
) {
    let msg_id = m.id();
    match m.media() {
        Some(Media::Photo(photo)) => {
            let dir = media_cache_dir.join("photos");
            let _ = std::fs::create_dir_all(&dir);
            let dest = dir.join(format!("{chat_id}_{msg_id}.jpg"));
            if !file_non_empty(&dest) {
                let c = client.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    if c.download_media(&photo, &dest).await.is_ok() && file_non_empty(&dest) {
                        let _ = tx.send(TelegramEvent::MediaDownloaded {
                            chat_id,
                            message_id: msg_id,
                            path: dest,
                        });
                    }
                });
            }
        }
        Some(Media::Sticker(st)) => {
            let dir = media_cache_dir.join("stickers");
            let _ = std::fs::create_dir_all(&dir);
            let mime = st.document.mime_type().unwrap_or("image/webp");
            let name = st.document.name().unwrap_or("");
            let ext = sticker_ext(mime, name, st.is_animated());
            let dest = dir.join(format!("{chat_id}_{msg_id}.{ext}"));
            if !file_non_empty(&dest) {
                let c = client.clone();
                let tx = evt_tx.clone();
                tokio::spawn(async move {
                    if c.download_media(&st.document, &dest).await.is_ok() && file_non_empty(&dest) {
                        let _ = tx.send(TelegramEvent::MediaDownloaded {
                            chat_id,
                            message_id: msg_id,
                            path: dest,
                        });
                    }
                });
            }
        }
        Some(Media::Document(doc)) => {
            let mime = doc.mime_type().unwrap_or("");
            let is_anim = is_animated_doc(&m.raw, mime);
            let is_voice = is_voice_doc(&m.raw);
            if is_anim && doc.size().unwrap_or(0) <= 16 * 1024 * 1024 {
                let dir = media_cache_dir.join("gifs");
                let _ = std::fs::create_dir_all(&dir);
                let ext = if mime.contains("gif") { "gif" } else { "mp4" };
                let dest = dir.join(format!("{chat_id}_{msg_id}.{ext}"));
                if !file_non_empty(&dest) {
                    let c = client.clone();
                    let tx = evt_tx.clone();
                    tokio::spawn(async move {
                        if c.download_media(&doc, &dest).await.is_ok() && file_non_empty(&dest) {
                            let _ = tx.send(TelegramEvent::MediaDownloaded {
                                chat_id,
                                message_id: msg_id,
                                path: dest,
                            });
                        }
                    });
                }
            } else if is_voice && doc.size().unwrap_or(0) <= 5 * 1024 * 1024 {
                let dir = media_cache_dir.join("voice");
                let _ = std::fs::create_dir_all(&dir);
                let dest = dir.join(format!("{chat_id}_{msg_id}.ogg"));
                if !file_non_empty(&dest) {
                    let c = client.clone();
                    let tx = evt_tx.clone();
                    tokio::spawn(async move {
                        if c.download_media(&doc, &dest).await.is_ok() && file_non_empty(&dest) {
                            let _ = tx.send(TelegramEvent::MediaDownloaded {
                                chat_id,
                                message_id: msg_id,
                                path: dest,
                            });
                        }
                    });
                }
            }
        }
        _ => {}
    }
}

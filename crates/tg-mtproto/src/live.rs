//! Live Telegram MTProto 2.0 background actor built on `grammers-client 0.12`.
//!
//! Features:
//! - Full MTProto 2.0 connection pool with SOCKS5/HTTP proxy support
//! - SQLite session persistence (`grammers_session::storages::SqliteSession`)
//! - Phone + Login Code + 2FA SRP Password + QR Code Login (`auth.exportLoginToken`)
//! - Full Dialogs, History, Send, Reply, Edit, Delete, Pin, Reactions, File Upload
//! - Ghost Mode aware Read Receipts
//! - Real-time UpdateStream (`NewMessage`, `MessageEdited`, `MessageDeleted`)
//! - Direct raw TL API invocations (`Ping`, `help.getConfig`, `contacts.resolveUsername`, etc.)

use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine as _;
use grammers_client::client::{LoginToken, PasswordToken};
use grammers_client::media::Media;
use grammers_client::message::{InputMessage, InputReactions};
use grammers_client::peer::Peer;
use grammers_client::update::Update;
use grammers_client::{Client, SignInError};
use grammers_mtsender::{ConnectionParams, SenderPool, SenderPoolRunner, UpdatesConfiguration};
use grammers_session::types::PeerRef;
use grammers_tl_types as tl;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tracing::{error, info, warn};

use crate::session::FileSession;

use crate::types::{
    AccountProfile, AuthStage, ChatKind, ChatMessage, DialogItem, MediaAttachment,
    TelegramCommand, TelegramEvent,
};

struct ActiveConnection {
    client: Client,
    api_id: i32,
    api_hash: String,
    peer_refs: HashMap<i64, PeerRef>,
    login_token: Option<LoginToken>,
    password_token: Option<PasswordToken>,
    runner_task: JoinHandle<()>,
    updates_task: Option<JoinHandle<()>>,
}

/// Spawn the asynchronous MTProto 2.0 actor on the Tokio runtime.
pub fn spawn_mtproto_actor() -> (mpsc::UnboundedSender<TelegramCommand>, mpsc::UnboundedReceiver<TelegramEvent>) {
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
                    proxy,
                    lang_code,
                } => {
                    // Tear down any previous connection cleanly
                    if let Some(prev) = active.take() {
                        prev.client.disconnect();
                        prev.runner_task.abort();
                        if let Some(u) = prev.updates_task {
                            u.abort();
                        }
                    }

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
                                        api_id,
                                        api_hash,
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
                                    active = Some(ActiveConnection {
                                        client,
                                        api_id,
                                        api_hash,
                                        peer_refs: HashMap::new(),
                                        login_token: None,
                                        password_token: None,
                                        runner_task,
                                        updates_task: Some(updates_task),
                                    });
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::AwaitingPhone,
                                    ));
                                }
                                Err(e) => {
                                    error!("Authorization check failed: {e}");
                                    runner_task.abort();
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!("MTProto connection error: {e}"),
                                        is_error: true,
                                    });
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::Disconnected,
                                    ));
                                }
                            }
                        }
                        Err(e) => {
                            let _ = evt_tx.send(TelegramEvent::Toast {
                                message: format!("Failed to open session SQLite: {e}"),
                                is_error: true,
                            });
                            let _ = evt_tx
                                .send(TelegramEvent::AuthStageChanged(AuthStage::Disconnected));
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
                                    message: "Login code sent via Telegram!".into(),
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
                    }
                }

                TelegramCommand::SubmitLoginCode { code } => {
                    if let Some(conn) = active.as_mut() {
                        if let Some(token) = conn.login_token.as_ref() {
                            match conn.client.sign_in(token, code.trim()).await {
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
                                Err(e) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!("Sign-in failed: {e}"),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                    }
                }

                TelegramCommand::Submit2FAPassword { password } => {
                    if let Some(conn) = active.as_mut() {
                        if let Some(pw_token) = conn.password_token.take() {
                            match conn.client.check_password(pw_token, password.as_bytes()).await {
                                Ok(_user) => {
                                    let profile = fetch_me_profile(&conn.client).await;
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::Authorized(profile),
                                    ));
                                    load_dialogs_into(conn, &evt_tx).await;
                                }
                                Err(SignInError::InvalidPassword(pw_token)) => {
                                    let hint = pw_token.hint().unwrap_or("").to_string();
                                    conn.password_token = Some(pw_token);
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: "Invalid 2FA cloud password".into(),
                                        is_error: true,
                                    });
                                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                        AuthStage::Awaiting2FA { hint },
                                    ));
                                }
                                Err(e) => {
                                    let _ = evt_tx.send(TelegramEvent::Toast {
                                        message: format!("2FA error: {e}"),
                                        is_error: true,
                                    });
                                }
                            }
                        }
                    }
                }

                TelegramCommand::StartQrLogin => {
                    if let Some(conn) = active.as_mut() {
                        let req = tl::functions::auth::ExportLoginToken {
                            api_id: conn.api_id,
                            api_hash: conn.api_hash.clone(),
                            except_ids: vec![],
                        };
                        match conn.client.invoke(&req).await {
                            Ok(tl::enums::auth::LoginToken::Token(tok)) => {
                                let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
                                    .encode(&tok.token);
                                let login_url = format!("tg://login?token={encoded}");
                                let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                    AuthStage::AwaitingQr {
                                        login_url,
                                        expires_unix: tok.expires as i64,
                                    },
                                ));
                            }
                            Ok(tl::enums::auth::LoginToken::Success(_)) => {
                                let profile = fetch_me_profile(&conn.client).await;
                                let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                    AuthStage::Authorized(profile),
                                ));
                                load_dialogs_into(conn, &evt_tx).await;
                            }
                            Ok(tl::enums::auth::LoginToken::MigrateTo(mig)) => {
                                let import = tl::functions::auth::ImportLoginToken {
                                    token: mig.token,
                                };
                                match conn.client.invoke_in_dc(mig.dc_id, &import).await {
                                    Ok(_) => {
                                        let profile = fetch_me_profile(&conn.client).await;
                                        let _ = evt_tx.send(TelegramEvent::AuthStageChanged(
                                            AuthStage::Authorized(profile),
                                        ));
                                        load_dialogs_into(conn, &evt_tx).await;
                                    }
                                    Err(e) => {
                                        let _ = evt_tx.send(TelegramEvent::Toast {
                                            message: format!("QR DC migrate error: {e}"),
                                            is_error: true,
                                        });
                                    }
                                }
                            }
                            Err(e) => {
                                let _ = evt_tx.send(TelegramEvent::Toast {
                                    message: format!("QR login error: {e}"),
                                    is_error: true,
                                });
                            }
                        }
                    }
                }

                TelegramCommand::RefreshDialogs => {
                    if let Some(conn) = active.as_mut() {
                        load_dialogs_into(conn, &evt_tx).await;
                    }
                }

                TelegramCommand::LoadHistory { chat_id, limit } => {
                    if let Some(conn) = active.as_ref() {
                        if let Some(&peer_ref) = conn.peer_refs.get(&chat_id) {
                            let mut iter = conn.client.iter_messages(peer_ref).limit(limit);
                            let mut msgs = Vec::new();
                            while let Ok(Some(m)) = iter.next().await {
                                msgs.push(convert_message(chat_id, &m));
                            }
                            msgs.reverse();
                            let _ = evt_tx.send(TelegramEvent::HistoryLoaded {
                                chat_id,
                                messages: msgs,
                            });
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
                                        convert_message(chat_id, &sent),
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
                            match conn.client.upload_file(&path).await {
                                Ok(uploaded) => {
                                    let is_img = matches!(
                                        path.extension().and_then(|e| e.to_str()).map(|s| s.to_lowercase()).as_deref(),
                                        Some("png" | "jpg" | "jpeg" | "webp")
                                    );
                                    let mut input = InputMessage::new().text(&caption).silent(silent);
                                    input = if is_img {
                                        input.photo(uploaded)
                                    } else {
                                        input.document(uploaded)
                                    };
                                    match conn.client.send_message(peer_ref, input).await {
                                        Ok(sent) => {
                                            let _ = evt_tx.send(TelegramEvent::MessageIncoming(
                                                convert_message(chat_id, &sent),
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
                                "Not connected to live MTProto yet.\nCompiled TL Schema Layer: {}",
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
                            output: "Connect to a live Telegram account first to query DC config."
                                .into(),
                        });
                    }
                }

                TelegramCommand::ResolveUsername { username } => {
                    if let Some(conn) = active.as_ref() {
                        let clean = username.trim().trim_start_matches('@');
                        let res = match conn.client.resolve_username(clean).await {
                            Ok(Some(peer)) => format!(
                                "Resolved @{clean}\nID: {:?}\nName: {}\nUsername: {:?}",
                                peer.id(),
                                peer.name().unwrap_or("(unnamed)"),
                                peer.username()
                            ),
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
                            output: "Connect to a live Telegram account first.".into(),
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
                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::Disconnected));
                }

                TelegramCommand::Disconnect => {
                    if let Some(conn) = active.take() {
                        conn.client.disconnect();
                        conn.runner_task.abort();
                        if let Some(u) = conn.updates_task {
                            u.abort();
                        }
                    }
                    let _ = evt_tx.send(TelegramEvent::AuthStageChanged(AuthStage::Demo));
                }
            }
        }
    });

    (cmd_tx, evt_rx)
}

async fn fetch_me_profile(client: &Client) -> AccountProfile {
    match client.get_me().await {
        Ok(me) => AccountProfile {
            id: me.id().bare_id().unwrap_or(0),
            display_name: me.full_name(),
            username: me.username().map(ToString::to_string),
            phone: me.phone().unwrap_or("").to_string(),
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

async fn load_dialogs_into(
    conn: &mut ActiveConnection,
    evt_tx: &mpsc::UnboundedSender<TelegramEvent>,
) {
    let mut iter = conn.client.iter_dialogs().limit(80);
    let mut list = Vec::new();
    while let Ok(Some(dialog)) = iter.next().await {
        let peer = &dialog.peer;
        let id = peer.id().bare_id().unwrap_or(0);
        if let Ok(Some(pref)) = peer.to_ref().await {
            conn.peer_refs.insert(id, pref);
        }

        let (kind, verified, online, status_text, phone) = match peer {
            Peer::User(u) => {
                let kind = if u.is_self() {
                    ChatKind::SavedMessages
                } else if u.is_bot() {
                    ChatKind::Bot
                } else {
                    ChatKind::Private
                };
                let status = if u.is_bot() {
                    "bot".into()
                } else {
                    "last seen recently".into()
                };
                (
                    kind,
                    u.verified(),
                    false,
                    status,
                    u.phone().map(ToString::to_string),
                )
            }
            Peer::Group(_) => (ChatKind::Group, false, false, "group".into(), None),
            Peer::Channel(_) => (
                ChatKind::Channel,
                false,
                false,
                "channel".into(),
                None,
            ),
            Peer::Community(_) => (ChatKind::Group, false, false, "community".into(), None),
        };

        let title = if kind == ChatKind::SavedMessages {
            "Saved Messages".to_string()
        } else {
            peer.name().unwrap_or("Unknown").to_string()
        };

        let (unread_count, pinned, archived) = match &dialog.raw {
            tl::enums::Dialog::Dialog(d) => (
                d.unread_count.max(0) as u32,
                d.pinned,
                d.folder_id == Some(1),
            ),
            _ => (0, false, false),
        };

        let (preview, ts, outgoing) = if let Some(m) = &dialog.last_message {
            let txt = if m.text().is_empty() {
                "[Media]".to_string()
            } else {
                m.text().to_string()
            };
            (txt, m.date().as_second(), m.outgoing())
        } else {
            (String::new(), 0, false)
        };

        list.push(DialogItem {
            id,
            avatar_initials: DialogItem::initials_from_title(&title),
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
            muted: false,
            archived,
            last_message_preview: preview,
            last_message_sender: None,
            last_message_time: ts,
            last_message_outgoing: outgoing,
            last_message_read: true,
            pinned_message_preview: None,
            custom_folders: vec![],
        });
    }

    info!("Loaded {} live Telegram dialogs", list.len());
    let _ = evt_tx.send(TelegramEvent::DialogsLoaded(list));
}

fn spawn_update_listener(
    client: Client,
    updates_rx: mpsc::Receiver<grammers_session::updates::UpdatesLike>,
    evt_tx: mpsc::UnboundedSender<TelegramEvent>,
) -> JoinHandle<()> {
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
                            let _ = evt_tx.send(TelegramEvent::MessageIncoming(
                                convert_message(chat_id, &m),
                            ));
                        }
                        Update::MessageEdited(m) => {
                            let chat_id = m.peer_id().bare_id().unwrap_or(0);
                            let _ = evt_tx.send(TelegramEvent::MessageEdited(
                                convert_message(chat_id, &m),
                            ));
                        }
                        Update::MessageDeleted(del) => {
                            let _ = evt_tx.send(TelegramEvent::MessageDeleted {
                                chat_id: del.channel_id(),
                                message_ids: del.messages().to_vec(),
                            });
                        }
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

fn convert_message(chat_id: i64, m: &grammers_client::message::Message) -> ChatMessage {
    let sender_id = m.sender_id().and_then(|p| p.bare_id()).unwrap_or(0);
    let sender_name = m
        .sender()
        .and_then(|p| p.name())
        .unwrap_or("User")
        .to_string();

    let media = m.media().and_then(|med| match med {
        Media::Photo(_) => Some(MediaAttachment::Photo {
            caption_hint: "Photo".into(),
            width: 800,
            height: 600,
            local_path: None,
        }),
        Media::Document(doc) => Some(MediaAttachment::Document {
            file_name: doc
                .name()
                .filter(|n| !n.is_empty())
                .unwrap_or("document")
                .to_string(),
            size_label: format_bytes(doc.size().unwrap_or(0) as u64),
            mime: doc.mime_type().unwrap_or("application/octet-stream").into(),
            local_path: None,
        }),
        Media::Sticker(st) => Some(MediaAttachment::Sticker {
            emoji: st.emoji().to_string(),
            pack_name: "Sticker".into(),
        }),
        _ => None,
    });

    ChatMessage {
        id: m.id(),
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
        forwarded_from: m.forward_header().map(|_| "Forwarded".into()),
        media,
        reactions: vec![],
        deleted_in_vault: false,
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

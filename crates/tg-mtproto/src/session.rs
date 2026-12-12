//! Lightweight, zero-C-dependency persistent MTProto 2.0 session storage.
//!
//! Atomically persists Telegram datacenter auth keys, cached peers, and updates state
//! to disk so users stay logged in across restarts without pulling in a second SQLite C library.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use grammers_session::types::{ChannelState, DcOption, PeerId, PeerInfo, UpdateState, UpdatesState};
use grammers_session::{BoxFuture, Session, SessionData};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct StoredSession {
    home_dc: i32,
    dc_options: Vec<DcOption>,
    peer_infos: Vec<PeerInfo>,
    updates_state: UpdatesState,
}

impl From<&SessionData> for StoredSession {
    fn from(s: &SessionData) -> Self {
        Self {
            home_dc: s.home_dc,
            dc_options: s.dc_options.values().cloned().collect(),
            peer_infos: s.peer_infos.values().cloned().collect(),
            updates_state: s.updates_state.clone(),
        }
    }
}

impl From<StoredSession> for SessionData {
    fn from(s: StoredSession) -> Self {
        let mut dc_options: HashMap<i32, DcOption> = SessionData::default().dc_options;
        for opt in s.dc_options {
            dc_options.insert(opt.id, opt);
        }
        let peer_infos = s.peer_infos.into_iter().map(|p| (p.id(), p)).collect();
        Self {
            home_dc: s.home_dc,
            dc_options,
            peer_infos,
            updates_state: s.updates_state,
        }
    }
}

#[derive(Debug)]
pub enum FileSessionError {
    Poisoned,
    Io(std::io::Error),
    Serde(serde_json::Error),
}

impl fmt::Display for FileSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FileSessionError::Poisoned => write!(f, "session lock poisoned"),
            FileSessionError::Io(e) => write!(f, "session I/O error: {e}"),
            FileSessionError::Serde(e) => write!(f, "session format error: {e}"),
        }
    }
}

impl std::error::Error for FileSessionError {}

impl From<std::io::Error> for FileSessionError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for FileSessionError {
    fn from(e: serde_json::Error) -> Self {
        Self::Serde(e)
    }
}

pub struct FileSession {
    path: PathBuf,
    data: Mutex<SessionData>,
}

impl FileSession {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, FileSessionError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = if path.exists() {
            let raw = std::fs::read_to_string(&path)?;
            serde_json::from_str::<StoredSession>(&raw)
                .map(SessionData::from)
                .unwrap_or_default()
        } else {
            SessionData::default()
        };
        Ok(Self {
            path,
            data: Mutex::new(data),
        })
    }

    /// Returns true if any datacenter has a persisted MTProto authorization key.
    pub fn has_auth_key(&self) -> bool {
        self.data
            .lock()
            .map(|d| d.dc_options.values().any(|dc| dc.auth_key.is_some()))
            .unwrap_or(false)
    }

    fn lock(&self) -> Result<MutexGuard<'_, SessionData>, FileSessionError> {
        self.data.lock().map_err(|_| FileSessionError::Poisoned)
    }

    fn flush_locked(&self, guard: &SessionData) -> Result<(), FileSessionError> {
        let tmp = self.path.with_extension("tmp");
        let serialized = serde_json::to_string(&StoredSession::from(guard))?;
        std::fs::write(&tmp, serialized)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

impl Session for FileSession {
    type Error = FileSessionError;

    fn home_dc_id(&self) -> Result<i32, Self::Error> {
        Ok(self.lock()?.home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut guard = self.lock()?;
            guard.home_dc = dc_id;
            self.flush_locked(&guard)
        })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, Self::Error> {
        Ok(self.lock()?.dc_options.get(&dc_id).cloned())
    }

    fn set_dc_option(&self, dc_option: &DcOption) -> BoxFuture<'_, Result<(), Self::Error>> {
        let dc_option = dc_option.clone();
        Box::pin(async move {
            let mut guard = self.lock()?;
            guard.dc_options.insert(dc_option.id, dc_option);
            self.flush_locked(&guard)
        })
    }

    fn peer(&self, peer: PeerId) -> BoxFuture<'_, Result<Option<PeerInfo>, Self::Error>> {
        Box::pin(async move { Ok(self.lock()?.peer_infos.get(&peer).cloned()) })
    }

    fn cache_peer(&self, peer: PeerInfo) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut guard = self.lock()?;
            guard
                .peer_infos
                .entry(peer.id())
                .or_insert_with(|| peer.clone())
                .extend_info(&peer);
            self.flush_locked(&guard)
        })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, Self::Error>> {
        Box::pin(async move { Ok(self.lock()?.updates_state.clone()) })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), Self::Error>> {
        Box::pin(async move {
            let mut guard = self.lock()?;
            match update {
                UpdateState::All(updates_state) => {
                    guard.updates_state = updates_state;
                }
                UpdateState::Primary { pts, date, seq } => {
                    guard.updates_state.pts = pts;
                    guard.updates_state.date = date;
                    guard.updates_state.seq = seq;
                }
                UpdateState::Secondary { qts } => {
                    guard.updates_state.qts = qts;
                }
                UpdateState::Channel { id, pts } => {
                    guard.updates_state.channels.retain(|c| c.id != id);
                    guard.updates_state.channels.push(ChannelState { id, pts });
                }
            }
            self.flush_locked(&guard)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_file_session_roundtrip() {
        let path = std::env::temp_dir().join(format!(
            "tg_rust_session_{}.json",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        {
            let sess = FileSession::open(&path).unwrap();
            sess.set_home_dc_id(4).await.unwrap();
        }
        {
            let reopened = FileSession::open(&path).unwrap();
            assert_eq!(reopened.home_dc_id().unwrap(), 4);
        }
        let _ = std::fs::remove_file(&path);
    }
}

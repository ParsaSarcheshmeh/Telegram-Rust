//! Ultra-low-memory SQLite storage for Telegram-Rust:
//! - App configuration, theme customization, language/calendar settings
//! - Proxy configuration (Direct, SOCKS5, HTTP, MTProxy)
//! - Privacy & power settings (Ghost Mode, Anti-Delete Vault)
//! - Multi-account registry & API credentials
//! - Per-chat drafts & Anti-Delete Vault archive

use std::path::{Path, PathBuf};

use chrono::Utc;
use directories::ProjectDirs;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use tg_i18n::Language;
use tg_theme::CustomizationConfig;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyKind {
    Direct,
    Socks5,
    Http,
    MtProto,
}

impl ProxyKind {
    pub const ALL: &'static [ProxyKind] = &[
        ProxyKind::Direct,
        ProxyKind::Socks5,
        ProxyKind::Http,
        ProxyKind::MtProto,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProxySettings {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            kind: ProxyKind::Direct,
            host: "127.0.0.1".into(),
            port: 1080,
            username: String::new(),
            password: String::new(),
        }
    }
}

impl ProxySettings {
    /// Build a proxy URL accepted by `grammers-mtsender` (`socks5://...` or `http://...`).
    pub fn to_url(&self) -> Option<String> {
        match self.kind {
            ProxyKind::Direct => None,
            ProxyKind::Socks5 => {
                if self.username.is_empty() {
                    Some(format!("socks5://{}:{}", self.host, self.port))
                } else {
                    Some(format!(
                        "socks5://{}:{}@{}:{}",
                        self.username, self.password, self.host, self.port
                    ))
                }
            }
            ProxyKind::Http => {
                if self.username.is_empty() {
                    Some(format!("http://{}:{}", self.host, self.port))
                } else {
                    Some(format!(
                        "http://{}:{}@{}:{}",
                        self.username, self.password, self.host, self.port
                    ))
                }
            }
            ProxyKind::MtProto => Some(format!(
                "mtproto://{}:{}?secret={}",
                self.host, self.port, self.username
            )),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrivacyConfig {
    pub ghost_mode: bool,
    pub anti_delete_vault: bool,
    pub send_typing_status: bool,
    pub send_read_receipts: bool,
    #[serde(default = "default_true")]
    pub hide_sensitive_info: bool,
}

fn default_true() -> bool {
    true
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            ghost_mode: false,
            anti_delete_vault: true,
            send_typing_status: true,
            send_read_receipts: true,
            hide_sensitive_info: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    pub language: Language,
    pub use_jalali_calendar: bool,
    pub use_persian_digits: bool,
    pub auto_rtl: bool,
    pub customization: CustomizationConfig,
    pub privacy: PrivacyConfig,
    pub proxy: ProxySettings,
    pub api_id: String,
    pub api_hash: String,
    pub last_phone: String,
    pub active_account: String,
}

/// Public open-source Telegram Desktop client credentials (overridable via
/// `TG_API_ID` / `TG_API_HASH` env vars or Settings -> Account & Login).
pub const DEFAULT_TG_API_ID: &str = "2040";
pub const DEFAULT_TG_API_HASH: &str = "b18441a1ff607e10a989891a5462e627";

impl Default for AppSettings {
    fn default() -> Self {
        let env_id = std::env::var("TG_API_ID").unwrap_or_default();
        let env_hash = std::env::var("TG_API_HASH").unwrap_or_default();
        Self {
            language: Language::English,
            use_jalali_calendar: false,
            use_persian_digits: false,
            auto_rtl: true,
            customization: CustomizationConfig::default(),
            privacy: PrivacyConfig::default(),
            proxy: ProxySettings::default(),
            api_id: if env_id.is_empty() {
                DEFAULT_TG_API_ID.into()
            } else {
                env_id
            },
            api_hash: if env_hash.is_empty() {
                DEFAULT_TG_API_HASH.into()
            } else {
                env_hash
            },
            last_phone: String::new(),
            active_account: "default".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultEntry {
    pub id: i64,
    pub chat_id: i64,
    pub chat_title: String,
    pub message_id: i32,
    pub sender_name: String,
    pub original_text: String,
    pub event_kind: String, // "deleted" or "edited"
    pub captured_at: i64,
}

pub struct LocalStore {
    conn: Connection,
    data_dir: PathBuf,
}

impl LocalStore {
    pub fn default_data_dir() -> PathBuf {
        if let Some(dirs) = ProjectDirs::from("io", "parsasarcheshmeh", "TelegramRust") {
            dirs.data_local_dir().to_path_buf()
        } else {
            PathBuf::from(".telegram-rust-data")
        }
    }

    pub fn open_default() -> Result<Self, StorageError> {
        Self::open_in_dir(Self::default_data_dir())
    }

    pub fn open_in_dir(data_dir: impl AsRef<Path>) -> Result<Self, StorageError> {
        let dir = data_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&dir)?;
        let db_path = dir.join("telegram_rust.sqlite");
        let conn = Connection::open(db_path)?;

        // Memory-efficient SQLite pragmas (WAL + bounded cache)
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA cache_size = -2048;
            PRAGMA temp_store = MEMORY;

            CREATE TABLE IF NOT EXISTS kv_store (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS drafts (
                chat_id INTEGER PRIMARY KEY,
                text TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS anti_delete_vault (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                chat_id INTEGER NOT NULL,
                chat_title TEXT NOT NULL,
                message_id INTEGER NOT NULL,
                sender_name TEXT NOT NULL,
                original_text TEXT NOT NULL,
                event_kind TEXT NOT NULL,
                captured_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_vault_time ON anti_delete_vault(captured_at DESC);
            ",
        )?;

        Ok(Self {
            conn,
            data_dir: dir,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn session_path(&self, account_id: &str) -> PathBuf {
        let safe: String = account_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let name = if safe.is_empty() { "default" } else { &safe };
        self.data_dir.join(format!("session_{name}.session.json"))
    }

    pub fn media_cache_dir(&self) -> PathBuf {
        let p = self.data_dir.join("media_cache");
        let _ = std::fs::create_dir_all(&p);
        p
    }

    pub fn has_saved_session(&self, account_id: &str) -> bool {
        let p = self.session_path(account_id);
        std::fs::metadata(p).map(|m| m.len() > 64).unwrap_or(false)
    }

    pub fn load_settings(&self) -> AppSettings {
        let res: Result<String, _> = self.conn.query_row(
            "SELECT value FROM kv_store WHERE key = 'app_settings'",
            [],
            |row| row.get(0),
        );
        let mut settings = match res {
            Ok(json) => serde_json::from_str::<AppSettings>(&json).unwrap_or_default(),
            Err(_) => AppSettings::default(),
        };
        if settings.api_id.trim().is_empty() {
            settings.api_id = DEFAULT_TG_API_ID.into();
        }
        if settings.api_hash.trim().is_empty() {
            settings.api_hash = DEFAULT_TG_API_HASH.into();
        }
        // Never persist phone number on disk in plain settings
        settings.last_phone.clear();
        settings
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), StorageError> {
        let mut sanitized = settings.clone();
        sanitized.last_phone.clear();
        let json = serde_json::to_string(&sanitized)?;
        self.conn.execute(
            "INSERT INTO kv_store(key, value) VALUES('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    pub fn save_draft(&self, chat_id: i64, text: &str) -> Result<(), StorageError> {
        if text.trim().is_empty() {
            self.conn
                .execute("DELETE FROM drafts WHERE chat_id = ?1", params![chat_id])?;
        } else {
            self.conn.execute(
                "INSERT INTO drafts(chat_id, text, updated_at) VALUES(?1, ?2, ?3)
                 ON CONFLICT(chat_id) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at",
                params![chat_id, text, Utc::now().timestamp()],
            )?;
        }
        Ok(())
    }

    pub fn load_drafts(&self) -> std::collections::HashMap<i64, String> {
        let mut map = std::collections::HashMap::new();
        if let Ok(mut stmt) = self.conn.prepare("SELECT chat_id, text FROM drafts") {
            if let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))) {
                for row in rows.flatten() {
                    map.insert(row.0, row.1);
                }
            }
        }
        map
    }

    pub fn record_vault_entry(
        &self,
        chat_id: i64,
        chat_title: &str,
        message_id: i32,
        sender_name: &str,
        original_text: &str,
        event_kind: &str,
    ) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO anti_delete_vault(chat_id, chat_title, message_id, sender_name, original_text, event_kind, captured_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                chat_id,
                chat_title,
                message_id,
                sender_name,
                original_text,
                event_kind,
                Utc::now().timestamp(),
            ],
        )?;
        Ok(())
    }

    pub fn list_vault_entries(&self, limit: usize) -> Vec<VaultEntry> {
        let mut out = Vec::new();
        if let Ok(mut stmt) = self.conn.prepare(
            "SELECT id, chat_id, chat_title, message_id, sender_name, original_text, event_kind, captured_at
             FROM anti_delete_vault ORDER BY captured_at DESC LIMIT ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![limit as i64], |r| {
                Ok(VaultEntry {
                    id: r.get(0)?,
                    chat_id: r.get(1)?,
                    chat_title: r.get(2)?,
                    message_id: r.get(3)?,
                    sender_name: r.get(4)?,
                    original_text: r.get(5)?,
                    event_kind: r.get(6)?,
                    captured_at: r.get(7)?,
                })
            }) {
                for row in rows.flatten() {
                    out.push(row);
                }
            }
        }
        out
    }

    pub fn clear_cache(&self) -> Result<(), StorageError> {
        self.conn.execute("DELETE FROM drafts", [])?;
        self.conn.execute("VACUUM", [])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_and_vault_persistence() {
        let tmp = std::env::temp_dir().join(format!("tg_rust_test_{}", Utc::now().timestamp_nanos_opt().unwrap_or(0)));
        let store = LocalStore::open_in_dir(&tmp).unwrap();

        let mut settings = AppSettings::default();
        settings.language = Language::Persian;
        settings.privacy.ghost_mode = true;
        store.save_settings(&settings).unwrap();

        let loaded = store.load_settings();
        assert_eq!(loaded.language, Language::Persian);
        assert!(loaded.privacy.ghost_mode);

        store
            .record_vault_entry(100, "Dev Group", 55, "Ali", "Secret note", "deleted")
            .unwrap();
        let entries = store.list_vault_entries(10);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].original_text, "Secret note");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}

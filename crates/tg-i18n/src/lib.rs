//! Multilingual i18n, RTL/LTR layout detection, Jalali calendar, and custom language pack engine.

pub mod jalali;
pub mod translations;

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use jalali::{
    JalaliDate, format_date_divider, format_time_hm, to_arabic_digits, to_persian_digits,
};

#[derive(Debug, Error)]
pub enum I18nError {
    #[error("I/O error reading language pack: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid language pack JSON: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextDirection {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Language {
    English,
    Persian,
    Arabic,
    Russian,
    Spanish,
    German,
    French,
    Turkish,
    Chinese,
}

impl Language {
    pub const ALL: &'static [Language] = &[
        Language::English,
        Language::Persian,
        Language::Arabic,
        Language::Russian,
        Language::Spanish,
        Language::German,
        Language::French,
        Language::Turkish,
        Language::Chinese,
    ];

    pub fn code(&self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Persian => "fa",
            Language::Arabic => "ar",
            Language::Russian => "ru",
            Language::Spanish => "es",
            Language::German => "de",
            Language::French => "fr",
            Language::Turkish => "tr",
            Language::Chinese => "zh",
        }
    }

    pub fn native_name(&self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Persian => "فارسی (Persian)",
            Language::Arabic => "العربية (Arabic)",
            Language::Russian => "Русский (Russian)",
            Language::Spanish => "Español (Spanish)",
            Language::German => "Deutsch (German)",
            Language::French => "Français (French)",
            Language::Turkish => "Türkçe (Turkish)",
            Language::Chinese => "简体中文 (Chinese)",
        }
    }

    pub fn direction(&self) -> TextDirection {
        match self {
            Language::Persian | Language::Arabic => TextDirection::Rtl,
            _ => TextDirection::Ltr,
        }
    }

    pub fn is_rtl(&self) -> bool {
        self.direction() == TextDirection::Rtl
    }

    pub fn from_code(code: &str) -> Self {
        match code.to_lowercase().as_str() {
            "fa" | "fa-ir" | "persian" | "farsi" => Language::Persian,
            "ar" | "arabic" => Language::Arabic,
            "ru" | "russian" => Language::Russian,
            "es" | "spanish" => Language::Spanish,
            "de" | "german" => Language::German,
            "fr" | "french" => Language::French,
            "tr" | "turkish" => Language::Turkish,
            "zh" | "zh-cn" | "chinese" => Language::Chinese,
            _ => Language::English,
        }
    }
}

/// Custom user-loadable language pack (compatible with Telegram language JSON maps).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguagePack {
    pub code: String,
    pub name: String,
    pub rtl: bool,
    pub strings: HashMap<String, String>,
}

/// Runtime localization manager.
#[derive(Debug, Clone)]
pub struct I18n {
    language: Language,
    fallback: HashMap<&'static str, &'static str>,
    active: HashMap<&'static str, &'static str>,
    custom_pack: Option<LanguagePack>,
    pub use_jalali_calendar: bool,
    pub use_persian_digits: bool,
    pub auto_rtl: bool,
}

impl Default for I18n {
    fn default() -> Self {
        Self::new(Language::English)
    }
}

impl I18n {
    pub fn new(language: Language) -> Self {
        let is_fa = language == Language::Persian;
        Self {
            language,
            fallback: translations::builtin_strings(Language::English),
            active: translations::builtin_strings(language),
            custom_pack: None,
            use_jalali_calendar: is_fa,
            use_persian_digits: is_fa,
            auto_rtl: true,
        }
    }

    pub fn language(&self) -> Language {
        self.language
    }

    pub fn set_language(&mut self, language: Language) {
        self.language = language;
        self.active = translations::builtin_strings(language);
        self.custom_pack = None;
        if language == Language::Persian {
            self.use_jalali_calendar = true;
            self.use_persian_digits = true;
        } else {
            self.use_jalali_calendar = false;
            self.use_persian_digits = false;
        }
    }

    pub fn is_rtl(&self) -> bool {
        if !self.auto_rtl {
            return false;
        }
        if let Some(pack) = &self.custom_pack {
            return pack.rtl;
        }
        self.language.is_rtl()
    }

    /// Translate a key with automatic fallback: Custom Pack -> Active Language -> English -> Key.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        if let Some(pack) = &self.custom_pack {
            if let Some(v) = pack.strings.get(key) {
                return v.as_str();
            }
        }
        if let Some(v) = self.active.get(key) {
            return v;
        }
        if let Some(v) = self.fallback.get(key) {
            return v;
        }
        key
    }

    /// Format numbers respecting Persian digit preference.
    pub fn fmt_number(&self, n: impl std::fmt::Display) -> String {
        let s = n.to_string();
        if self.use_persian_digits {
            to_persian_digits(&s)
        } else if self.language == Language::Arabic {
            to_arabic_digits(&s)
        } else {
            s
        }
    }

    pub fn fmt_time(&self, unix_secs: i64) -> String {
        format_time_hm(unix_secs, self.use_persian_digits)
    }

    pub fn fmt_date_divider(&self, unix_secs: i64) -> String {
        format_date_divider(
            unix_secs,
            self.use_jalali_calendar,
            self.language == Language::Persian,
            self.use_persian_digits,
        )
    }

    /// Load a custom language pack JSON file from disk.
    pub fn load_pack_from_file(&mut self, path: impl AsRef<Path>) -> Result<(), I18nError> {
        let content = std::fs::read_to_string(path)?;
        let pack: LanguagePack = serde_json::from_str(&content)?;
        self.custom_pack = Some(pack);
        Ok(())
    }

    /// Export the currently active translations as a portable JSON language pack.
    pub fn export_current_pack(&self) -> LanguagePack {
        let mut strings = HashMap::new();
        for (k, v) in &self.fallback {
            strings.insert((*k).to_string(), (*v).to_string());
        }
        for (k, v) in &self.active {
            strings.insert((*k).to_string(), (*v).to_string());
        }
        if let Some(custom) = &self.custom_pack {
            for (k, v) in &custom.strings {
                strings.insert(k.clone(), v.clone());
            }
        }
        LanguagePack {
            code: self.language.code().to_string(),
            name: self.language.native_name().to_string(),
            rtl: self.language.is_rtl(),
            strings,
        }
    }
}

/// Detect whether a piece of text starts with RTL characters (Persian, Arabic, Hebrew).
pub fn is_text_rtl(text: &str) -> bool {
    for ch in text.chars() {
        let cp = ch as u32;
        // Arabic, Persian, Arabic Presentation Forms, Hebrew
        if (0x0590..=0x08FF).contains(&cp)
            || (0xFB50..=0xFDFF).contains(&cp)
            || (0xFE70..=0xFEFF).contains(&cp)
        {
            return true;
        }
        if ch.is_alphabetic() {
            return false;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_persian_and_english_switching() {
        let mut i18n = I18n::new(Language::English);
        assert!(!i18n.is_rtl());
        assert_eq!(i18n.t("nav.saved_messages"), "Saved Messages");

        i18n.set_language(Language::Persian);
        assert!(i18n.is_rtl());
        assert_eq!(i18n.t("nav.saved_messages"), "پیام‌های ذخیره‌شده");
        assert_eq!(i18n.fmt_number(42), "۴۲");
    }

    #[test]
    fn test_bidi_detection() {
        assert!(is_text_rtl("سلام دنیا!"));
        assert!(!is_text_rtl("Hello world!"));
    }
}

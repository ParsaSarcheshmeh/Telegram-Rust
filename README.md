# Telegram-Rust

[فارسی (Persian README)](README.fa.md)

**Telegram-Rust** is a full native Telegram Desktop port written in **100% Pure Rust** — featuring full **MTProto 2.0** protocol & **Telegram TL Schema** compatibility, an authentic **Telegram Desktop GPU-accelerated UI** (zero Electron / zero WebView), full **Persian (`فارسی` RTL + Jalali calendar + Vazirmatn font)**, **English**, and multi-language compatibility, plus deep customization and privacy tools.

---

## Highlights

- **100% Pure Rust & Full Telegram API Compatibility**
  - Built on `grammers-client 0.12`, `grammers-mtsender`, `grammers-session` (SQLite), and `grammers-tl-types` (complete Telegram TL Schema).
  - Full live MTProto 2.0 authentication: **Phone + Verification Code + 2FA SRP Cloud Password** and **Native QR Code Login** (`auth.exportLoginToken`).
  - Full real-time MTProto updates (`NewMessage`, `MessageEdited`, `MessageDeleted`), dialogs, message history, replies, edits, deletes, pins, reactions, file/photo uploads, and a built-in **Raw Telegram TL API Explorer** (`ping`, `help.getConfig`, `contacts.resolveUsername`).
  - Built-in **Demo Sandbox** so you can launch, inspect, and customize the entire Telegram Desktop experience immediately before signing in.
- **Authentic Telegram Desktop UI (GPU-Accelerated, Low Memory)**
  - Rendered natively on GPU (`wgpu` / `tiny-skia`) via `iced 0.14` — zero WebView, zero Chromium overhead.
  - Classic Telegram Desktop 4-pane layout: **Left Folder Rail** (or optional Top Tabs), **Chat List Sidebar** (pinned chats, avatars with online dots, verified badges, read checkmarks `✓`/`✓✓`, drafts, unread badges), **Main Chat View** (custom GPU wallpaper canvas, asymmetric Telegram message bubbles, replies, forwarded headers, photos/files/voice waveforms/stickers/interactive polls, reactions, emoji picker), and collapsible **Right Chat Info & Shared Media Panel**.
- **Full Persian, English & Global Language Support**
  - Built-in **9 languages**: English (`en`), Persian (`fa` — RTL), Arabic (`ar` — RTL), Russian (`ru`), Spanish (`es`), German (`de`), French (`fr`), Turkish (`tr`), Chinese Simplified (`zh`), plus **JSON Language Pack Import/Export**.
  - Embedded **Vazirmatn Regular & Bold** fonts with HarfBuzz/BiDi `advanced-shaping` for crisp Persian/Arabic ligatures and mixed RTL/LTR text.
  - Automatic full-window **RTL Layout Mirroring**, accurate **Jalali (Shamsi) Solar Hijri Calendar** (`۲۱ آذر ۱۴۰۵`), and **Persian Digits (`۰۱۲۳۴۵۶۷۸۹`)** toggle.
- **Deep Extra Customization**
  - 5 authentic Telegram Desktop presets: **Day Classic**, **Day**, **Tinted**, **Night**, and **Midnight OLED**.
  - 8 curated accent color swatches + **Custom Hex (`#RRGGBB`)** picker.
  - Adjustable **Bubble Corner Radius** (`4px–24px`), **Font Size** (`11px–20px`), **Message Density** (Compact / Classic / Comfortable), **Wallpaper Styles** (Telegram Pattern Doodle, Cosmic Stars, Soft Gradient, Solid), and **Folder Layout** (Left Rail / Top Tabs).
  - Import/export custom **Theme JSON** AND official Telegram Desktop **`.tdesktop-theme`** palette files!
- **Power-User & Privacy Extras**
  - **Ghost Mode**: Read chats without sending read receipts (`✓✓`), typing status, or online pings.
  - **Anti-Delete Vault**: Automatically preserves deleted and edited messages locally in SQLite so nothing disappears.
  - **Built-in Proxy Manager**: Direct, SOCKS5, HTTP, and MTProxy configuration.
  - **Live Performance Telemetry**: Built-in RSS memory usage readout in Advanced Settings.

---

## Workspace Architecture

| Crate | Responsibility |
| --- | --- |
| `crates/tg-i18n` | 9 built-in languages, RTL/BiDi detection, Jalali/Shamsi calendar, Persian/Arabic digits, JSON language pack loader |
| `crates/tg-theme` | Authentic Telegram Desktop color palettes, deep customization config, `.tdesktop-theme` & JSON import/export |
| `crates/tg-storage` | Memory-bounded SQLite WAL persistence for settings, drafts, proxy config, and Anti-Delete Vault |
| `crates/tg-mtproto` | Pure-Rust MTProto 2.0 async actor (`grammers-client 0.12`), full TL schema re-export, QR login, Demo Sandbox |
| `crates/tg-app` | GPU-accelerated native `iced 0.14` Telegram Desktop UI binary (`telegram-rust`) |

---

## Build & Run

### Prerequisites
- Rust `1.88+` (Edition 2024)

### Run in Release Mode (Recommended for Maximum Speed & Lowest RAM)
```bash
cargo run --release
```

### Run All Tests & Visual GPU E2E Verification
```bash
cargo test --workspace
./target/release/telegram-rust --e2e-capture ./e2e-screenshots
```

### Connect to Your Real Telegram Account (MTProto 2.0)
1. Get a free `api_id` and `api_hash` from [my.telegram.org](https://my.telegram.org).
2. Optionally set `TG_API_ID` and `TG_API_HASH` environment variables, or enter them inside **Settings → Account & Login**.
3. Sign in with **Phone + Code (+ 2FA)** or click **QR Code Login** and scan with Telegram Mobile (`Settings → Devices → Link Desktop Device`).

---

## License

Dual-licensed under [MIT](LICENSE) or Apache-2.0. Bundled Vazirmatn font is licensed under SIL OFL 1.1 (`assets/fonts/Vazirmatn-OFL.txt`).

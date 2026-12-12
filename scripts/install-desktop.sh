#!/usr/bin/env bash
set -euo pipefail

APP_ID="io.parsasarcheshmeh.TelegramRust"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_PATH="${ROOT_DIR}/target/release/telegram-rust"

if [[ ! -x "${BIN_PATH}" ]]; then
  echo "Building optimized release binary..."
  (cd "${ROOT_DIR}" && cargo build --release)
fi

mkdir -p "${HOME}/.local/share/applications"
mkdir -p "${HOME}/.local/share/icons/hicolor/256x256/apps"
mkdir -p "${HOME}/.local/share/icons/hicolor/scalable/apps"

cp "${ROOT_DIR}/assets/icon.png" "${HOME}/.local/share/icons/hicolor/256x256/apps/${APP_ID}.png"
cp "${ROOT_DIR}/assets/icon.svg" "${HOME}/.local/share/icons/hicolor/scalable/apps/${APP_ID}.svg"

cat > "${HOME}/.local/share/applications/${APP_ID}.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Telegram Rust
Comment=Native Pure-Rust Telegram Desktop Client
Exec=${BIN_PATH}
Icon=${APP_ID}
Terminal=false
Categories=Network;InstantMessaging;Chat;
StartupWMClass=${APP_ID}
EOF

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "${HOME}/.local/share/applications" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "${HOME}/.local/share/icons/hicolor" || true

echo "Installed Telegram Rust desktop entry & Wayland/X11 icons!"

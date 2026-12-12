//! Native window icon loading + Linux Wayland/XDG desktop entry integration.
//!
//! Ensures the Telegram-Rust icon appears properly on:
//! - Wayland compositors (GNOME, KDE, Hyprland, Sway) via `application_id` + XDG `.desktop` & hicolor icon
//! - X11 / Windows / macOS via `iced::window::Settings.icon`

use iced::window;

pub const APP_ID: &str = "io.parsasarcheshmeh.TelegramRust";
pub const ICON_PNG_BYTES: &[u8] = include_bytes!("../../../assets/icon.png");
pub const ICON_SVG_BYTES: &[u8] = include_bytes!("../../../assets/icon.svg");

/// Decode the embedded PNG icon into an `iced::window::Icon` (for X11/Windows/macOS).
pub fn window_icon() -> Option<window::Icon> {
    let decoded = image::load_from_memory(ICON_PNG_BYTES).ok()?.to_rgba8();
    let (w, h) = decoded.dimensions();
    window::icon::from_rgba(decoded.into_raw(), w, h).ok()
}

/// Build `iced::window::Settings` with embedded icon + Wayland `application_id`.
pub fn window_settings() -> window::Settings {
    let mut settings = window::Settings {
        size: iced::Size::new(1280.0, 820.0),
        position: window::Position::Centered,
        icon: window_icon(),
        ..Default::default()
    };

    #[cfg(target_os = "linux")]
    {
        settings.platform_specific.application_id = APP_ID.to_string();
    }

    settings
}

/// Ensure the XDG `.desktop` entry and hicolor icons exist on Linux so Wayland
/// shows the Telegram-Rust icon instead of the generic Wayland "W" icon.
pub fn ensure_linux_desktop_integration() {
    #[cfg(target_os = "linux")]
    {
        let Ok(home) = std::env::var("HOME") else {
            return;
        };
        let home_path = std::path::PathBuf::from(home);
        let apps_dir = home_path.join(".local/share/applications");
        let icon_png_dir = home_path.join(".local/share/icons/hicolor/256x256/apps");
        let icon_svg_dir = home_path.join(".local/share/icons/hicolor/scalable/apps");

        let _ = std::fs::create_dir_all(&apps_dir);
        let _ = std::fs::create_dir_all(&icon_png_dir);
        let _ = std::fs::create_dir_all(&icon_svg_dir);

        let png_path = icon_png_dir.join(format!("{APP_ID}.png"));
        let svg_path = icon_svg_dir.join(format!("{APP_ID}.svg"));
        if !png_path.exists() {
            let _ = std::fs::write(&png_path, ICON_PNG_BYTES);
        }
        if !svg_path.exists() {
            let _ = std::fs::write(&svg_path, ICON_SVG_BYTES);
        }

        let exe = std::env::current_exe()
            .ok()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "telegram-rust".to_string());

        let desktop_file = apps_dir.join(format!("{APP_ID}.desktop"));
        let content = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Telegram Rust\n\
             Comment=Native Pure-Rust Telegram Desktop Client\n\
             Exec={exe}\n\
             Icon={APP_ID}\n\
             Terminal=false\n\
             Categories=Network;InstantMessaging;Chat;\n\
             StartupWMClass={APP_ID}\n"
        );
        let _ = std::fs::write(desktop_file, content);
    }
}

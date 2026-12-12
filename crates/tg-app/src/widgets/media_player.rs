use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Cursor;
use std::path::{Path, PathBuf};

use iced::widget::image as iced_img;
use image::AnimationDecoder;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;

pub struct BuiltinAsset {
    pub id: &'static str,
    pub label: &'static str,
    pub emoji: &'static str,
    pub ext: &'static str,
    pub bytes: &'static [u8],
}

pub const BUILTIN_GIFS: &[BuiltinAsset] = &[
    BuiltinAsset {
        id: "telegram_plane",
        label: "Telegram Flight",
        emoji: "✈️",
        ext: "gif",
        bytes: include_bytes!("../../../../assets/gifs/telegram_plane.gif"),
    },
    BuiltinAsset {
        id: "pulse_wave",
        label: "Neon Equalizer",
        emoji: "🎵",
        ext: "gif",
        bytes: include_bytes!("../../../../assets/gifs/pulse_wave.gif"),
    },
];

pub const BUILTIN_STICKERS: &[BuiltinAsset] = &[
    BuiltinAsset {
        id: "tg_plane",
        label: "Telegram Rocket",
        emoji: "🚀",
        ext: "webp",
        bytes: include_bytes!("../../../../assets/stickers/tg_plane.webp"),
    },
    BuiltinAsset {
        id: "cool_smile",
        label: "Cool Shades",
        emoji: "😎",
        ext: "webp",
        bytes: include_bytes!("../../../../assets/stickers/cool_smile.webp"),
    },
    BuiltinAsset {
        id: "love_heart",
        label: "Heart",
        emoji: "❤️",
        ext: "webp",
        bytes: include_bytes!("../../../../assets/stickers/love_heart.webp"),
    },
];

#[derive(Debug, Clone)]
pub struct DecodedFrame {
    pub handle: iced_img::Handle,
    pub delay_ms: u64,
}

#[derive(Debug, Clone)]
pub struct DecodedAnimation {
    pub frames: Vec<DecodedFrame>,
    pub total_duration_ms: u64,
    #[allow(dead_code)]
    pub width: u32,
    #[allow(dead_code)]
    pub height: u32,
}

impl DecodedAnimation {
    pub fn frame_at(&self, elapsed_ms: u64) -> Option<iced_img::Handle> {
        if self.frames.is_empty() {
            return None;
        }
        if self.frames.len() == 1 || self.total_duration_ms == 0 {
            return Some(self.frames[0].handle.clone());
        }
        let mut t = elapsed_ms % self.total_duration_ms;
        for f in &self.frames {
            if t < f.delay_ms {
                return Some(f.handle.clone());
            }
            t -= f.delay_ms;
        }
        Some(self.frames[0].handle.clone())
    }

    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }
}

const MAX_CACHED_ITEMS: usize = 32;
const MAX_FRAMES_PER_ANIM: usize = 36;

/// Memory-bounded LRU cache for decoded GIFs, WebP stickers (static & animated),
/// and FFmpeg-extracted MP4/WebM Telegram animations.
pub struct AnimatedMediaCache {
    entries: HashMap<String, DecodedAnimation>,
    lru_order: VecDeque<String>,
    failed: HashSet<String>,
    pending_video: HashSet<String>,
}

impl Default for AnimatedMediaCache {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimatedMediaCache {
    pub fn new() -> Self {
        let mut cache = Self {
            entries: HashMap::new(),
            lru_order: VecDeque::new(),
            failed: HashSet::new(),
            pending_video: HashSet::new(),
        };
        // Pre-decode lightweight built-in GIFs and WebP stickers so picker & demo are instant
        for gif in BUILTIN_GIFS {
            if let Ok(anim) = decode_gif_bytes(gif.bytes) {
                cache.insert(format!("builtin:gif:{}", gif.id), anim);
            }
        }
        for st in BUILTIN_STICKERS {
            if let Ok(anim) = decode_webp_bytes(st.bytes) {
                cache.insert(format!("builtin:sticker:{}", st.id), anim);
            }
        }
        cache
    }

    pub fn insert(&mut self, key: String, anim: DecodedAnimation) {
        self.pending_video.remove(&key);
        if self.entries.contains_key(&key) {
            self.entries.insert(key, anim);
            return;
        }
        // Evict oldest non-builtin entry if over cap
        while self.entries.len() >= MAX_CACHED_ITEMS {
            if let Some(old) = self.lru_order.pop_front() {
                if !old.starts_with("builtin:") {
                    self.entries.remove(&old);
                }
            } else {
                break;
            }
        }
        if !key.starts_with("builtin:") {
            self.lru_order.push_back(key.clone());
        }
        self.entries.insert(key, anim);
    }

    pub fn frame_for(&self, key: &str, elapsed_ms: u64) -> Option<iced_img::Handle> {
        self.entries.get(key).and_then(|a| a.frame_at(elapsed_ms))
    }

    pub fn has_any_animated_for_keys<'a>(&self, keys: impl IntoIterator<Item = &'a str>) -> bool {
        for k in keys {
            if let Some(a) = self.entries.get(k) {
                if a.is_animated() {
                    return true;
                }
            }
        }
        false
    }

    pub fn mark_pending_video(&mut self, key: &str) -> bool {
        if self.entries.contains_key(key)
            || self.failed.contains(key)
            || self.pending_video.contains(key)
        {
            return false;
        }
        self.pending_video.insert(key.to_string());
        true
    }

    pub fn mark_failed(&mut self, key: &str) {
        self.pending_video.remove(key);
        self.failed.insert(key.to_string());
    }

    /// Synchronously decodes fast pure-Rust formats (`.gif`, `.webp`, `.png`, `.jpg`)
    /// from disk if not already cached. Returns `true` if the path needs async FFmpeg
    /// frame extraction (`.mp4`, `.webm`).
    pub fn ensure_loaded_path(&mut self, path: &Path) -> bool {
        let key = path.to_string_lossy().to_string();
        if self.entries.contains_key(&key) || self.failed.contains(&key) {
            return false;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();

        match ext.as_str() {
            "gif" => {
                if let Ok(bytes) = std::fs::read(path) {
                    if let Ok(anim) = decode_gif_bytes(&bytes) {
                        self.insert(key, anim);
                        return false;
                    }
                }
                self.failed.insert(key);
                false
            }
            "webp" => {
                if let Ok(bytes) = std::fs::read(path) {
                    if let Ok(anim) = decode_webp_bytes(&bytes) {
                        self.insert(key, anim);
                        return false;
                    }
                }
                self.failed.insert(key);
                false
            }
            "png" | "jpg" | "jpeg" => {
                if let Ok(bytes) = std::fs::read(path) {
                    if let Ok(img) = image::load_from_memory(&bytes) {
                        let rgba = img.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        let anim = DecodedAnimation {
                            frames: vec![DecodedFrame {
                                handle: iced_img::Handle::from_rgba(w, h, rgba.into_raw()),
                                delay_ms: 1000,
                            }],
                            total_duration_ms: 1000,
                            width: w,
                            height: h,
                        };
                        self.insert(key, anim);
                        return false;
                    }
                }
                self.failed.insert(key);
                false
            }
            "mp4" | "webm" => !self.pending_video.contains(&key),
            _ => false,
        }
    }
}

/// Pure-Rust multi-frame GIF decoder with memory bounds.
pub fn decode_gif_bytes(bytes: &[u8]) -> Result<DecodedAnimation, String> {
    let decoder = GifDecoder::new(Cursor::new(bytes)).map_err(|e| format!("gif open: {e}"))?;
    let raw_frames = decoder
        .into_frames()
        .collect_frames()
        .map_err(|e| format!("gif frames: {e}"))?;

    if raw_frames.is_empty() {
        return Err("empty gif".into());
    }

    let step = (raw_frames.len() / MAX_FRAMES_PER_ANIM).max(1);
    let mut frames = Vec::with_capacity(raw_frames.len().min(MAX_FRAMES_PER_ANIM));
    let mut total_ms = 0u64;
    let mut width = 0u32;
    let mut height = 0u32;

    for (idx, frame) in raw_frames.into_iter().enumerate() {
        if idx % step != 0 || frames.len() >= MAX_FRAMES_PER_ANIM {
            continue;
        }
        let (num, den) = frame.delay().numer_denom_ms();
        let delay = if den == 0 {
            80
        } else {
            ((num as u64) / (den as u64)).clamp(33, 500)
        } * (step as u64);
        let buf = frame.into_buffer();
        width = buf.width();
        height = buf.height();
        total_ms += delay;
        frames.push(DecodedFrame {
            handle: iced_img::Handle::from_rgba(width, height, buf.into_raw()),
            delay_ms: delay,
        });
    }

    Ok(DecodedAnimation {
        frames,
        total_duration_ms: total_ms.max(60),
        width,
        height,
    })
}

/// Pure-Rust WebP decoder supporting BOTH static transparent stickers and animated WebP.
pub fn decode_webp_bytes(bytes: &[u8]) -> Result<DecodedAnimation, String> {
    let decoder = WebPDecoder::new(Cursor::new(bytes)).map_err(|e| format!("webp open: {e}"))?;
    if decoder.has_animation() {
        let raw_frames = decoder
            .into_frames()
            .collect_frames()
            .map_err(|e| format!("webp frames: {e}"))?;
        if !raw_frames.is_empty() {
            let step = (raw_frames.len() / MAX_FRAMES_PER_ANIM).max(1);
            let mut frames = Vec::new();
            let mut total_ms = 0u64;
            let mut width = 0u32;
            let mut height = 0u32;
            for (idx, frame) in raw_frames.into_iter().enumerate() {
                if idx % step != 0 || frames.len() >= MAX_FRAMES_PER_ANIM {
                    continue;
                }
                let (num, den) = frame.delay().numer_denom_ms();
                let delay = if den == 0 {
                    70
                } else {
                    ((num as u64) / (den as u64)).clamp(33, 500)
                } * (step as u64);
                let buf = frame.into_buffer();
                width = buf.width();
                height = buf.height();
                total_ms += delay;
                frames.push(DecodedFrame {
                    handle: iced_img::Handle::from_rgba(width, height, buf.into_raw()),
                    delay_ms: delay,
                });
            }
            if !frames.is_empty() {
                return Ok(DecodedAnimation {
                    frames,
                    total_duration_ms: total_ms.max(60),
                    width,
                    height,
                });
            }
        }
    }

    let img = image::load_from_memory(bytes).map_err(|e| format!("webp static: {e}"))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(DecodedAnimation {
        frames: vec![DecodedFrame {
            handle: iced_img::Handle::from_rgba(w, h, rgba.into_raw()),
            delay_ms: 1000,
        }],
        total_duration_ms: 1000,
        width: w,
        height: h,
    })
}

/// Extracts lightweight scaled frames from a Telegram `.mp4` GIF or `.webm` video sticker
/// using system `ffmpeg` into a cache folder, returning a `DecodedAnimation` ready for GPU rendering.
pub fn extract_video_animation_ffmpeg(
    video_path: &Path,
    frames_root: &Path,
) -> Result<DecodedAnimation, String> {
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("anim");
    let out_dir = frames_root.join(stem);
    let _ = std::fs::create_dir_all(&out_dir);

    let first_frame = out_dir.join("frame_01.png");
    if !first_frame.exists() {
        let pattern = out_dir.join("frame_%02d.png");
        let status = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-i",
                &video_path.to_string_lossy(),
                "-vf",
                "fps=12,scale='min(260,iw)':-2",
                "-frames:v",
                "24",
                &pattern.to_string_lossy(),
            ])
            .status()
            .map_err(|e| format!("ffmpeg spawn failed: {e}"))?;
        if !status.success() {
            return Err("ffmpeg decode failed".into());
        }
    }

    let mut frame_paths: Vec<PathBuf> = std::fs::read_dir(&out_dir)
        .map_err(|e| format!("read frames dir: {e}"))?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
        .collect();
    frame_paths.sort();

    let mut frames = Vec::with_capacity(frame_paths.len());
    let mut width = 0u32;
    let mut height = 0u32;
    let delay_ms = 83u64; // ~12fps smooth loop
    for p in frame_paths.into_iter().take(24) {
        if let Ok(bytes) = std::fs::read(&p) {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                width = rgba.width();
                height = rgba.height();
                frames.push(DecodedFrame {
                    handle: iced_img::Handle::from_rgba(width, height, rgba.into_raw()),
                    delay_ms,
                });
            }
        }
    }

    if frames.is_empty() {
        return Err("no frames extracted".into());
    }
    let total_duration_ms = (frames.len() as u64) * delay_ms;
    Ok(DecodedAnimation {
        frames,
        total_duration_ms,
        width,
        height,
    })
}

/// Writes a built-in GIF or WebP sticker to `media_cache/builtin/` so it can be uploaded
/// to real Telegram or referenced by `local_path`.
pub fn materialize_builtin(cache_dir: &Path, asset: &BuiltinAsset) -> PathBuf {
    let dir = cache_dir.join("builtin");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.{}", asset.id, asset.ext));
    if !path.exists() {
        let _ = std::fs::write(&path, asset.bytes);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_builtin_animated_gifs_with_multiple_frames() {
        for gif in BUILTIN_GIFS {
            let anim = decode_gif_bytes(gif.bytes).expect("valid builtin gif");
            assert!(
                anim.frames.len() >= 8,
                "gif {} should have >=8 frames, got {}",
                gif.id,
                anim.frames.len()
            );
            assert!(anim.is_animated());
            assert!(anim.frame_at(0).is_some());
            assert!(anim.frame_at(350).is_some());
        }
    }

    #[test]
    fn decodes_builtin_webp_stickers() {
        for st in BUILTIN_STICKERS {
            let anim = decode_webp_bytes(st.bytes).expect("valid builtin webp sticker");
            assert_eq!(anim.width, 256);
            assert_eq!(anim.height, 256);
            assert!(anim.frame_at(0).is_some());
        }
    }
}

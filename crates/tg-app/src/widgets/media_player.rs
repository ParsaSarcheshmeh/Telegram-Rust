//! Real Telegram Media Decoder & Animation Engine:
//! - `.tgs` (Telegram Animated Lottie Stickers, gzipped JSON) -> Full ThorVG 1.1.2 Lottie renderer
//! - `.webm` (Telegram Video Stickers) -> FFmpeg `libvpx-vp9` alpha-preserving RGBA frame extraction
//! - `.mp4` (Telegram Looping GIFs / Animations) -> FFmpeg frame extraction
//! - `.webp` (Static & Animated Telegram WebP Stickers) -> Pure-Rust WebP decoder
//! - `.gif` (Animated GIFs) -> Pure-Rust GIF decoder
//! - `.jpg` / `.png` (Telegram Photos) -> Pure-Rust image decoder

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use flate2::read::GzDecoder;
use iced::widget::image as iced_img;
use image::AnimationDecoder;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use thorvg::{ColorSpace, EngineOption, Paint, Thorvg};

static THORVG_LOCK: Mutex<()> = Mutex::new(());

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

const MAX_CACHED_ITEMS: usize = 72;
const MAX_FRAMES_PER_ANIM: usize = 36;

/// Memory-bounded LRU cache for all decoded Telegram media (`.tgs`, `.webp`, `.webm`, `.mp4`, `.gif`).
pub struct AnimatedMediaCache {
    entries: HashMap<String, DecodedAnimation>,
    lru_order: VecDeque<String>,
    failed: HashSet<String>,
    pending_async: HashSet<String>,
}

impl Default for AnimatedMediaCache {
    fn default() -> Self {
        Self::new()
    }
}

impl AnimatedMediaCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            lru_order: VecDeque::new(),
            failed: HashSet::new(),
            pending_async: HashSet::new(),
        }
    }

    pub fn insert(&mut self, key: String, anim: DecodedAnimation) {
        self.pending_async.remove(&key);
        if self.entries.contains_key(&key) {
            self.entries.insert(key, anim);
            return;
        }
        while self.entries.len() >= MAX_CACHED_ITEMS {
            if let Some(old) = self.lru_order.pop_front() {
                self.entries.remove(&old);
            } else {
                break;
            }
        }
        self.lru_order.push_back(key.clone());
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

    pub fn mark_pending_async(&mut self, key: &str) -> bool {
        if self.entries.contains_key(key)
            || self.failed.contains(key)
            || self.pending_async.contains(key)
        {
            return false;
        }
        self.pending_async.insert(key.to_string());
        true
    }

    pub fn mark_failed(&mut self, key: &str) {
        self.pending_async.remove(key);
        self.failed.insert(key.to_string());
    }

    /// Synchronously decodes fast pure-Rust formats (`.gif`, `.webp`, `.png`, `.jpg`)
    /// from disk if not already cached. Returns `true` if the path needs background
    /// decoding (`.tgs` ThorVG Lottie, `.webm` VP9 video sticker, `.mp4` Telegram GIF).
    pub fn ensure_loaded_path(&mut self, path: &Path) -> bool {
        let key = path.to_string_lossy().to_string();
        if self.entries.contains_key(&key) || self.failed.contains(&key) {
            return false;
        }
        if !path.exists() {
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
            "tgs" | "json" | "mp4" | "webm" => !self.pending_async.contains(&key),
            _ => false,
        }
    }
}

/// Decodes an async media asset on a background worker thread:
/// - `.tgs` / `.json` -> Full ThorVG 1.1.2 Lottie engine (real Telegram animated stickers!)
/// - `.webm` -> FFmpeg `libvpx-vp9` alpha-preserving transparent video sticker frames
/// - `.mp4` -> FFmpeg looping Telegram GIF frames
pub fn decode_async_media(
    path: &Path,
    frames_root: &Path,
    target_px: u32,
) -> Result<DecodedAnimation, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "tgs" | "json" => {
            let bytes = std::fs::read(path).map_err(|e| format!("read tgs: {e}"))?;
            decode_tgs_bytes(&bytes, target_px)
        }
        "webm" => extract_video_animation_ffmpeg(path, frames_root, true),
        "mp4" => extract_video_animation_ffmpeg(path, frames_root, false),
        _ => Err(format!("unsupported async media extension: {ext}")),
    }
}

/// Decodes a real Telegram `.tgs` (gzipped Lottie JSON) or raw Lottie `.json` into crisp
/// transparent RGBA animation frames using the vendored ThorVG 1.1.2 Lottie engine.
pub fn decode_tgs_bytes(bytes: &[u8], target_px: u32) -> Result<DecodedAnimation, String> {
    // 1. Decompress gzip if .tgs (magic header 0x1f 0x8b), otherwise treat as raw JSON
    let json_bytes = if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        let mut decoder = GzDecoder::new(bytes);
        let mut out = Vec::with_capacity(bytes.len() * 4);
        decoder
            .read_to_end(&mut out)
            .map_err(|e| format!("tgs gunzip failed: {e}"))?;
        out
    } else {
        bytes.to_vec()
    };

    let _guard = THORVG_LOCK
        .lock()
        .map_err(|_| "thorvg lock poisoned".to_string())?;

    let engine = Thorvg::init(0).map_err(|e| format!("thorvg init: {e:?}"))?;
    let mut lottie = engine
        .lottie_animation()
        .map_err(|e| format!("thorvg lottie: {e:?}"))?;
    lottie
        .load_data(&json_bytes)
        .map_err(|e| format!("thorvg load lottie: {e:?}"))?;

    let size = target_px.clamp(64, 256);
    lottie
        .set_size(size as f32, size as f32)
        .map_err(|e| format!("thorvg set_size: {e:?}"))?;

    let total_frames = lottie.total_frame().unwrap_or(1.0).max(1.0);
    let duration_secs = lottie.duration().unwrap_or(1.5).clamp(0.2, 12.0);
    let sample_count = (total_frames.round() as usize).clamp(1, 30);
    let delay_ms = ((duration_secs * 1000.0) / sample_count as f32).clamp(33.0, 250.0) as u64;

    let mut canvas = engine
        .sw_canvas(EngineOption::Default)
        .map_err(|e| format!("thorvg canvas: {e:?}"))?;
    let mut buffer = vec![0u32; (size * size) as usize];
    // SAFETY: `buffer` outlives `canvas` within this function scope.
    unsafe {
        canvas
            .set_target(&mut buffer, size, size, size, ColorSpace::ABGR8888S)
            .map_err(|e| format!("thorvg set_target: {e:?}"))?;
    }

    let mut frames = Vec::with_capacity(sample_count);
    for i in 0..sample_count {
        let frame_idx = if sample_count == 1 {
            0.0
        } else {
            (i as f32 / sample_count as f32) * (total_frames - 1.0).max(0.0)
        };
        let _ = lottie.set_frame(frame_idx);
        let _ = canvas.clear();
        if let Some(dup) = lottie.picture().duplicate() {
            if canvas.add(dup).is_ok() {
                if canvas.draw(true).is_ok() && canvas.sync().is_ok() {
                    // ABGR8888S in u32 on little-endian stores bytes in [R, G, B, A] order!
                    let mut rgba = Vec::with_capacity(buffer.len() * 4);
                    for &px in &buffer {
                        rgba.extend_from_slice(&px.to_le_bytes());
                    }
                    frames.push(DecodedFrame {
                        handle: iced_img::Handle::from_rgba(size, size, rgba),
                        delay_ms,
                    });
                }
            }
        }
    }

    if frames.is_empty() {
        return Err("thorvg produced 0 frames".into());
    }

    let total_duration_ms = (frames.len() as u64) * delay_ms;
    Ok(DecodedAnimation {
        frames,
        total_duration_ms,
        width: size,
        height: size,
    })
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
/// using system `ffmpeg`. For `.webm` video stickers, forces `-c:v libvpx-vp9` BEFORE `-i`
/// so VP9 alpha transparency is 100% preserved!
pub fn extract_video_animation_ffmpeg(
    video_path: &Path,
    frames_root: &Path,
    preserve_vp9_alpha: bool,
) -> Result<DecodedAnimation, String> {
    let stem = video_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("anim");
    let out_dir = frames_root.join(if preserve_vp9_alpha {
        format!("vp9_{stem}")
    } else {
        stem.to_string()
    });
    let _ = std::fs::create_dir_all(&out_dir);

    let first_frame = out_dir.join("frame_01.png");
    if !first_frame.exists() {
        let pattern = out_dir.join("frame_%02d.png");
        let mut cmd = std::process::Command::new("ffmpeg");
        cmd.args(["-v", "error", "-y"]);
        if preserve_vp9_alpha {
            // CRITICAL: libvpx-vp9 decoder is required by FFmpeg to decode VP9 alpha channel on Telegram .webm stickers!
            cmd.args(["-c:v", "libvpx-vp9"]);
        }
        cmd.args(["-i", &video_path.to_string_lossy()]);
        if preserve_vp9_alpha {
            cmd.args([
                "-vf",
                "fps=15,scale='min(200,iw)':-2",
                "-pix_fmt",
                "rgba",
                "-frames:v",
                "30",
            ]);
        } else {
            cmd.args([
                "-vf",
                "fps=15,scale='min(280,iw)':-2",
                "-frames:v",
                "30",
            ]);
        }
        cmd.arg(&pattern);
        let status = cmd
            .status()
            .map_err(|e| format!("ffmpeg spawn failed: {e}"))?;
        if !status.success() {
            // Fallback without forced libvpx-vp9 in case codec is vp8/av1
            if preserve_vp9_alpha {
                let fallback = std::process::Command::new("ffmpeg")
                    .args([
                        "-v",
                        "error",
                        "-y",
                        "-i",
                        &video_path.to_string_lossy(),
                        "-vf",
                        "fps=15,scale='min(200,iw)':-2",
                        "-pix_fmt",
                        "rgba",
                        "-frames:v",
                        "30",
                        &pattern.to_string_lossy(),
                    ])
                    .status();
                if !fallback.is_ok_and(|s| s.success()) {
                    return Err("ffmpeg webm decode failed".into());
                }
            } else {
                return Err("ffmpeg mp4 decode failed".into());
            }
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
    let delay_ms = 67u64; // ~15fps smooth Telegram animation loop
    for p in frame_paths.into_iter().take(30) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;

    #[test]
    fn decodes_gzipped_telegram_tgs_lottie_animation() {
        // Minimal valid Telegram .tgs Lottie JSON (animated circle moving across 30 frames)
        let lottie_json = r#"{
            "v":"5.5.2","fr":30,"ip":0,"op":30,"w":512,"h":512,"nm":"tg_test","ddd":0,
            "assets":[],
            "layers":[{
                "ddd":0,"ind":1,"ty":4,"nm":"Circle","sr":1,
                "ks":{
                    "o":{"a":0,"k":100},
                    "r":{"a":0,"k":0},
                    "p":{"a":1,"k":[{"t":0,"s":[128,256,0],"e":[384,256,0]},{"t":30,"s":[384,256,0]}]},
                    "a":{"a":0,"k":[0,0,0]},
                    "s":{"a":0,"k":[100,100,100]}
                },
                "shapes":[
                    {"ty":"el","p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[160,160]},"nm":"E"},
                    {"ty":"fl","c":{"a":0,"k":[0.16,0.67,0.93,1]},"o":{"a":0,"k":100},"nm":"F"}
                ],
                "ip":0,"op":30,"st":0
            }]
        }"#;

        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(lottie_json.as_bytes()).unwrap();
        let tgs_bytes = gz.finish().unwrap();

        let anim = decode_tgs_bytes(&tgs_bytes, 128).expect("valid .tgs decode via ThorVG");
        assert!(anim.frames.len() >= 10, "expected >=10 frames, got {}", anim.frames.len());
        assert_eq!(anim.width, 128);
        assert_eq!(anim.height, 128);
        assert!(anim.is_animated());

        // Verify ThorVG actually rasterized visible non-transparent pixels AND animated them!
        let bytes_f0 = match &anim.frames[0].handle {
            iced_img::Handle::Rgba { pixels, .. } => pixels.as_ref(),
            _ => panic!("expected rgba handle"),
        };
        let bytes_mid = match &anim.frames[anim.frames.len() / 2].handle {
            iced_img::Handle::Rgba { pixels, .. } => pixels.as_ref(),
            _ => panic!("expected rgba handle"),
        };
        let opaque_f0 = bytes_f0.chunks_exact(4).filter(|px| px[3] > 200).count();
        let opaque_mid = bytes_mid.chunks_exact(4).filter(|px| px[3] > 200).count();
        assert!(
            opaque_f0 > 200 && opaque_mid > 200,
            "ThorVG rendered blank pixels! opaque_f0={opaque_f0}, opaque_mid={opaque_mid}"
        );
        assert_ne!(
            bytes_f0, bytes_mid,
            "ThorVG frame 0 and mid-frame should differ for animated Lottie!"
        );
    }
}

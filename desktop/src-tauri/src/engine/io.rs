//! Loading and saving of images.
//!
//! Besides the plain decoding this module takes care of
//!
//! * the EXIF orientation (Pillow's `ImageOps.exif_transpose`),
//! * HEIC / HEIF files (converted with the native `sips` tool on macOS),
//! * the on-disk caches for thumbnails and previews.

use std::path::{Path, PathBuf};

use image::metadata::Orientation;
use image::ImageDecoder;
use sha2::{Digest, Sha256};

use crate::engine::image::Img;

/// The colour transparent pixels are flattened onto (matches the dark UI).
pub const THUMBNAIL_BACKGROUND: [u8; 4] = [24, 24, 27, 255];

/// Loads an image and applies the EXIF orientation.
pub fn load_image(path: &Path) -> Result<Img, String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();

    if matches!(extension.as_str(), "heic" | "heif") {
        return load_heic(path);
    }

    let file = std::fs::File::open(path)
        .map_err(|err| format!("无法打开图片 {}: {err}", path.display()))?;
    let reader = image::ImageReader::new(std::io::BufReader::new(file))
        .with_guessed_format()
        .map_err(|err| format!("无法识别图片格式 {}: {err}", path.display()))?;
    let mut decoder = reader
        .into_decoder()
        .map_err(|err| format!("无法解码图片 {}: {err}", path.display()))?;

    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut dynamic = image::DynamicImage::from_decoder(decoder)
        .map_err(|err| format!("无法解码图片 {}: {err}", path.display()))?;
    dynamic.apply_orientation(orientation);

    Ok(Img::from_rgba8(dynamic.to_rgba8()))
}

/// Loads a HEIC / HEIF image.
///
/// macOS ships `sips`, which converts HEIC files without any extra
/// dependency. On every other platform a clear error is returned.
pub fn load_heic(path: &Path) -> Result<Img, String> {
    #[cfg(target_os = "macos")]
    {
        let temporary = std::env::temp_dir().join(format!(
            "semi-utils-heic-{}-{}.jpg",
            std::process::id(),
            path.file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_default()
        ));
        let status = std::process::Command::new("sips")
            .arg("-s")
            .arg("format")
            .arg("jpeg")
            .arg(path)
            .arg("--out")
            .arg(&temporary)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();

        match status {
            Ok(status) if status.success() => {
                let image = load_image(&temporary);
                let _ = std::fs::remove_file(&temporary);
                image
            }
            _ => {
                let _ = std::fs::remove_file(&temporary);
                Err(format!(
                    "无法转换 HEIC 图片 {} (请安装 sips 或转换为 JPEG)",
                    path.display()
                ))
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        Err(format!(
            "当前平台不支持 HEIC 图片 {} (请转换为 JPEG)",
            path.display()
        ))
    }
}

/// `true` when the path points to a HEIC / HEIF image.
pub fn is_heic(path: &Path) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .map(|value| {
            let value = value.to_ascii_lowercase();
            value == "heic" || value == "heif"
        })
        .unwrap_or(false)
}

/// Scales an image down so that its longest edge is at most `max_size`.
///
/// Like Pillow's `thumbnail()` the image is never scaled up.
pub fn thumbnail(image: &Img, max_size: u32) -> Img {
    let longest = image.width.max(image.height);
    if longest == 0 || longest <= max_size {
        return image.clone();
    }
    let ratio = max_size as f64 / longest as f64;
    let width = ((image.width as f64 * ratio).round() as u32).max(1);
    let height = ((image.height as f64 * ratio).round() as u32).max(1);
    image.resize(width, height)
}

/// Computes the cache file name of a converted image.
///
/// The hash is built from the absolute path, the modification time, the file
/// size and the target size — exactly like `core.util` does it, so that the
/// cache stays valid across restarts.
pub fn cache_name(path: &Path, max_size: u32, prefix: &str, suffix: &str) -> String {
    let absolute = std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string();
    let (mtime_ns, size) = file_stamp(path);

    let mut hasher = Sha256::new();
    hasher.update(format!("{absolute}|{mtime_ns}|{size}|{max_size}|{suffix}").as_bytes());
    format!("{prefix}{}.jpg", hex(&hasher.finalize()))
}

/// Computes the cache file name of a rendered preview.
pub fn preview_cache_name(
    path: &Path,
    template_name: Option<&str>,
    template_content: Option<&str>,
    style_overrides: Option<&serde_json::Value>,
    max_size: u32,
    quality: u8,
) -> String {
    let absolute = std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .to_string_lossy()
        .to_string();
    let (mtime_ns, size) = file_stamp(path);

    // The Python implementation hashes a JSON object with sorted keys.
    let mut payload = serde_json::Map::new();
    payload.insert("path".to_string(), serde_json::Value::String(absolute));
    payload.insert("mtime_ns".to_string(), serde_json::Value::from(mtime_ns));
    payload.insert("size".to_string(), serde_json::Value::from(size));
    payload.insert(
        "template_name".to_string(),
        match template_name {
            Some(name) => serde_json::Value::String(name.to_string()),
            None => serde_json::Value::Null,
        },
    );
    payload.insert(
        "template_content".to_string(),
        match template_content {
            Some(content) => serde_json::Value::String(content.to_string()),
            None => serde_json::Value::Null,
        },
    );
    payload.insert(
        "style_overrides".to_string(),
        style_overrides.cloned().unwrap_or(serde_json::Value::Null),
    );
    payload.insert("max_size".to_string(), serde_json::Value::from(max_size));
    payload.insert("quality".to_string(), serde_json::Value::from(quality));

    let serialized = serde_json::to_string(&serde_json::Value::Object(payload)).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(serialized.as_bytes());
    format!("preview_{}.jpg", hex(&hasher.finalize()))
}

/// Reads the modification time (in nanoseconds) and the size of a file.
fn file_stamp(path: &Path) -> (u64, u64) {
    match std::fs::metadata(path) {
        Ok(metadata) => {
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            (modified as u64, metadata.len())
        }
        Err(_) => (0, 0),
    }
}

/// Formats a digest as a lower case hex string.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Writes a file atomically (temporary file + rename).
pub fn write_atomic(path: &Path, content: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("无法创建目录 {}: {err}", parent.display()))?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, content)
        .map_err(|err| format!("无法写入 {}: {err}", temporary.display()))?;
    std::fs::rename(&temporary, path)
        .map_err(|err| format!("无法重命名 {}: {err}", temporary.display()))?;
    Ok(())
}

/// Returns the absolute path of a file.
pub fn absolute(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_test_photo() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../static/standard1.jpeg")
            .canonicalize()
            .expect("test photo missing");
        let image = load_image(&path).expect("image");
        assert_eq!((image.width, image.height), (8256, 6164));
    }

    #[test]
    fn thumbnails_are_never_scaled_up() {
        let image = Img::new(100, 50, [10, 20, 30, 255]);
        let thumb = thumbnail(&image, 200);
        assert_eq!((thumb.width, thumb.height), (100, 50));

        let thumb = thumbnail(&image, 50);
        assert_eq!((thumb.width, thumb.height), (50, 25));
    }

    #[test]
    fn debug_dims() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../static/standard1.jpeg");
        let f = std::fs::File::open(&path).unwrap();
        let r = std::io::BufReader::new(f);
        let d = image::ImageReader::new(r).with_guessed_format().unwrap().into_decoder().unwrap();
        println!("decoder dims = {:?}", d.dimensions());
        let img = image::load_from_memory_with_format(&std::fs::read(&path).unwrap(), image::ImageFormat::Jpeg).unwrap();
        println!("decoded = {:?}", (img.width(), img.height()));
    }

    #[test]
    fn detects_heic_files() {
        assert!(is_heic(Path::new("/tmp/a.HEIC")));
        assert!(!is_heic(Path::new("/tmp/a.jpg")));
    }
}

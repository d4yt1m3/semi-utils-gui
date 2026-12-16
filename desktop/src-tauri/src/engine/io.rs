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
///
/// For JPEG files, uses `zune-jpeg`'s single-pass SIMD YCbCr -> RGBA decoder
/// directly (eliminating the 152 MB intermediate RGB buffer and single-threaded
/// RGB -> RGBA expansion), falling back to `image::ImageReader` if needed.
pub fn load_image(path: &Path) -> Result<Img, String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();

    if matches!(extension.as_str(), "heic" | "heif") {
        return load_heic(path);
    }

    if matches!(extension.as_str(), "jpg" | "jpeg") {
        if let Ok(img) = load_jpeg_fast(path) {
            return Ok(img);
        }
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

/// Fast single-pass SIMD JPEG -> RGBA loader using `zune-jpeg`.
fn load_jpeg_fast(path: &Path) -> Result<Img, String> {
    use zune_jpeg::zune_core::bytestream::ZCursor;
    use zune_jpeg::zune_core::colorspace::ColorSpace;
    use zune_jpeg::zune_core::options::DecoderOptions;
    use zune_jpeg::JpegDecoder;

    let bytes = std::fs::read(path)
        .map_err(|err| format!("无法读取图片 {}: {err}", path.display()))?;

    // Read EXIF orientation cheaply from the in-memory bytes before decoding.
    let orientation = {
        let mut cursor = std::io::Cursor::new(&bytes);
        exif::Reader::new()
            .read_from_container(&mut cursor)
            .ok()
            .and_then(|ex| ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY).and_then(|f| f.value.get_uint(0)))
            .and_then(|v| Orientation::from_exif(v as u8))
            .unwrap_or(Orientation::NoTransforms)
    };

    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(&bytes), options);
    let data = decoder
        .decode()
        .map_err(|err| format!("zune-jpeg 解码失败: {err:?}"))?;
    let info = decoder
        .info()
        .ok_or_else(|| "zune-jpeg 缺少尺寸信息".to_string())?;

    let (width, height) = (info.width as u32, info.height as u32);
    if data.len() != (width as usize) * (height as usize) * 4 {
        return Err("zune-jpeg 输出缓冲区尺寸不匹配".to_string());
    }

    if orientation == Orientation::NoTransforms {
        return Ok(Img { width, height, data });
    }

    let rgba = image::RgbaImage::from_raw(width, height, data)
        .ok_or_else(|| "无法构造 RGBA 图像".to_string())?;
    let mut dynamic = image::DynamicImage::ImageRgba8(rgba);
    dynamic.apply_orientation(orientation);
    Ok(Img::from_rgba8(dynamic.into_rgba8()))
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
    // Discard previews cached before disabling a filter preserved its source.
    hasher.update(b"render-v3");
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
    use std::io::Write;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)
        .map_err(|err| format!("无法创建目录 {}: {err}", parent.display()))?;
    // A fixed <stem>.tmp can belong to the user or another simultaneous export.
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|err| format!("无法创建临时文件 {}: {err}", parent.display()))?;
    temporary.write_all(content)
        .map_err(|err| format!("无法写入 {}: {err}", path.display()))?;
    temporary.persist(path)
        .map_err(|err| format!("无法保存 {}: {err}", path.display()))?;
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

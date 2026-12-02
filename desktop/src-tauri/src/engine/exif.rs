//! EXIF extraction.
//!
//! The Python implementation shells out to `exiftool`; the desktop build
//! bundles `exiftool` next to the application, but the folder is empty in
//! most checkouts. Therefore a pure Rust fallback (based on `kamadak-exif`)
//! is implemented as well — the engine always returns EXIF data, even when
//! `exiftool` is not available.
//!
//! The keys are normalised exactly like `core.util.get_exif` does it, so all
//! templates keep working (`CameraModelName`, `FocalLengthIn35mmFormat`,
//! `AperatureValue`, `FNumber`, `ShutterSpeed`, `ISO`, `LensModel`,
//! `DateTimeOriginal`, `ImageWidth`, `ImageHeight`, `Make`, ...).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use image::ImageDecoder;

/// Environment variable that overrides the location of `exiftool`.
pub const ENV_EXIFTOOL_PATH: &str = "SEMI_UTILS_EXIFTOOL_PATH";

/// The EXIF data of a photo (exiftool compatible keys).
pub type ExifData = BTreeMap<String, String>;

/// Reads the EXIF data of the given file.
///
/// Fast path: for JPEG/TIFF/PNG/WebP files, try pure-Rust `kamadak-exif` first
/// (~0.3 ms, zero subprocess spawn). Only fall back to external `exiftool` when
/// pure-Rust parsing finds no camera metadata (e.g. HEIC/RAW/MakerNotes).
pub fn read_exif(path: &Path) -> ExifData {
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .map(|v| v.to_ascii_lowercase())
        .unwrap_or_default();

    let try_fast_rust = matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "tif" | "tiff" | "png" | "webp"
    );
    if try_fast_rust {
        let fast = read_exif_pure_rust(path);
        // If we extracted core camera metadata (or if exiftool isn't available), return immediately!
        if fast.contains_key("CameraModelName")
            || fast.contains_key("Make")
            || fast.contains_key("ISO")
        {
            return fast;
        }
        if let Some(tool) = find_exiftool() {
            if let Some(data) = read_exif_with_exiftool(&tool, path) {
                return data;
            }
        }
        return fast;
    }

    if let Some(tool) = find_exiftool() {
        if let Some(data) = read_exif_with_exiftool(&tool, path) {
            return data;
        }
    }
    read_exif_pure_rust(path)
}

/// Locates the `exiftool` executable.
///
/// The lookup order matches `core.util.get_exiftool_path`:
///
/// 1. `SEMI_UTILS_EXIFTOOL_PATH`
/// 2. The bundled ExifTool beside the executable or in macOS Resources.
/// 3. `./exiftool/exiftool`
/// 4. `exiftool` on the `PATH`
pub fn find_exiftool() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "exiftool.exe"
    } else {
        "exiftool"
    };

    if let Ok(value) = std::env::var(ENV_EXIFTOOL_PATH) {
        let candidate = PathBuf::from(value);
        if candidate.exists() {
            return Some(candidate);
        }
        log::warn!("{} 不存在: {}", ENV_EXIFTOOL_PATH, candidate.display());
    }

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(parent) = current_exe.parent() {
            #[cfg(target_os = "macos")]
            {
                let candidate = parent.join("../Resources/exiftool").join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
            let candidate = parent.join("exiftool").join(name);
            if candidate.exists() {
                return Some(candidate);
            }
            let candidate = parent.join("..").join("exiftool").join(name);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }

    let candidate = PathBuf::from("exiftool").join(name);
    if candidate.exists() {
        return Some(candidate);
    }

    which("exiftool")
}

/// Looks a program up in the `PATH`.
fn which(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let extensions: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string())
            .split(';')
            .map(|value| value.to_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };

    for directory in std::env::split_paths(&path) {
        for extension in &extensions {
            let candidate = directory.join(format!("{program}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Runs `exiftool` and parses its output.
fn read_exif_with_exiftool(tool: &Path, path: &Path) -> Option<ExifData> {
    let output = Command::new(tool)
        .arg("-d")
        .arg("%Y-%m-%d %H:%M:%S%3f%z")
        .arg(path)
        .output()
        .ok()?;

    if !output.status.success() && output.stdout.is_empty() {
        return None;
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut data = ExifData::new();

    for line in text.lines() {
        // The key is separated from the value by the first colon.
        let Some(position) = line.find(':') else {
            continue;
        };
        let key = line[..position]
            .trim()
            .chars()
            .filter(|character| !character.is_whitespace() && *character != '/')
            .collect::<String>();
        let value = line[position + 1..].trim().to_string();
        if key.is_empty() {
            continue;
        }
        // Pillow drops every non ASCII character of the value.
        let value: String = value
            .chars()
            .filter(|character| character.is_ascii())
            .collect();
        data.insert(key, value);
    }

    Some(data)
}

/// Reads the EXIF data without any external tool.
pub fn read_exif_pure_rust(path: &Path) -> ExifData {
    let mut data = ExifData::new();

    // The dimensions are always available — even without any EXIF block.
    if let Some((width, height)) = image_dimensions(path) {
        data.insert("ImageWidth".to_string(), width.to_string());
        data.insert("ImageHeight".to_string(), height.to_string());
        data.insert("ImageSize".to_string(), format!("{width}x{height}"));
    }

    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(err) => {
            log::debug!("无法打开 {}: {err}", path.display());
            return data;
        }
    };
    let mut reader = std::io::BufReader::new(&file);
    let exif = match exif::Reader::new().read_from_container(&mut reader) {
        Ok(exif) => exif,
        Err(err) => {
            log::debug!("无法解析 EXIF {}: {err}", path.display());
            return data;
        }
    };

    let simple: &[(exif::Tag, &str)] = &[
        (exif::Tag::Make, "Make"),
        (exif::Tag::Model, "Model"),
        (exif::Tag::LensModel, "LensModel"),
        (exif::Tag::LensMake, "LensMake"),
        (exif::Tag::Software, "Software"),
        (exif::Tag::DateTimeOriginal, "DateTimeOriginal"),
        (exif::Tag::DateTimeDigitized, "CreateDate"),
        (exif::Tag::DateTime, "ModifyDate"),
        (exif::Tag::ColorSpace, "ColorSpace"),
        (exif::Tag::Artist, "Artist"),
        (exif::Tag::Copyright, "Copyright"),
    ];

    for (tag, key) in simple {
        if let Some(value) = read_field(&exif, *tag) {
            data.insert((*key).to_string(), value);
        }
    }

    read_gps(&exif, &mut data);

    // `exiftool` exposes the raw model name as `CameraModelName`.
    if let Some(model) = data.get("Model").cloned() {
        data.entry("CameraModelName".to_string()).or_insert(model);
    }

    if let Some(value) = read_field(&exif, exif::Tag::FNumber) {
        data.insert("FNumber".to_string(), value);
    }
    if let Some(value) = read_field(&exif, exif::Tag::ApertureValue) {
        data.insert("ApertureValue".to_string(), value);
    }
    if let Some(value) = read_field(&exif, exif::Tag::FocalLength) {
        data.insert("FocalLength".to_string(), value);
    }
    if let Some(value) = read_field(&exif, exif::Tag::FocalLengthIn35mmFilm) {
        data.insert("FocalLengthIn35mmFormat".to_string(), value);
    }
    if let Some(value) = read_field(&exif, exif::Tag::PhotographicSensitivity) {
        data.insert("ISO".to_string(), value);
    } else if let Some(value) = read_field(&exif, exif::Tag::ISOSpeed) {
        data.insert("ISO".to_string(), value);
    }
    if let Some(value) = read_field(&exif, exif::Tag::PixelXDimension) {
        data.insert("ExifImageWidth".to_string(), value);
    }
    if let Some(value) = read_field(&exif, exif::Tag::PixelYDimension) {
        data.insert("ExifImageHeight".to_string(), value);
    }

    let apex = read_rational(&exif, exif::Tag::ShutterSpeedValue);
    if let Some(apex) = apex {
        data.insert("ShutterSpeedValue".to_string(), format_apex(apex));
    }
    if let Some(seconds) = read_rational(&exif, exif::Tag::ExposureTime)
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
    {
        let shutter = if seconds < 1.0 {
            format!("1/{:.0}", seconds.recip())
        } else {
            format_rational(seconds)
        };
        data.insert("ShutterSpeed".to_string(), shutter);
    } else if let Some(apex) = apex {
        data.insert("ShutterSpeed".to_string(), format_shutter_speed(-apex));
    }

    data
}

fn read_gps(exif: &exif::Exif, data: &mut ExifData) {
    for (tag, reference, key, ref_key, positive, negative, limit) in [
        (
            exif::Tag::GPSLatitude,
            exif::Tag::GPSLatitudeRef,
            "GPSLatitude",
            "GPSLatitudeRef",
            "N",
            "S",
            90.0,
        ),
        (
            exif::Tag::GPSLongitude,
            exif::Tag::GPSLongitudeRef,
            "GPSLongitude",
            "GPSLongitudeRef",
            "E",
            "W",
            180.0,
        ),
    ] {
        let Some(field) = exif.get_field(tag, exif::In::PRIMARY) else {
            continue;
        };
        let exif::Value::Rational(values) = &field.value else {
            continue;
        };
        let [degrees, minutes, seconds] = values.as_slice() else {
            continue;
        };
        let Some(direction) = read_field(exif, reference) else {
            continue;
        };
        let direction = direction.trim();
        let coordinate = degrees.to_f64() + minutes.to_f64() / 60.0 + seconds.to_f64() / 3600.0;
        if (positive == direction || negative == direction) && (0.0..=limit).contains(&coordinate) {
            data.insert(key.into(), format!("{coordinate:.5}"));
            data.insert(ref_key.into(), direction.into());
        }
    }
}

pub(super) fn embedded_place(path: &Path) -> Option<String> {
    let tool = find_exiftool()?;
    let output = Command::new(tool)
        .args([
            "-j",
            "-Country",
            "-Country-PrimaryLocationName",
            "-State",
            "-Province-State",
            "-City",
            "-Location",
            "--",
        ])
        .arg(path)
        .output()
        .ok()?;
    let rows: Vec<serde_json::Value> = serde_json::from_slice(&output.stdout).ok()?;
    let row = rows.first()?;
    let mut parts = Vec::new();
    for fields in [
        &["Country", "Country-PrimaryLocationName"][..],
        &["State", "Province-State"],
        &["City"],
        &["Location"],
    ] {
        if let Some(value) = fields
            .iter()
            .filter_map(|key| row.get(*key)?.as_str())
            .map(str::trim)
            .find(|value| !value.is_empty())
        {
            if !parts.contains(&value) {
                parts.push(value);
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join("·"))
}

/// Reads the dimensions of an image without decoding the pixels.
fn image_dimensions(path: &Path) -> Option<(u32, u32)> {
    let file = std::fs::File::open(path).ok()?;
    let reader = std::io::BufReader::new(file);
    let decoder = ::image::ImageReader::new(reader)
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    Some(decoder.dimensions())
}

/// Reads a field and formats it the way `exiftool` would.
fn read_field(exif: &exif::Exif, tag: exif::Tag) -> Option<String> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    let value = &field.value;
    match value {
        exif::Value::Ascii(values) => Some(
            values
                .iter()
                .map(|value| String::from_utf8_lossy(value).trim_end().to_string())
                .collect::<Vec<_>>()
                .join(" "),
        ),
        exif::Value::Short(values) => Some(join_numbers(values.iter().copied())),
        exif::Value::Long(values) => Some(join_numbers(values.iter().copied())),
        exif::Value::Rational(values) => Some(
            values
                .iter()
                .map(|value| format_rational(value.to_f64()))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        exif::Value::SRational(values) => Some(
            values
                .iter()
                .map(|value| format_rational(value.to_f64()))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        exif::Value::Byte(values) => Some(join_numbers(values.iter().copied())),
        exif::Value::SByte(values) => Some(join_numbers(values.iter().copied())),
        exif::Value::SShort(values) => Some(join_numbers(values.iter().copied())),
        exif::Value::SLong(values) => Some(join_numbers(values.iter().copied())),
        exif::Value::Float(values) => Some(
            values
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join(" "),
        ),
        exif::Value::Double(values) => Some(
            values
                .iter()
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join(" "),
        ),
        exif::Value::Undefined(values, _) => Some(join_numbers(values.iter().copied())),
        _ => Some(field.display_value().to_string()),
    }
}

/// Joins a list of numbers.
fn join_numbers<T: std::fmt::Display>(values: impl Iterator<Item = T>) -> String {
    values
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Reads the first rational value of a field.
fn read_rational(exif: &exif::Exif, tag: exif::Tag) -> Option<f64> {
    let field = exif.get_field(tag, exif::In::PRIMARY)?;
    match &field.value {
        exif::Value::Rational(values) => values.first().map(|value| value.to_f64()),
        exif::Value::SRational(values) => values.first().map(|value| value.to_f64()),
        _ => None,
    }
}

/// Formats a rational number the way `exiftool` does.
fn format_rational(number: f64) -> String {
    if (number - number.round()).abs() < 1e-9 {
        format!("{}", number.round() as i64)
    } else {
        format!("{number:.2}")
    }
}

/// Formats an APEX value.
fn format_apex(value: f64) -> String {
    format!("{value:.4}")
}

/// Formats an APEX shutter speed like `exiftool` (`1/125` or `2.5`).
fn format_shutter_speed(apex: f64) -> String {
    if apex < 0.0 {
        let denominator = 2f64.powf(-apex);
        let rounded = denominator.round() as i64;
        if rounded > 0 {
            format!("1/{rounded}")
        } else {
            format!("{apex:.4}")
        }
    } else {
        let seconds = 2f64.powf(apex);
        format!("{seconds:.1}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_apex_values() {
        assert_eq!(format_shutter_speed(-6.9658), "1/125");
        assert_eq!(format_shutter_speed(1.3219), "2.5");
    }

    #[test]
    fn reads_dimensions_of_a_real_photo() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../static/standard1.jpeg")
            .canonicalize()
            .expect("test photo missing");
        let (width, height) = image_dimensions(&path).expect("dimensions");
        assert_eq!((width, height), (8256, 6164));
    }

    #[test]
    fn exif_of_the_test_photo_contains_the_dimensions() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../static/standard1.jpeg")
            .canonicalize()
            .expect("test photo missing");
        let data = read_exif_pure_rust(&path);
        assert_eq!(data.get("ImageWidth").map(String::as_str), Some("8256"));
        assert_eq!(data.get("ImageHeight").map(String::as_str), Some("6164"));
    }
}

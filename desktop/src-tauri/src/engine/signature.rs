//! The signature engine — PNG signatures stamped onto the exported photo.
//!
//! A *signature* is a transparent PNG (the artist's mark) plus a small set of
//! placement options (anchor, size, opacity, margin). The options live in a
//! sidecar `.json` file next to the PNG so that a signature can be shared as a
//! pair of files.
//!
//! The module contains three pieces:
//!
//! * [`SignatureSpec`] — the serialisable description of a signature (what the
//!   frontend persists and what the renderer consumes).
//! * [`signature`] — the `signature` processor of the pipeline: it stamps the
//!   PNG onto the current buffer.
//! * [`presets`] — the built-in signatures that ship with the application.
//!
//! The processor is deliberately *independent* of the visual templates: it can
//! be appended to any template (or used on its own) and it always renders on
//! top of the photo.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::engine::image::Img;
use crate::engine::pipeline::PipelineContext;
use crate::engine::Resources;

/// The anchor of a signature on the photo.
///
/// The nine anchors mirror the CSS-like naming of the visual editors: the
/// signature is aligned to the corresponding corner / edge / center of the
/// photo and then shifted by the margin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Default for SignatureAnchor {
    fn default() -> Self {
        SignatureAnchor::BottomRight
    }
}

impl SignatureAnchor {
    /// Parses an anchor out of its name.
    pub fn from_name(name: &str) -> Option<SignatureAnchor> {
        match name
            .trim()
            .to_ascii_lowercase()
            .replace(['-', ' '], "_")
            .as_str()
        {
            "top_left" | "topleft" | "left_top" => Some(SignatureAnchor::TopLeft),
            "top_center" | "topcentre" | "top" => Some(SignatureAnchor::TopCenter),
            "top_right" | "topright" | "right_top" => Some(SignatureAnchor::TopRight),
            "middle_left" | "middleleft" | "left" => Some(SignatureAnchor::MiddleLeft),
            "center" | "centre" | "middle" => Some(SignatureAnchor::Center),
            "middle_right" | "middleright" | "right" => Some(SignatureAnchor::MiddleRight),
            "bottom_left" | "bottomleft" | "left_bottom" => Some(SignatureAnchor::BottomLeft),
            "bottom_center" | "bottomcentre" | "bottom" => Some(SignatureAnchor::BottomCenter),
            "bottom_right" | "bottomright" | "right_bottom" => Some(SignatureAnchor::BottomRight),
            _ => None,
        }
    }

    /// The name of the anchor (used on the wire and in the templates).
    pub fn name(self) -> &'static str {
        match self {
            SignatureAnchor::TopLeft => "top_left",
            SignatureAnchor::TopCenter => "top_center",
            SignatureAnchor::TopRight => "top_right",
            SignatureAnchor::MiddleLeft => "middle_left",
            SignatureAnchor::Center => "center",
            SignatureAnchor::MiddleRight => "middle_right",
            SignatureAnchor::BottomLeft => "bottom_left",
            SignatureAnchor::BottomCenter => "bottom_center",
            SignatureAnchor::BottomRight => "bottom_right",
        }
    }

    /// The horizontal component of the anchor (`-1` = left, `0` = center, `1` = right).
    fn horizontal(self) -> i32 {
        match self {
            SignatureAnchor::TopLeft
            | SignatureAnchor::MiddleLeft
            | SignatureAnchor::BottomLeft => -1,
            SignatureAnchor::TopCenter
            | SignatureAnchor::Center
            | SignatureAnchor::BottomCenter => 0,
            SignatureAnchor::TopRight
            | SignatureAnchor::MiddleRight
            | SignatureAnchor::BottomRight => 1,
        }
    }

    /// The vertical component of the anchor (`-1` = top, `0` = center, `1` = bottom).
    fn vertical(self) -> i32 {
        match self {
            SignatureAnchor::TopLeft | SignatureAnchor::TopCenter | SignatureAnchor::TopRight => -1,
            SignatureAnchor::MiddleLeft
            | SignatureAnchor::Center
            | SignatureAnchor::MiddleRight => 0,
            SignatureAnchor::BottomLeft
            | SignatureAnchor::BottomCenter
            | SignatureAnchor::BottomRight => 1,
        }
    }
}

/// How the size of a signature is expressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignatureSizeMode {
    /// The width is a percentage of the photo width.
    Percent,
    /// The width is an absolute number of pixels.
    Absolute,
}

impl Default for SignatureSizeMode {
    fn default() -> Self {
        SignatureSizeMode::Percent
    }
}

/// The description of a signature.
///
/// The very same structure is used by the frontend (`SignatureSpec` in
/// `lib/types.ts`), by the `signature` processor and by the `.json` sidecar of
/// a signature on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SignatureSpec {
    /// The identifier of the signature (the file name without the extension).
    pub id: String,
    /// The display name of the signature.
    #[serde(default)]
    pub name: String,
    /// The file name of the PNG inside the signature folder.
    #[serde(default)]
    pub png: String,
    /// The anchor of the signature.
    #[serde(default)]
    pub anchor: SignatureAnchor,
    /// The mode of `width`.
    #[serde(default)]
    pub size_mode: SignatureSizeMode,
    /// The width of the signature (percent of the photo width or pixels).
    #[serde(default = "default_width")]
    pub width: f64,
    /// The opacity of the signature (`0.0` – `1.0`).
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    /// The margin in percent of the photo width (horizontal).
    #[serde(default = "default_margin")]
    pub margin_x: f64,
    /// The margin in percent of the photo height (vertical).
    #[serde(default = "default_margin")]
    pub margin_y: f64,
    /// An offset as a percentage of the corresponding photo axis.
    #[serde(default)]
    pub offset_x: f64,
    /// An offset as a percentage of the corresponding photo axis.
    #[serde(default)]
    pub offset_y: f64,
    /// `true` when the signature was shipped with the application.
    #[serde(default)]
    pub builtin: bool,
}

fn default_width() -> f64 {
    18.0
}

fn default_opacity() -> f64 {
    1.0
}

fn default_margin() -> f64 {
    3.0
}

impl Default for SignatureSpec {
    fn default() -> Self {
        SignatureSpec {
            id: String::new(),
            name: String::new(),
            png: String::new(),
            anchor: SignatureAnchor::default(),
            size_mode: SignatureSizeMode::default(),
            width: default_width(),
            opacity: default_opacity(),
            margin_x: default_margin(),
            margin_y: default_margin(),
            offset_x: 0.0,
            offset_y: 0.0,
            builtin: false,
        }
    }
}

impl SignatureSpec {
    /// The width of the signature in pixels for a photo of `photo_width` pixels.
    ///
    /// In [`SignatureSizeMode::Percent`] the width is a percentage of the
    /// *short edge* of the photo: a signature has to keep its visual weight
    /// on a panoramic photo as well, therefore it is sized after the smaller
    /// side. In [`SignatureSizeMode::Absolute`] it is a plain number of pixels.
    pub fn pixel_width(&self, photo_width: u32, photo_height: u32) -> u32 {
        let short_edge = photo_width.min(photo_height).max(1);
        let raw = match self.size_mode {
            SignatureSizeMode::Percent => short_edge as f64 * self.width.clamp(1.0, 100.0) / 100.0,
            SignatureSizeMode::Absolute => self.width.max(1.0),
        };
        raw.round().max(1.0) as u32
    }

    /// Reads a spec out of a JSON object (the `signature` processor config).
    pub fn from_json(value: &Json) -> SignatureSpec {
        let object = value.as_object();
        let get_str = |key: &str| -> Option<String> {
            object
                .and_then(|object| object.get(key))
                .and_then(|value| value.as_str().map(|text| text.to_string()))
        };
        let get_f64 = |key: &str, fallback: f64| -> f64 {
            object
                .and_then(|object| object.get(key))
                .and_then(|value| {
                    value.as_f64().or_else(|| {
                        value
                            .as_str()
                            .and_then(|text| text.trim().parse::<f64>().ok())
                    })
                })
                .unwrap_or(fallback)
        };

        let anchor = get_str("anchor")
            .and_then(|name| SignatureAnchor::from_name(&name))
            .unwrap_or_default();
        let size_mode = match get_str("size_mode")
            .or_else(|| get_str("size"))
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("absolute") | Some("px") | Some("pixels") => SignatureSizeMode::Absolute,
            _ => SignatureSizeMode::Percent,
        };

        SignatureSpec {
            id: get_str("signature_id")
                .or_else(|| get_str("id"))
                .unwrap_or_default(),
            name: get_str("name").unwrap_or_default(),
            png: get_str("png").unwrap_or_default(),
            anchor,
            size_mode,
            width: get_f64("width", default_width()),
            opacity: get_f64("opacity", default_opacity()),
            margin_x: get_f64("margin_x", default_margin()),
            margin_y: get_f64("margin_y", default_margin()),
            offset_x: get_f64("offset_x", 0.0),
            offset_y: get_f64("offset_y", 0.0),
            builtin: object
                .and_then(|object| object.get("builtin"))
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
        }
    }

    /// The file name of the PNG of this signature.
    ///
    /// Falls back to `<id>.png` when the sidecar does not name one.
    pub fn png_file_name(&self) -> String {
        let png = self.png.trim();
        if png.is_empty() {
            format!("{}.png", self.id)
        } else {
            png.to_string()
        }
    }
}

/// The cache of the decoded signature PNGs (keyed by their absolute path).
type PngCache = Arc<Mutex<std::collections::HashMap<PathBuf, Arc<Img>>>>;

fn png_cache() -> PngCache {
    static CACHE: OnceLock<PngCache> = OnceLock::new();
    Arc::clone(CACHE.get_or_init(|| Arc::new(Mutex::new(std::collections::HashMap::new()))))
}

/// Loads the PNG of a signature (cached across renders).
pub fn load_signature_png(path: &Path) -> Result<Arc<Img>, String> {
    let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());

    let cache = png_cache();
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&key) {
            return Ok(Arc::clone(cached));
        }
    }

    let image = Arc::new(crate::engine::io::load_image(path)?);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(key, Arc::clone(&image));
    }
    Ok(image)
}

/// Resolves the PNG of a signature inside the signature folder.
pub fn resolve_png(spec: &SignatureSpec, signatures_dir: &Path) -> Result<PathBuf, String> {
    let file_name = spec.png_file_name();
    // Reject any attempt to escape the signature folder.
    if file_name.contains('/') || file_name.contains('\\') || file_name.contains("..") {
        return Err(format!("签名图片名称无效: {file_name}"));
    }
    let path = signatures_dir.join(&file_name);
    if path.is_file() {
        return Ok(path);
    }
    // Fall back to `<id>.png` — the sidecar may reference a renamed file.
    // The identifier is validated as well, it may come from an override.
    if crate::commands::signatures::validate_signature_id(&spec.id).is_ok() {
        let fallback = signatures_dir.join(format!("{}.png", spec.id.trim()));
        if fallback.is_file() {
            return Ok(fallback);
        }
    }
    Err(format!("找不到签名图片: {}", path.display()))
}

/// Reads the spec of a signature out of its sidecar.
///
/// The sidecar is the source of truth of a stored signature; a missing or
/// broken sidecar falls back to the built-in defaults.
pub fn read_sidecar(signatures_dir: &Path, id: &str) -> SignatureSpec {
    let mut stored = SignatureSpec::default();

    // The identifier may come from an override — it must never escape the
    // signature folder.
    if crate::commands::signatures::validate_signature_id(id).is_err() {
        return stored;
    }

    let sidecar = signatures_dir.join(format!("{}.json", id.trim()));
    if sidecar.is_file() {
        if let Ok(content) = std::fs::read_to_string(&sidecar) {
            match serde_json::from_str::<SignatureSpec>(&content) {
                Ok(parsed) => stored = parsed,
                Err(err) => log::warn!("无法解析签名 {}: {err}", sidecar.display()),
            }
        }
    }
    stored.id = id.trim().to_string();
    if stored.png.trim().is_empty() {
        stored.png = format!("{}.png", id.trim());
    }
    if stored.name.trim().is_empty() {
        stored.name = id.to_string();
    }
    stored
}

/// Computes the rectangle the signature is drawn into.
///
/// Returns `(x, y, width, height)` in pixels.
///
/// The width is derived from [`SignatureSpec::pixel_width`] (a percentage of
/// the photo width or an absolute number of pixels) and is never allowed to
/// grow beyond the photo. The height always follows the aspect ratio of the
/// PNG. The offsets are percentages of the corresponding photo axis, exactly
/// like the margins.
pub fn signature_rect(spec: &SignatureSpec, photo: &Img, png: &Img) -> (i64, i64, u32, u32) {
    // The signature must not be taller than the photo.
    let max_width = if png.height == 0 {
        photo.width
    } else {
        let ratio = png.height as f64 / png.width as f64;
        ((photo.height as f64 / ratio).floor() as u32).clamp(1, photo.width.max(1))
    };

    let target_width = spec
        .pixel_width(photo.width, photo.height)
        .min(max_width)
        .max(1);
    let target_height = if png.width == 0 || png.height == 0 {
        0
    } else {
        let ratio = png.height as f64 / png.width as f64;
        ((target_width as f64 * ratio).round() as u32).clamp(1, photo.height.max(1))
    };

    let margin_x = (photo.width as f64 * spec.margin_x.max(0.0) / 100.0).round() as i64;
    let margin_y = (photo.height as f64 * spec.margin_y.max(0.0) / 100.0).round() as i64;

    let anchor_x = match spec.anchor.horizontal() {
        -1 => margin_x,
        0 => (photo.width as i64 - target_width as i64) / 2,
        _ => photo.width as i64 - target_width as i64 - margin_x,
    };
    let anchor_y = match spec.anchor.vertical() {
        -1 => margin_y,
        0 => (photo.height as i64 - target_height as i64) / 2,
        _ => photo.height as i64 - target_height as i64 - margin_y,
    };

    // The offsets are percentages of the corresponding axis — the very same
    // unit the frontend uses while the signature is dragged around.
    let offset_x = (photo.width as f64 * spec.offset_x.clamp(-100.0, 100.0) / 100.0).round() as i64;
    let offset_y = (photo.height as f64 * spec.offset_y.clamp(-100.0, 100.0) / 100.0).round() as i64;

    (
        (anchor_x + offset_x).clamp(0, photo.width.saturating_sub(target_width) as i64),
        (anchor_y + offset_y).clamp(0, photo.height.saturating_sub(target_height) as i64),
        target_width,
        target_height,
    )
}

/// Applies the opacity of a signature to its PNG.
pub fn with_opacity(png: &Img, opacity: f64) -> Img {
    let opacity = opacity.clamp(0.0, 1.0);
    if opacity >= 0.999 {
        return png.clone();
    }
    let mut image = png.clone();
    let factor = (opacity * 255.0).round() as u32;
    for pixel in image.data.chunks_exact_mut(4) {
        pixel[3] = ((pixel[3] as u32 * factor) / 255).min(255) as u8;
    }
    image
}

/// The `signature` processor — stamps a PNG signature onto the photo.
///
/// The implementation lives in [`crate::engine::filters::signature`] (the
/// signature is a filter like every other one); this function is the
/// entry point of the module and keeps the historic path alive.
///
/// The processor takes either
///
/// * a `signature_id` (the identifier of a signature inside the signature
///   folder) plus the placement options, or
/// * a full `signature` object (the [`SignatureSpec`]).
///
/// The remaining keys (`anchor`, `width`, `opacity`, ...) are the placement
/// options and override the ones of the stored signature.
///
/// The processor is *self-contained*: it resolves the sidecar of the signature
/// itself, therefore a node that only carries a `signature_id` still renders
/// the stored placement options.
pub fn signature(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    crate::engine::filters::signature(context, resources)
}

/// Copies the placement options of an inline object over a spec.
///
/// Only the keys that are actually present are copied — this keeps the stored
/// signature untouched when the node only overrides, say, the anchor.
pub fn merge_inline(spec: &mut SignatureSpec, object: &serde_json::Map<String, Json>) {
    if let Some(name) = object.get("name").and_then(|value| value.as_str()) {
        spec.name = name.to_string();
    }
    if let Some(png) = object.get("png").and_then(|value| value.as_str()) {
        spec.png = png.to_string();
    }
    if let Some(anchor) = object
        .get("anchor")
        .and_then(|value| value.as_str())
        .and_then(SignatureAnchor::from_name)
    {
        spec.anchor = anchor;
    }
    if let Some(mode) = object
        .get("size_mode")
        .or_else(|| object.get("size"))
        .and_then(|value| value.as_str())
    {
        spec.size_mode = match mode.trim().to_ascii_lowercase().as_str() {
            "absolute" | "px" | "pixels" => SignatureSizeMode::Absolute,
            _ => SignatureSizeMode::Percent,
        };
    }
    if let Some(width) = object.get("width").and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|t| t.trim().parse().ok()))
    }) {
        spec.width = width;
    }
    if let Some(opacity) = object.get("opacity").and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|t| t.trim().parse().ok()))
    }) {
        spec.opacity = opacity;
    }
    if let Some(margin_x) = object.get("margin_x").and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|t| t.trim().parse().ok()))
    }) {
        spec.margin_x = margin_x;
    }
    if let Some(margin_y) = object.get("margin_y").and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|t| t.trim().parse().ok()))
    }) {
        spec.margin_y = margin_y;
    }
    if let Some(offset_x) = object.get("offset_x").and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|t| t.trim().parse().ok()))
    }) {
        spec.offset_x = offset_x;
    }
    if let Some(offset_y) = object.get("offset_y").and_then(|value| {
        value
            .as_f64()
            .or_else(|| value.as_str().and_then(|t| t.trim().parse().ok()))
    }) {
        spec.offset_y = offset_y;
    }
}

/// The default spec of a signature that does not exist yet.
pub fn default_spec(id: &str) -> SignatureSpec {
    SignatureSpec {
        id: id.to_string(),
        name: id.to_string(),
        png: format!("{id}.png"),
        ..SignatureSpec::default()
    }
}

/// Reads the signature out of a `style_overrides` object.
///
/// The signature lives under the `signature` key of the overrides; the
/// frontend may also send the flattened form (`signature_id` plus the
/// placement options).
pub fn spec_from_overrides(overrides: Option<&Json>) -> Option<SignatureSpec> {
    let overrides = overrides?.as_object()?;

    // The nested form wins over the flattened one.
    if let Some(object) = overrides
        .get("signature")
        .and_then(|value| value.as_object())
    {
        let mut spec = SignatureSpec::from_json(&Json::Object(object.clone()));
        if spec.id.trim().is_empty() {
            spec.id = overrides
                .get("signature_id")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string();
        }
        if spec.id.trim().is_empty() {
            return None;
        }
        return Some(spec);
    }

    let id = overrides
        .get("signature_id")
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    if id.trim().is_empty() {
        return None;
    }
    Some(SignatureSpec::from_json(&Json::Object(overrides.clone())))
}

/// Appends the `signature` node to a node list.
///
/// The signature is always rendered *last* so that it ends up on top of the
/// watermark block of the template.
///
/// The node carries the *complete* spec (nested under `signature`) so that
/// the processor does not have to look at the disk to find the PNG.
pub fn append_signature_node(nodes: &mut Vec<Json>, spec: &SignatureSpec) {
    let mut node = serde_json::Map::new();
    node.insert(
        "processor_name".to_string(),
        Json::String("signature".to_string()),
    );
    node.insert("signature_id".to_string(), Json::String(spec.id.clone()));

    // The flattened form — the placement options of the node itself.
    node.insert(
        "anchor".to_string(),
        Json::String(spec.anchor.name().to_string()),
    );
    node.insert(
        "size_mode".to_string(),
        Json::String(
            match spec.size_mode {
                SignatureSizeMode::Percent => "percent",
                SignatureSizeMode::Absolute => "absolute",
            }
            .to_string(),
        ),
    );
    node.insert("width".to_string(), Json::from(spec.width));
    node.insert("opacity".to_string(), Json::from(spec.opacity));
    node.insert("margin_x".to_string(), Json::from(spec.margin_x));
    node.insert("margin_y".to_string(), Json::from(spec.margin_y));
    node.insert("offset_x".to_string(), Json::from(spec.offset_x));
    node.insert("offset_y".to_string(), Json::from(spec.offset_y));

    // The nested form — the complete spec, including the file name of the PNG.
    let mut inline = serde_json::Map::new();
    inline.insert("signature_id".to_string(), Json::String(spec.id.clone()));
    inline.insert("name".to_string(), Json::String(spec.name.clone()));
    inline.insert("png".to_string(), Json::String(spec.png_file_name()));
    inline.insert(
        "anchor".to_string(),
        Json::String(spec.anchor.name().to_string()),
    );
    inline.insert(
        "size_mode".to_string(),
        Json::String(
            match spec.size_mode {
                SignatureSizeMode::Percent => "percent",
                SignatureSizeMode::Absolute => "absolute",
            }
            .to_string(),
        ),
    );
    inline.insert("width".to_string(), Json::from(spec.width));
    inline.insert("opacity".to_string(), Json::from(spec.opacity));
    inline.insert("margin_x".to_string(), Json::from(spec.margin_x));
    inline.insert("margin_y".to_string(), Json::from(spec.margin_y));
    inline.insert("offset_x".to_string(), Json::from(spec.offset_x));
    inline.insert("offset_y".to_string(), Json::from(spec.offset_y));
    node.insert("signature".to_string(), Json::Object(inline));

    nodes.push(Json::Object(node));
}

/// Reads the stored spec of a signature (and merges the placement options of
/// the overrides over it).
pub fn resolve_spec(spec: &SignatureSpec, signatures_dir: &Path) -> Result<SignatureSpec, String> {
    crate::commands::signatures::validate_signature_id(&spec.id)?;
    let stored = read_sidecar(signatures_dir, spec.id.trim());

    // The stored signature provides the defaults; the inline spec overrides
    // every field it actually carries.
    let mut merged = stored;
    merged.id = spec.id.clone();
    if !spec.name.trim().is_empty() {
        merged.name = spec.name.clone();
    }
    if !spec.png.trim().is_empty() {
        merged.png = spec.png.clone();
    }
    merged.anchor = spec.anchor;
    merged.size_mode = spec.size_mode;
    merged.width = spec.width;
    merged.opacity = spec.opacity;
    merged.margin_x = spec.margin_x;
    merged.margin_y = spec.margin_y;
    merged.offset_x = spec.offset_x;
    merged.offset_y = spec.offset_y;
    merged.builtin = merged.builtin || spec.builtin;

    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_anchors() {
        assert_eq!(
            SignatureAnchor::from_name("bottom_right"),
            Some(SignatureAnchor::BottomRight)
        );
        assert_eq!(
            SignatureAnchor::from_name("Bottom-Right"),
            Some(SignatureAnchor::BottomRight)
        );
        assert_eq!(
            SignatureAnchor::from_name("center"),
            Some(SignatureAnchor::Center)
        );
        assert_eq!(SignatureAnchor::from_name("nope"), None);
    }

    #[test]
    fn computes_the_rect_of_every_anchor() {
        let photo = Img::new(1000, 1000, [0, 0, 0, 255]);
        let png = Img::new(200, 100, [0, 0, 0, 0]);

        let mut spec = SignatureSpec {
            id: "x".to_string(),
            width: 20.0,
            margin_x: 0.0,
            margin_y: 0.0,
            ..SignatureSpec::default()
        };
        // 20% of the short edge (1000) = 200 wide, 100 tall (the PNG is 2:1).

        spec.anchor = SignatureAnchor::TopLeft;
        assert_eq!(signature_rect(&spec, &photo, &png), (0, 0, 200, 100));

        spec.anchor = SignatureAnchor::TopRight;
        assert_eq!(signature_rect(&spec, &photo, &png), (800, 0, 200, 100));

        spec.anchor = SignatureAnchor::BottomLeft;
        assert_eq!(signature_rect(&spec, &photo, &png), (0, 900, 200, 100));

        spec.anchor = SignatureAnchor::BottomRight;
        assert_eq!(signature_rect(&spec, &photo, &png), (800, 900, 200, 100));

        spec.anchor = SignatureAnchor::Center;
        assert_eq!(signature_rect(&spec, &photo, &png), (400, 450, 200, 100));

        spec.anchor = SignatureAnchor::BottomCenter;
        assert_eq!(signature_rect(&spec, &photo, &png), (400, 900, 200, 100));
    }

    #[test]
    fn applies_the_margin() {
        let photo = Img::new(1000, 1000, [0, 0, 0, 255]);
        let png = Img::new(100, 100, [0, 0, 0, 0]);
        let spec = SignatureSpec {
            id: "x".to_string(),
            anchor: SignatureAnchor::BottomRight,
            width: 10.0,
            margin_x: 5.0,
            margin_y: 5.0,
            ..SignatureSpec::default()
        };
        // 10% of 1000 = 100 wide, 50 margin on both sides.
        assert_eq!(signature_rect(&spec, &photo, &png), (850, 850, 100, 100));
    }

    #[test]
    fn reads_a_spec_out_of_json() {
        let spec = SignatureSpec::from_json(&serde_json::json!({
            "signature_id": "abc",
            "anchor": "bottom_left",
            "size_mode": "absolute",
            "width": 240,
            "opacity": 0.5,
        }));
        assert_eq!(spec.id, "abc");
        assert_eq!(spec.anchor, SignatureAnchor::BottomLeft);
        assert_eq!(spec.size_mode, SignatureSizeMode::Absolute);
        assert_eq!(spec.width, 240.0);
        assert_eq!(spec.opacity, 0.5);
    }

    #[test]
    fn scales_the_png_to_the_requested_width() {
        let photo = Img::new(2000, 2000, [0, 0, 0, 255]);
        let png = Img::new(400, 200, [0, 0, 0, 0]);
        let spec = SignatureSpec {
            id: "x".to_string(),
            width: 10.0,
            ..SignatureSpec::default()
        };
        // 10% of the short edge (2000) = 200 wide, the 2:1 ratio gives 100.
        assert_eq!(signature_rect(&spec, &photo, &png).2, 200);
        assert_eq!(signature_rect(&spec, &photo, &png).3, 100);
    }

    #[test]
    fn applies_the_opacity_to_the_alpha_channel() {
        let mut png = Img::new(1, 1, [10, 20, 30, 200]);
        let faded = with_opacity(&png, 0.5);
        assert_eq!(faded.pixel(0, 0)[3], 100);
        png = with_opacity(&png, 1.0);
        assert_eq!(png.pixel(0, 0)[3], 200);
    }

    #[test]
    fn the_width_is_a_percentage_of_the_short_edge() {
        // A panoramic photo: the signature keeps its visual weight, therefore
        // it is sized after the *short* side.
        let photo = Img::new(4000, 1000, [0, 0, 0, 255]);
        let png = Img::new(400, 100, [0, 0, 0, 0]);
        let spec = SignatureSpec {
            id: "x".to_string(),
            width: 10.0,
            ..SignatureSpec::default()
        };
        // 10% of the short edge (1000) = 100 wide.
        assert_eq!(spec.pixel_width(photo.width, photo.height), 100);
        assert_eq!(signature_rect(&spec, &photo, &png).2, 100);
    }

    #[test]
    fn the_absolute_width_is_used_verbatim() {
        let photo = Img::new(4000, 1000, [0, 0, 0, 255]);
        let png = Img::new(400, 100, [0, 0, 0, 0]);
        let spec = SignatureSpec {
            id: "x".to_string(),
            size_mode: SignatureSizeMode::Absolute,
            width: 240.0,
            ..SignatureSpec::default()
        };
        assert_eq!(spec.pixel_width(photo.width, photo.height), 240);
        assert_eq!(signature_rect(&spec, &photo, &png).2, 240);
    }

    #[test]
    fn the_signature_never_grows_beyond_the_photo() {
        // A very tall PNG on a flat photo: the height is the limiting factor.
        let photo = Img::new(1000, 100, [0, 0, 0, 255]);
        let png = Img::new(100, 900, [0, 0, 0, 0]);
        let spec = SignatureSpec {
            id: "x".to_string(),
            width: 80.0,
            ..SignatureSpec::default()
        };
        let (_, _, width, height) = signature_rect(&spec, &photo, &png);
        assert!(height <= photo.height, "the signature is taller than the photo");
        assert!(width <= photo.width, "the signature is wider than the photo");
    }

    #[test]
    fn the_offset_is_a_percentage_of_the_axis() {
        let photo = Img::new(1000, 500, [0, 0, 0, 255]);
        let png = Img::new(100, 50, [0, 0, 0, 0]);
        let spec = SignatureSpec {
            id: "x".to_string(),
            anchor: SignatureAnchor::TopLeft,
            // The absolute mode keeps the width independent of the photo.
            size_mode: SignatureSizeMode::Absolute,
            width: 100.0,
            margin_x: 0.0,
            margin_y: 0.0,
            offset_x: 10.0,
            offset_y: 20.0,
            ..SignatureSpec::default()
        };
        // 10% of 1000 = 100 to the right, 20% of 500 = 100 downwards.
        assert_eq!(signature_rect(&spec, &photo, &png), (100, 100, 100, 50));
    }

    #[test]
    fn the_offset_is_clamped_to_the_photo() {
        let photo = Img::new(1000, 500, [0, 0, 0, 255]);
        let png = Img::new(100, 50, [0, 0, 0, 0]);
        let spec = SignatureSpec {
            id: "x".to_string(),
            anchor: SignatureAnchor::BottomRight,
            size_mode: SignatureSizeMode::Absolute,
            width: 100.0,
            margin_x: 0.0,
            margin_y: 0.0,
            offset_x: -50.0,
            offset_y: -50.0,
            ..SignatureSpec::default()
        };
        let (x, y, _, _) = signature_rect(&spec, &photo, &png);
        assert!((0..=900).contains(&x), "x={x}");
        assert!((0..=450).contains(&y), "y={y}");
    }

    #[test]
    fn the_appended_node_carries_the_complete_spec() {
        let mut nodes: Vec<serde_json::Value> = Vec::new();
        let spec = SignatureSpec {
            id: "mine".to_string(),
            name: "我的签名".to_string(),
            png: "custom.png".to_string(),
            anchor: SignatureAnchor::TopLeft,
            width: 25.0,
            ..SignatureSpec::default()
        };
        append_signature_node(&mut nodes, &spec);

        let node = nodes[0].as_object().expect("the node is an object");
        assert_eq!(node["processor_name"], "signature");
        assert_eq!(node["signature_id"], "mine");

        // The nested form carries the file name of the PNG.
        let inline = node["signature"].as_object().expect("the inline spec");
        assert_eq!(inline["signature_id"], "mine");
        assert_eq!(inline["png"], "custom.png");
        assert_eq!(inline["anchor"], "top_left");
        assert_eq!(inline["width"], 25.0);
    }

    #[test]
    fn reads_the_spec_out_of_the_overrides() {
        let overrides = serde_json::json!({
            "signature": { "signature_id": "abc", "anchor": "top_right", "width": 12.0 }
        });
        let spec = spec_from_overrides(Some(&overrides)).expect("a signature");
        assert_eq!(spec.id, "abc");
        assert_eq!(spec.anchor, SignatureAnchor::TopRight);
        assert_eq!(spec.width, 12.0);

        // The flattened form works as well.
        let flat = serde_json::json!({ "signature_id": "xyz", "width": 30.0 });
        let spec = spec_from_overrides(Some(&flat)).expect("a signature");
        assert_eq!(spec.id, "xyz");
        assert_eq!(spec.width, 30.0);

        // Without a signature there is nothing to render.
        assert!(spec_from_overrides(Some(&serde_json::json!({}))).is_none());
        assert!(spec_from_overrides(None).is_none());
    }

    #[test]
    fn a_signature_cannot_escape_the_signature_folder() {
        let dir = std::env::temp_dir().join(format!(
            "semi-utils-signature-escape-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // A PNG that lives outside of the signature folder.
        let outside = dir.join("outside.png");
        std::fs::write(&outside, b"png").unwrap();
        let signatures_dir = dir.join("signatures");
        std::fs::create_dir_all(&signatures_dir).unwrap();

        // The file name of the PNG may not contain a path.
        let spec = SignatureSpec {
            id: "mine".to_string(),
            png: "../outside.png".to_string(),
            ..SignatureSpec::default()
        };
        assert!(resolve_png(&spec, &signatures_dir).is_err());

        // The same holds for the identifier.
        let spec = SignatureSpec {
            id: "../outside".to_string(),
            png: String::new(),
            ..SignatureSpec::default()
        };
        assert!(resolve_png(&spec, &signatures_dir).is_err());

        // The sidecar of a malicious identifier is not read either.
        let stored = read_sidecar(&signatures_dir, "../outside");
        assert!(stored.id.trim().is_empty(), "the identifier must be rejected");
        assert!(stored.png.trim().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}

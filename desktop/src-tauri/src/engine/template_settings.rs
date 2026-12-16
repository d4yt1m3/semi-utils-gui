//! Per-style fine settings for the built-in templates.
//!
//! The user can fine tune every *visible region* of a template: the text of
//! a region (content source, font, size, colour) and the appearance of the
//! frame (corner radius, shadow, colours, ...).
//!
//! The settings travel inside `style_overrides.template_settings`:
//!
//! ```json
//! {
//!   "template_settings": {
//!     "text": { "left_top": { "content": "camera", "size": 120 } },
//!     "visual": { "rounded_corner": true, "shadow_radius": 40 }
//!   }
//! }
//! ```
//!
//! The module is deliberately **additive**: it only rewrites the nodes that
//! the user actually touched, so a template without any settings renders
//! *exactly* like before.
//!
//! ## How the settings reach the renderers
//!
//! The settings are applied to the *rendered node list* (the JSON that the
//! Jinja2 template produced), therefore both the preview and the export use
//! the very same code path — what the user sees is what gets exported.
//!
//! Two node shapes carry text:
//!
//! * `rich_text` / `multi_rich_text` — the classic generators,
//! * `watermark` — a container with the four `left_top` / `left_bottom` /
//!   `right_top` / `right_bottom` blocks,
//! * `film_frame` / `glass_card` — the two "composite" filters that draw
//!   their own typography.
//!
//! The text regions of every built-in template are listed in
//! [`TEXT_REGIONS`]; the visual parameters in [`VISUAL_PARAMS`].
//!
//! ## One source of truth
//!
//! Both tables are **generated** by `tools/gen_style_schema.py`, which also
//! writes the TypeScript counterpart (`desktop/src/lib/style-schema.ts`).
//! The backend and the frontend therefore expose exactly the same region ids
//! and parameter ids — a setting that the UI shows can always be applied by
//! the engine.
//!
//! ## Why a visual parameter states a target
//!
//! A template reuses the very same node key (`color`) for completely
//! different things: the paper of a `拍立得` and the background of its
//! watermark are both called `color`. A parameter therefore states the node
//! it belongs to ([`VisualTarget`]) — without it a parameter would repaint
//! every node that happens to own the key.

use serde_json::Value as Json;

use crate::engine::color::parse_color;

/// The content source of a text region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextContent {
    /// Keep whatever the template renders.
    Default,
    /// The camera parameters (`focal length / aperture / shutter / ISO`).
    Camera,
    /// The capture date.
    Date,
    /// The GPS coordinates.
    Gps,
    /// The place name.
    Place,
    /// A literal string supplied by the user.
    Custom,
    /// Hide the region completely.
    Hidden,
}

impl TextContent {
    /// Parses a content source out of its wire name.
    pub fn parse(value: &str) -> Option<TextContent> {
        match value.trim().to_ascii_lowercase().as_str() {
            "default" => Some(TextContent::Default),
            "camera" => Some(TextContent::Camera),
            "date" => Some(TextContent::Date),
            "gps" => Some(TextContent::Gps),
            "place" => Some(TextContent::Place),
            "custom" => Some(TextContent::Custom),
            "hidden" => Some(TextContent::Hidden),
            _ => None,
        }
    }
}

/// The settings of a single text region.
#[derive(Debug, Clone, Default)]
pub struct TextSetting {
    /// The content source (`None` keeps the template default).
    pub content: Option<TextContent>,
    /// The bundled font file (`None` keeps the template default).
    pub font: Option<String>,
    /// The size in percent of the normal size (`None` keeps the default).
    pub size: Option<f64>,
    /// The colour as a hex string (`None` keeps the default).
    pub color: Option<String>,
    /// The literal text of the `custom` content source.
    pub value: Option<String>,
    /// The text that is shown when the chosen source has no data.
    pub fallback: Option<String>,
}

impl TextSetting {
    /// Reads a text setting out of a JSON object.
    pub fn from_json(value: &Json) -> TextSetting {
        let Some(object) = value.as_object() else {
            return TextSetting::default();
        };
        let text = |key: &str| {
            object
                .get(key)
                .and_then(|value| value.as_str())
                .map(|value| value.to_string())
                .filter(|value| !value.trim().is_empty())
        };
        TextSetting {
            content: object
                .get("content")
                .and_then(|value| value.as_str())
                .and_then(TextContent::parse),
            font: text("font"),
            size: object.get("size").and_then(json_f64).filter(|value| *value > 0.0),
            color: text("color"),
            value: object
                .get("value")
                .and_then(|value| value.as_str())
                .map(|value| value.to_string()),
            fallback: object
                .get("fallback")
                .and_then(|value| value.as_str())
                .map(|value| value.to_string()),
        }
    }

    /// `true` when the setting does not change anything.
    pub fn is_empty(&self) -> bool {
        self.content.is_none()
            && self.font.is_none()
            && self.size.is_none()
            && self.color.is_none()
            && self.value.is_none()
            && self.fallback.is_none()
    }
}

/// The settings of one template.
#[derive(Debug, Clone, Default)]
pub struct TemplateSettings {
    /// The text settings, keyed by the region id.
    pub text: std::collections::BTreeMap<String, TextSetting>,
    /// The visual settings, keyed by the parameter id.
    pub visual: std::collections::BTreeMap<String, Json>,
}

impl TemplateSettings {
    /// Reads the template settings out of the `style_overrides` object.
    pub fn from_overrides(overrides: Option<&Json>) -> TemplateSettings {
        let mut settings = TemplateSettings::default();
        let Some(source) = overrides
            .and_then(|value| value.get("template_settings"))
            .and_then(|value| value.as_object())
        else {
            return settings;
        };

        if let Some(text) = source.get("text").and_then(|value| value.as_object()) {
            for (region, value) in text {
                let setting = TextSetting::from_json(value);
                if !setting.is_empty() {
                    settings.text.insert(region.clone(), setting);
                }
            }
        }

        if let Some(visual) = source.get("visual").and_then(|value| value.as_object()) {
            for (id, value) in visual {
                if value.is_null() {
                    continue;
                }
                settings.visual.insert(id.clone(), value.clone());
            }
        }

        settings
    }

    /// `true` when nothing was customised.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty() && self.visual.is_empty()
    }

    /// The text setting of a region.
    pub fn text_setting(&self, region: &str) -> Option<&TextSetting> {
        self.text.get(region)
    }
}

// ===========================================================================
// The regions of the built-in templates
// ===========================================================================

/// A text region of a template.
#[derive(Debug, Clone, Copy)]
pub struct TextRegion {
    /// The stable id of the region (the key of `template_settings.text`).
    pub id: &'static str,
    /// The label shown in the UI.
    pub label: &'static str,
    /// The *kind* of the region — it decides where the renderer looks for it.
    pub kind: RegionKind,
}

/// The kind of a text region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionKind {
    /// One of the four blocks of a `watermark` node.
    WatermarkBlock(&'static str),
    /// The `text` of a `rich_text` node.
    RichText,
    /// The `text` of the *n*-th `rich_text` node of the template.
    ///
    /// A template can own several `rich_text` nodes (the model and the
    /// parameters of the `背景模糊` template); the index tells them apart.
    RichTextNode(usize),
    /// The `text_segments` of a `multi_rich_text` node.
    MultiRichText,
    /// The *n*-th `multi_rich_text` node of the template.
    MultiRichTextNode(usize),
    /// A `text_segments` entry of a `multi_rich_text` node (by index).
    MultiRichTextSegment(usize),
    /// One of the four typography slots of a `film_frame` node.
    FilmFrame(&'static str),
    /// One of the four typography slots of a `glass_card` node.
    GlassCard(&'static str),
    /// A typography slot of a `magazine_sidebar` node.
    MagazineSidebar(&'static str),
    /// One of the `text_segments` of a `watermark_with_timestamp` node.
    TimestampSegment(usize),
    /// The `caption` of a `camera_body` node.
    CameraBody,
}

/// The text regions of every built-in template.
///
/// The list is the single source of truth of the backend; the frontend gets
/// the very same ids from `desktop/src/lib/style-schema.ts`.
pub const TEXT_REGIONS: &[(&str, &[TextRegion])] = &[
    (
        "标准水印",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "标准水印2",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "小红书3比4画幅",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "色卡画廊",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "美术馆卡纸",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "暗黑徕卡极简",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "拍立得",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "哈苏中画幅1比1",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "logo居中",
        &[
            TextRegion { id: "left_top", label: "左上", kind: RegionKind::WatermarkBlock("left_top") },
            TextRegion { id: "left_bottom", label: "左下", kind: RegionKind::WatermarkBlock("left_bottom") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::WatermarkBlock("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::WatermarkBlock("right_bottom") },
        ],
    ),
    (
        "135胶片底片",
        &[
            TextRegion { id: "top_left", label: "左上", kind: RegionKind::FilmFrame("top_left") },
            TextRegion { id: "top_right", label: "右上", kind: RegionKind::FilmFrame("top_right") },
            TextRegion { id: "bottom_left", label: "左下", kind: RegionKind::FilmFrame("bottom_left") },
            TextRegion { id: "bottom_right", label: "右下", kind: RegionKind::FilmFrame("bottom_right") },
        ],
    ),
    (
        "磨砂玻璃浮卡",
        &[
            TextRegion { id: "title", label: "标题", kind: RegionKind::GlassCard("title") },
            TextRegion { id: "subtitle", label: "副标题", kind: RegionKind::GlassCard("subtitle") },
            TextRegion { id: "right_top", label: "右上", kind: RegionKind::GlassCard("right_top") },
            TextRegion { id: "right_bottom", label: "右下", kind: RegionKind::GlassCard("right_bottom") },
        ],
    ),
    (
        "右下角参数",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "暗房黑边留白",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "电影宽银幕",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "背景模糊",
        &[
            TextRegion { id: "title", label: "机型", kind: RegionKind::RichTextNode(0) },
            TextRegion { id: "caption", label: "参数", kind: RegionKind::RichTextNode(1) },
        ],
    ),
    (
        "智能背景模糊",
        &[
            TextRegion { id: "title", label: "机型", kind: RegionKind::MultiRichTextNode(0) },
            TextRegion { id: "caption", label: "参数", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "尼康专用背景模糊",
        &[
            TextRegion { id: "title", label: "机型", kind: RegionKind::MultiRichTextNode(0) },
            TextRegion { id: "caption", label: "参数", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "索尼专用背景模糊",
        &[
            TextRegion { id: "title", label: "机型", kind: RegionKind::MultiRichTextNode(0) },
            TextRegion { id: "caption", label: "参数", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "富士专用背景模糊",
        &[
            TextRegion { id: "title", label: "机型", kind: RegionKind::MultiRichTextNode(0) },
            TextRegion { id: "caption", label: "参数", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "文件夹名+右下角参数",
        &[
            TextRegion { id: "folder", label: "文件夹名", kind: RegionKind::TimestampSegment(0) },
            TextRegion { id: "timestamp", label: "时间", kind: RegionKind::TimestampSegment(2) },
        ],
    ),
    (
        "65比24全景留边",
        &[
        ],
    ),
    (
        "橙色日期压印",
        &[
            TextRegion { id: "date", label: "日期压印", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "杂志边栏",
        &[
            TextRegion { id: "title", label: "标题", kind: RegionKind::MagazineSidebar("title") },
            TextRegion { id: "subtitle", label: "小字", kind: RegionKind::MagazineSidebar("subtitle") },
        ],
    ),
    (
        "柯达Portra胶片条",
        &[
            TextRegion { id: "top_left", label: "左上", kind: RegionKind::FilmFrame("top_left") },
            TextRegion { id: "top_right", label: "右上", kind: RegionKind::FilmFrame("top_right") },
            TextRegion { id: "bottom_left", label: "左下", kind: RegionKind::FilmFrame("bottom_left") },
            TextRegion { id: "bottom_right", label: "右下", kind: RegionKind::FilmFrame("bottom_right") },
        ],
    ),
    (
        "依尔福黑白暗房",
        &[
            TextRegion { id: "caption", label: "感光度", kind: RegionKind::RichTextNode(1) },
        ],
    ),
    (
        "120中画幅6×6方片",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "博物馆超大留白",
        &[
            TextRegion { id: "caption", label: "馆藏标签", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "联系印样网格",
        &[
            TextRegion { id: "frame_1", label: "帧号 1", kind: RegionKind::RichTextNode(0) },
            TextRegion { id: "frame_2", label: "帧号 2", kind: RegionKind::RichTextNode(1) },
            TextRegion { id: "frame_3", label: "帧号 3", kind: RegionKind::RichTextNode(2) },
            TextRegion { id: "frame_4", label: "帧号 4", kind: RegionKind::RichTextNode(3) },
        ],
    ),
    (
        "极简黑白线框",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "暖色大地系",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "赛博霓虹",
        &[
            TextRegion { id: "title", label: "标题", kind: RegionKind::RichTextNode(0) },
            TextRegion { id: "caption", label: "感光度", kind: RegionKind::RichTextNode(1) },
        ],
    ),
    (
        "小红书竖版3比4封面",
        &[
            TextRegion { id: "title", label: "封面标题", kind: RegionKind::RichTextNode(1) },
            TextRegion { id: "caption", label: "账号署名", kind: RegionKind::RichTextNode(2) },
        ],
    ),
    (
        "宝丽来撕边",
        &[
            TextRegion { id: "date", label: "日期", kind: RegionKind::RichTextNode(0) },
        ],
    ),
    (
        "相机机身合成",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::CameraBody },
        ],
    ),
    (
        "相机机身合成-横版",
        &[
            TextRegion { id: "caption", label: "说明", kind: RegionKind::CameraBody },
        ],
    ),
];

/// The text regions of a template (`None` for a custom template).
pub fn text_regions(template_name: &str) -> Option<&'static [TextRegion]> {
    TEXT_REGIONS
        .iter()
        .find(|(name, _)| *name == template_name)
        .map(|(_, regions)| *regions)
}

// ===========================================================================
// The visual parameters of the built-in templates
// ===========================================================================

/// A visual parameter of a template.
#[derive(Debug, Clone, Copy)]
pub struct VisualParam {
    /// The stable id of the parameter (the key of `template_settings.visual`).
    pub id: &'static str,
    /// The label shown in the UI.
    pub label: &'static str,
    /// The kind of the value.
    pub kind: VisualKind,
    /// The default value (also the value the template uses).
    pub default: VisualValue,
    /// Where the value is written.
    ///
    /// A template reuses the very same node key (`color`) for completely
    /// different things — the paper of a `拍立得` and the background of its
    /// watermark are both called `color`. Therefore every parameter states
    /// *which* node it belongs to; without it a parameter would repaint
    /// every node that happens to own the key.
    pub target: VisualTarget,
}

/// The node a visual parameter is written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualTarget {
    /// The `watermark` node of the template.
    Watermark,
    /// The `canvas_fit` node of the template.
    CanvasFit,
    /// The `margin` node of the template (the paper / the frame).
    Margin,
    /// The `rounded_corner` node of the template.
    RoundedCorner,
    /// The `shadow` node of the template.
    Shadow,
    /// The `blur` node of the template.
    Blur,
    /// The `film_frame` node of the template.
    FilmFrame,
    /// The `glass_card` node of the template.
    GlassCard,
    /// The `camera_body` node of the template.
    CameraBody,
    Alignment,
    MagazineSidebar,
    /// The `color_palette` node of the template.
    ColorPalette,
    /// The `concat` node of the template.
    Concat,
    /// Every `rich_text` / `multi_rich_text` node of the template.
    ///
    /// The templates that only draw a caption have no dedicated frame node;
    /// their text colour lives in the `color` of the text node itself.
    RichText,
}

impl VisualTarget {
    /// `true` when the target is a text node (whose `color` is the ink colour).
    const fn is_text(self) -> bool {
        matches!(self, VisualTarget::RichText)
    }
}

/// The kind of a visual parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisualKind {
    /// A switch.
    Boolean,
    /// A number (already scaled to the unit of the template).
    Number,
    /// A colour.
    Color,
    /// An enumeration (a string out of a fixed set of values).
    Enum,
}

/// The default value of a visual parameter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VisualValue {
    /// A switch.
    Boolean(bool),
    /// A number.
    Number(f64),
    /// A colour.
    Color(&'static str),
    /// An enumeration (a string out of a fixed set of values).
    Enum(&'static str),
}

impl VisualValue {
    /// The value as JSON.
    pub fn to_json(self) -> Json {
        match self {
            VisualValue::Boolean(value) => Json::Bool(value),
            VisualValue::Number(value) => serde_json::json!(value),
            VisualValue::Color(value) => Json::String(value.to_string()),
            VisualValue::Enum(value) => Json::String(value.to_string()),
        }
    }
}

/// The visual parameters of every built-in template.
pub const VISUAL_PARAMS: &[(&str, &[VisualParam])] = &[
    (
        "标准水印",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "delimiter_color",
                label: "分隔线颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#D8D8D6"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "show_logo",
                label: "显示品牌 Logo",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::Watermark,
            },
        ],
    ),
    (
        "标准水印2",
        &[
            VisualParam {
                id: "rounded_corner",
                label: "圆角",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::RoundedCorner,
            },
            VisualParam {
                id: "corner_radius_vh",
                label: "圆角半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(1.0),
                target: VisualTarget::RoundedCorner,
            },
            VisualParam {
                id: "shadow_radius",
                label: "阴影半径 (px)",
                kind: VisualKind::Number,
                default: VisualValue::Number(100.0),
                target: VisualTarget::Shadow,
            },
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "show_logo",
                label: "显示品牌 Logo",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::Watermark,
            },
        ],
    ),
    (
        "小红书3比4画幅",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "delimiter_color",
                label: "分隔线颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#D8D8D6"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "show_logo",
                label: "显示品牌 Logo",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "canvas_backdrop",
                label: "画幅底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F6F6F4"),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "canvas_shadow",
                label: "画幅阴影",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "canvas_corner_radius_vh",
                label: "画幅圆角 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(1.2),
                target: VisualTarget::CanvasFit,
            },
        ],
    ),
    (
        "色卡画廊",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F6F6F4"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "delimiter_color",
                label: "分隔线颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#D4D4D0"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "show_logo",
                label: "显示品牌 Logo",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "palette_shape",
                label: "色卡形状",
                kind: VisualKind::Enum,
                default: VisualValue::Enum("pill"),
                target: VisualTarget::ColorPalette,
            },
            VisualParam {
                id: "palette_background",
                label: "色卡底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F6F6F4"),
                target: VisualTarget::ColorPalette,
            },
        ],
    ),
    (
        "美术馆卡纸",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F7F6F2"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "show_logo",
                label: "显示品牌 Logo",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "logo_height_vh",
                label: "Logo 高度 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.0),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "frame_color",
                label: "卡纸颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::Margin,
            },
        ],
    ),
    (
        "暗黑徕卡极简",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#111111"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "delimiter_color",
                label: "分隔线颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#2E2E30"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "frame_color",
                label: "外框颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#111111"),
                target: VisualTarget::Margin,
            },
        ],
    ),
    (
        "拍立得",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FBFBF8"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "frame_color",
                label: "相纸颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#E4E2DC"),
                target: VisualTarget::Margin,
            },
        ],
    ),
    (
        "哈苏中画幅1比1",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "canvas_backdrop",
                label: "画幅底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "show_shadow",
                label: "画幅阴影",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "canvas_padding_vh",
                label: "画幅留白 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(8.0),
                target: VisualTarget::CanvasFit,
            },
        ],
    ),
    (
        "logo居中",
        &[
            VisualParam {
                id: "background_color",
                label: "水印底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "show_logo",
                label: "显示品牌 Logo",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::Watermark,
            },
            VisualParam {
                id: "logo_height_vh",
                label: "Logo 高度 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.0),
                target: VisualTarget::Watermark,
            },
        ],
    ),
    (
        "135胶片底片",
        &[
            VisualParam {
                id: "film_color",
                label: "胶片颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#141413"),
                target: VisualTarget::FilmFrame,
            },
            VisualParam {
                id: "show_sprockets",
                label: "显示齿孔",
                kind: VisualKind::Boolean,
                default: VisualValue::Boolean(true),
                target: VisualTarget::FilmFrame,
            },
            VisualParam {
                id: "hole_color",
                label: "齿孔颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F4F3EE"),
                target: VisualTarget::FilmFrame,
            },
            VisualParam {
                id: "text_color",
                label: "字样颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#E6A84C"),
                target: VisualTarget::FilmFrame,
            },
            VisualParam {
                id: "strip_ratio",
                label: "胶片边比例",
                kind: VisualKind::Number,
                default: VisualValue::Number(0.125),
                target: VisualTarget::FilmFrame,
            },
        ],
    ),
    (
        "磨砂玻璃浮卡",
        &[
            VisualParam {
                id: "tint_opacity",
                label: "玻璃底色不透明度 (%)",
                kind: VisualKind::Number,
                default: VisualValue::Number(46.0),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "tint_color",
                label: "玻璃底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#12141A76"),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "border_color",
                label: "描边颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF60"),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "text_color",
                label: "标题颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFFF8"),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "muted_color",
                label: "副标题颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#E4E8F0C6"),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "blur_radius",
                label: "背景模糊半径",
                kind: VisualKind::Number,
                default: VisualValue::Number(36.0),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "margin_vh",
                label: "边距 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(3.6),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "card_height_vh",
                label: "卡片高度 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(10.5),
                target: VisualTarget::GlassCard,
            },
            VisualParam {
                id: "corner_radius_vh",
                label: "圆角半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.2),
                target: VisualTarget::GlassCard,
            },
        ],
    ),
    (
        "右下角参数",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "暗房黑边留白",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#3A3936"),
                target: VisualTarget::RichText,
            },
            VisualParam {
                id: "frame_color",
                label: "外框颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#141413"),
                target: VisualTarget::Margin,
            },
        ],
    ),
    (
        "电影宽银幕",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#E6E4DE"),
                target: VisualTarget::RichText,
            },
            VisualParam {
                id: "frame_color",
                label: "黑边颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#0C0C0C"),
                target: VisualTarget::Margin,
            },
        ],
    ),
    (
        "背景模糊",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
            VisualParam {
                id: "corner_radius_vh",
                label: "圆角半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.0),
                target: VisualTarget::RoundedCorner,
            },
            VisualParam {
                id: "shadow_radius_vh",
                label: "阴影半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(1.0),
                target: VisualTarget::Shadow,
            },
            VisualParam {
                id: "blur_radius_vh",
                label: "背景模糊半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(3.0),
                target: VisualTarget::Blur,
            },
        ],
    ),
    (
        "智能背景模糊",
        &[
            VisualParam {
                id: "blur_brand",
                label: "相机风格",
                kind: VisualKind::Enum,
                default: VisualValue::Enum("auto"),
                target: VisualTarget::RichText,
            },
            VisualParam {
                id: "corner_radius_vh",
                label: "圆角半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.0),
                target: VisualTarget::RoundedCorner,
            },
            VisualParam {
                id: "shadow_radius_vh",
                label: "阴影半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(1.0),
                target: VisualTarget::Shadow,
            },
            VisualParam {
                id: "blur_radius_vh",
                label: "背景模糊半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(3.0),
                target: VisualTarget::Blur,
            },
        ],
    ),
    (
        "尼康专用背景模糊",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
            VisualParam {
                id: "corner_radius_vh",
                label: "圆角半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.0),
                target: VisualTarget::RoundedCorner,
            },
            VisualParam {
                id: "shadow_radius_vh",
                label: "阴影半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(1.0),
                target: VisualTarget::Shadow,
            },
            VisualParam {
                id: "blur_radius_vh",
                label: "背景模糊半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(3.0),
                target: VisualTarget::Blur,
            },
        ],
    ),
    (
        "索尼专用背景模糊",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
            VisualParam {
                id: "corner_radius_vh",
                label: "圆角半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.0),
                target: VisualTarget::RoundedCorner,
            },
            VisualParam {
                id: "shadow_radius_vh",
                label: "阴影半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(1.0),
                target: VisualTarget::Shadow,
            },
            VisualParam {
                id: "blur_radius_vh",
                label: "背景模糊半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(3.0),
                target: VisualTarget::Blur,
            },
        ],
    ),
    (
        "富士专用背景模糊",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
            VisualParam {
                id: "corner_radius_vh",
                label: "圆角半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(2.0),
                target: VisualTarget::RoundedCorner,
            },
            VisualParam {
                id: "shadow_radius_vh",
                label: "阴影半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(1.0),
                target: VisualTarget::Shadow,
            },
            VisualParam {
                id: "blur_radius_vh",
                label: "背景模糊半径 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(3.0),
                target: VisualTarget::Blur,
            },
        ],
    ),
    (
        "文件夹名+右下角参数",
        &[
            VisualParam {
                id: "text_color",
                label: "文字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#E88D34"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "65比24全景留边",
        &[
            VisualParam {
                id: "canvas_backdrop",
                label: "画幅底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#171717"),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "canvas_padding_vh",
                label: "留白 (% 画幅高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(4.0),
                target: VisualTarget::CanvasFit,
            },
        ],
    ),
    (
        "橙色日期压印",
        &[
            VisualParam {
                id: "date_inset",
                label: "边距 (% 高)",
                kind: VisualKind::Number,
                default: VisualValue::Number(4.0),
                target: VisualTarget::Alignment,
            },
        ],
    ),
    (
        "杂志边栏",
        &[
            VisualParam {
                id: "sidebar_width",
                label: "栏宽 (% 原图宽)",
                kind: VisualKind::Number,
                default: VisualValue::Number(32.0),
                target: VisualTarget::MagazineSidebar,
            },
            VisualParam {
                id: "sidebar_color",
                label: "栏底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F7F2E9"),
                target: VisualTarget::MagazineSidebar,
            },
        ],
    ),
    (
        "柯达Portra胶片条",
        &[
            VisualParam {
                id: "frame_color",
                label: "外框颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F2EDE4"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "film_color",
                label: "胶片颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#2A1F16"),
                target: VisualTarget::FilmFrame,
            },
            VisualParam {
                id: "hole_color",
                label: "齿孔颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F4F3EE"),
                target: VisualTarget::FilmFrame,
            },
            VisualParam {
                id: "text_color",
                label: "印字颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#E8A848"),
                target: VisualTarget::FilmFrame,
            },
            VisualParam {
                id: "strip_ratio",
                label: "胶片边比例",
                kind: VisualKind::Number,
                default: VisualValue::Number(0.16),
                target: VisualTarget::FilmFrame,
            },
        ],
    ),
    (
        "依尔福黑白暗房",
        &[
            VisualParam {
                id: "frame_color",
                label: "暗房底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#0E0E10"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "text_color",
                label: "片名颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "120中画幅6×6方片",
        &[
            VisualParam {
                id: "canvas_backdrop",
                label: "画幅底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#252420"),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "canvas_padding_vh",
                label: "画幅留白 (%)",
                kind: VisualKind::Number,
                default: VisualValue::Number(11.0),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "text_color",
                label: "参数颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#DBCEB7"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "博物馆超大留白",
        &[
            VisualParam {
                id: "frame_color",
                label: "卡纸颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FAFAF8"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "text_color",
                label: "馆藏标签颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#2E2A24"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "联系印样网格",
        &[
            VisualParam {
                id: "frame_color",
                label: "印样底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#111111"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "text_color",
                label: "帧号颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "极简黑白线框",
        &[
            VisualParam {
                id: "frame_color",
                label: "细线颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#D0D0CC"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "text_color",
                label: "参数颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#5F5F5F"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "暖色大地系",
        &[
            VisualParam {
                id: "frame_color",
                label: "留白底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F2ECE2"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "text_color",
                label: "题注颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#1A1A1A"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "赛博霓虹",
        &[
            VisualParam {
                id: "frame_color",
                label: "霓虹描边颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#00FFF0"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "text_color",
                label: "标题霓虹色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#00FFF0"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "小红书竖版3比4封面",
        &[
            VisualParam {
                id: "canvas_backdrop",
                label: "封面底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#E9E4DF"),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "canvas_padding_vh",
                label: "封面留白 (%)",
                kind: VisualKind::Number,
                default: VisualValue::Number(0.0),
                target: VisualTarget::CanvasFit,
            },
            VisualParam {
                id: "text_color",
                label: "标题颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FFFFFF"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "宝丽来撕边",
        &[
            VisualParam {
                id: "frame_color",
                label: "相纸颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#FBFAF6"),
                target: VisualTarget::Margin,
            },
            VisualParam {
                id: "text_color",
                label: "日期颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#344A67"),
                target: VisualTarget::RichText,
            },
        ],
    ),
    (
        "相机机身合成",
        &[
            VisualParam {
                id: "camera_model",
                label: "相机机身",
                kind: VisualKind::Enum,
                default: VisualValue::Enum("auto"),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "camera_background",
                label: "卡片底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F4F2ED"),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "photo_fit",
                label: "照片填充",
                kind: VisualKind::Enum,
                default: VisualValue::Enum("cover"),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "body_padding",
                label: "机身留白 (%)",
                kind: VisualKind::Number,
                default: VisualValue::Number(6.0),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "caption_color",
                label: "说明颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#8A8580"),
                target: VisualTarget::CameraBody,
            },
        ],
    ),
    (
        "相机机身合成-横版",
        &[
            VisualParam {
                id: "camera_model",
                label: "相机机身",
                kind: VisualKind::Enum,
                default: VisualValue::Enum("auto"),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "camera_background",
                label: "卡片底色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#F4F2ED"),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "photo_fit",
                label: "照片填充",
                kind: VisualKind::Enum,
                default: VisualValue::Enum("cover"),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "body_padding",
                label: "机身留白 (%)",
                kind: VisualKind::Number,
                default: VisualValue::Number(5.0),
                target: VisualTarget::CameraBody,
            },
            VisualParam {
                id: "caption_color",
                label: "说明颜色",
                kind: VisualKind::Color,
                default: VisualValue::Color("#8A8580"),
                target: VisualTarget::CameraBody,
            },
        ],
    ),
];

/// The visual parameters of a template (`None` for a custom template).
pub fn visual_params(template_name: &str) -> Option<&'static [VisualParam]> {
    VISUAL_PARAMS
        .iter()
        .find(|(name, _)| *name == template_name)
        .map(|(_, params)| *params)
}

// ===========================================================================
// Applying the settings
// ===========================================================================

/// The metadata the text content sources are resolved from.
#[derive(Debug, Clone, Default)]
pub struct TextContext {
    /// The camera parameters (focal length, aperture, shutter, ISO).
    pub camera: Option<String>,
    /// The capture date.
    pub date: Option<String>,
    /// The GPS coordinates.
    pub gps: Option<String>,
    /// The place name.
    pub place: Option<String>,
}

impl TextContext {
    /// Builds the text context out of the EXIF data of a photo.
    pub fn from_exif(exif: &crate::engine::exif::ExifData) -> TextContext {
        TextContext {
            camera: camera_parameters(exif),
            date: capture_date(exif),
            gps: gps_coordinates(exif),
            place: place_name(exif),
        }
    }

    /// The text of a content source.
    pub fn resolve(&self, content: TextContent, custom: Option<&str>, fallback: Option<&str>) -> Option<String> {
        let value = match content {
            TextContent::Default => return None,
            TextContent::Camera => self.camera.clone(),
            TextContent::Date => self.date.clone(),
            TextContent::Gps => self.gps.clone(),
            TextContent::Place => self.place.clone(),
            TextContent::Custom => custom
                .map(|value| value.to_string())
                .filter(|value| !value.trim().is_empty()),
            TextContent::Hidden => return None,
        };
        match value {
            Some(value) => Some(value),
            None => fallback
                .map(|value| value.to_string())
                .filter(|value| !value.trim().is_empty()),
        }
    }
}

/// The camera parameters in the format the templates use.
fn camera_parameters(exif: &crate::engine::exif::ExifData) -> Option<String> {
    let focal = exif
        .get("FocalLengthIn35mmFormat")
        .or_else(|| exif.get("FocalLength"))
        .map(|value| value.trim().replace(' ', ""))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "-".to_string());
    let aperture = exif
        .get("AperatureValue")
        .or_else(|| exif.get("FNumber"))
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("-");
    let shutter = exif
        .get("ShutterSpeed")
        .or_else(|| exif.get("ShutterSpeedValue"))
        .or_else(|| exif.get("ExposureTime"))
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("-");
    let iso = exif
        .get("ISO")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("0");
    Some(format!("{focal} f/{aperture} {shutter}s ISO{iso}"))
}

/// The capture date in the `YYYY:MM:DD HH:MM` format.
fn capture_date(exif: &crate::engine::exif::ExifData) -> Option<String> {
    for key in [
        "DateTimeOriginal",
        "CreateDate",
        "DigitalCreationDate",
        "DateCreated",
        "DateTimeCreated",
        "DigitalCreationDateTime",
    ] {
        if let Some(value) = exif.get(key) {
            let trimmed = value.trim();
            if trimmed.is_empty() || trimmed == "0" {
                continue;
            }
            let formatted = format_exif_date(trimmed);
            if !formatted.is_empty() {
                return Some(formatted);
            }
        }
    }
    None
}

/// Normalises an EXIF date into `YYYY:MM:DD HH:MM`.
fn format_exif_date(value: &str) -> String {
    // `2026:06:15 18:30:12` — the EXIF format uses colons as date separators.
    let (date, time) = value.split_once(' ').unwrap_or((value, ""));
    let date = if date.len() >= 10 && date.as_bytes()[4] == b':' && date.as_bytes()[7] == b':' {
        format!("{}-{}-{}", &date[0..4], &date[5..7], &date[8..10])
    } else {
        date.to_string()
    };
    let time = time
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    if time.is_empty() {
        date
    } else if time.len() >= 5 {
        format!("{date} {}", &time[0..5])
    } else {
        format!("{date} {time}")
    }
}

/// The GPS coordinates of the photo (`31.2304° N, 121.4737° E`).
fn gps_coordinates(exif: &crate::engine::exif::ExifData) -> Option<String> {
    let latitude = exif.get("GPSLatitude")?.trim();
    let longitude = exif.get("GPSLongitude")?.trim();
    if latitude.is_empty() || longitude.is_empty() {
        return None;
    }
    let latitude_ref = exif
        .get("GPSLatitudeRef")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("N");
    let longitude_ref = exif
        .get("GPSLongitudeRef")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .unwrap_or("E");
    Some(format!(
        "{latitude}° {latitude_ref}, {longitude}° {longitude_ref}"
    ))
}

/// The place name of the photo.
///
/// The engine is fully offline: the place is read from the metadata that the
/// camera or the editing software wrote into the file (`Location`,
/// `City`, `State`, `Country`, ...). When the photo has no such metadata the
/// user supplied fallback is used.
fn place_name(exif: &crate::engine::exif::ExifData) -> Option<String> {
    for key in [
        "PlaceName",
        "Location",
        "SubLocation",
        "SubSecLocation",
        "City",
        "Town",
        "Village",
        "Municipality",
    ] {
        if let Some(value) = exif.get(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    // `Country` alone is the last resort (it is always present on many files).
    for key in ["Country", "CountryName", "State", "Province"] {
        if let Some(value) = exif.get(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// Applies the template settings to a rendered node list.
///
/// `template_name` selects the regions of the built-in templates; a custom
/// template can still use the generic parameters (the visual ones) but has no
/// text regions.
///
/// `img_width` / `img_height` are needed to convert the percentage based
/// visual parameters (e.g. the corner radius) into the pixel values the
/// renderers expect.
pub fn apply_template_settings(
    nodes: &mut Vec<Json>,
    template_name: Option<&str>,
    settings: &TemplateSettings,
    context: &TextContext,
    img_width: Option<u32>,
    img_height: Option<u32>,
) {
    if settings.is_empty() {
        return;
    }

    if let Some(regions) = template_name.and_then(text_regions) {
        apply_text_settings(nodes, regions, settings, context);
    }
    apply_visual_settings(nodes, template_name, settings, img_width, img_height);
}

/// Applies the text settings to the node list.
fn apply_text_settings(
    nodes: &mut [Json],
    regions: &[TextRegion],
    settings: &TemplateSettings,
    context: &TextContext,
) {
    for region in regions {
        let Some(setting) = settings.text_setting(region.id) else {
            continue;
        };
        // `None` means "keep the text of the template", `Some(text)` replaces
        // it (an empty string hides the region).
        let resolved: Option<String> = match setting.content {
            None | Some(TextContent::Default) => None,
            Some(content) => context
                .resolve(content, setting.value.as_deref(), setting.fallback.as_deref())
                .or(Some(String::new())),
        };

        // The index of the node a region belongs to — a template can own
        // several nodes of the same kind (the model and the parameters of
        // the `背景模糊` template), therefore the region has to count them.
        let mut seen_rich_text = 0usize;
        let mut seen_multi_rich_text = 0usize;

        for node in nodes.iter_mut() {
            let processor = processor_of(node);
            match region.kind {
                RegionKind::WatermarkBlock(key) => {
                    apply_to_watermark_block(node, key, setting, resolved.as_deref());
                }
                RegionKind::RichText => {
                    apply_to_text_node(node, setting, resolved.as_deref());
                }
                RegionKind::RichTextNode(index) => {
                    if processor == "rich_text" {
                        if seen_rich_text == index {
                            apply_to_text_node(node, setting, resolved.as_deref());
                        }
                        seen_rich_text += 1;
                    }
                }
                RegionKind::MultiRichText => {
                    apply_to_multi_rich_text(node, setting, resolved.as_deref());
                }
                RegionKind::MultiRichTextNode(index) => {
                    if processor == "multi_rich_text" {
                        if seen_multi_rich_text == index {
                            apply_to_multi_rich_text(node, setting, resolved.as_deref());
                        }
                        seen_multi_rich_text += 1;
                    }
                }
                RegionKind::MultiRichTextSegment(index) => {
                    apply_to_segment(node, index, setting, resolved.as_deref());
                }
                RegionKind::FilmFrame(key) => {
                    apply_to_composite_text(node, "film_frame", key, setting, resolved.as_deref());
                }
                RegionKind::GlassCard(key) => {
                    apply_to_composite_text(node, "glass_card", key, setting, resolved.as_deref());
                }
                RegionKind::MagazineSidebar(key) => {
                    apply_to_composite_text(node, "magazine_sidebar", key, setting, resolved.as_deref());
                }
                RegionKind::TimestampSegment(index) => {
                    apply_to_timestamp_segment(node, index, setting, resolved.as_deref());
                }
                RegionKind::CameraBody => {
                    apply_to_composite_text(node, "camera_body", "caption", setting, resolved.as_deref());
                }
            }
        }
    }
}

/// The processor name of a node.
fn processor_of(node: &Json) -> &str {
    node.get("processor_name")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
}

/// Applies a text setting to the block of a `watermark` node.
fn apply_to_watermark_block(node: &mut Json, key: &str, setting: &TextSetting, text: Option<&str>) {
    if processor_of(node) != "watermark" {
        return;
    }
    let Some(block) = node.get_mut(key).and_then(|value| value.as_object_mut()) else {
        return;
    };
    apply_to_block(block, setting, text);
}

/// Applies a text setting to the block of a `watermark` node.
fn apply_to_block(block: &mut serde_json::Map<String, Json>, setting: &TextSetting, text: Option<&str>) {
    // The block is either a `rich_text` or a `multi_rich_text`.
    let is_multi = block
        .get("processor_name")
        .and_then(|value| value.as_str())
        .map(|name| name == "multi_rich_text")
        .unwrap_or(false);

    if let Some(text) = text {
        if is_multi {
            if let Some(segments) = block.get_mut("text_segments").and_then(|value| value.as_array_mut()) {
                for segment in segments.iter_mut() {
                    if let Some(object) = segment.as_object_mut() {
                        object.insert("text".to_string(), Json::String(text.to_string()));
                    }
                }
            }
        } else {
            block.insert("text".to_string(), Json::String(text.to_string()));
        }
    }

    // The font of a `multi_rich_text` block lives in the segments.
    if let Some(font) = setting.font.as_deref() {
        if is_multi {
            if let Some(segments) = block.get_mut("text_segments").and_then(|value| value.as_array_mut()) {
                for segment in segments.iter_mut() {
                    if let Some(object) = segment.as_object_mut() {
                        object.insert("font_path".to_string(), Json::String(font.to_string()));
                    }
                }
            }
        } else {
            block.insert("font_path".to_string(), Json::String(font.to_string()));
        }
    }

    if let Some(color) = setting.color.as_deref() {
        if is_multi {
            if let Some(segments) = block.get_mut("text_segments").and_then(|value| value.as_array_mut()) {
                for segment in segments.iter_mut() {
                    if let Some(object) = segment.as_object_mut() {
                        object.insert("color".to_string(), Json::String(color.to_string()));
                    }
                }
            }
        } else {
            block.insert("color".to_string(), Json::String(color.to_string()));
        }
    }

    // The size of a block is the `height` of the block (or of its segments).
    if let Some(size) = setting.size {
        apply_size(block, size);
    }
}

/// Applies a size (in percent) to a block.
fn apply_size(block: &mut serde_json::Map<String, Json>, size: f64) {
    let factor = size / 100.0;
    let scale_value = |value: Option<&Json>| -> Option<f64> {
        match value? {
            Json::Number(number) => number.as_f64(),
            Json::String(text) => text.trim().parse::<f64>().ok(),
            _ => None,
        }
    };

    if let Some(height) = block.get("height").and_then(|value| scale_value(Some(value))) {
        let scaled = (height * factor).round() as i64;
        block.insert("height".to_string(), Json::from(scaled));
        return;
    }

    if let Some(segments) = block.get_mut("text_segments").and_then(|value| value.as_array_mut()) {
        for segment in segments.iter_mut() {
            let Some(object) = segment.as_object_mut() else {
                continue;
            };
            if let Some(height) = object.get("height").and_then(|value| scale_value(Some(value))) {
                let scaled = (height * factor).round() as i64;
                object.insert("height".to_string(), Json::from(scaled));
            }
        }
    }
}

/// Applies a text setting to a `rich_text` node.
fn apply_to_text_node(node: &mut Json, setting: &TextSetting, text: Option<&str>) {
    if processor_of(node) != "rich_text" {
        return;
    }
    let Some(object) = node.as_object_mut() else {
        return;
    };
    if let Some(text) = text {
        object.insert("text".to_string(), Json::String(text.to_string()));
    }
    if let Some(font) = setting.font.as_deref() {
        object.insert("font_path".to_string(), Json::String(font.to_string()));
    }
    if let Some(color) = setting.color.as_deref() {
        object.insert("color".to_string(), Json::String(color.to_string()));
    }
    if let Some(size) = setting.size {
        let factor = size / 100.0;
        if let Some(height) = object.get("height").and_then(|value| match value {
            Json::Number(number) => number.as_f64(),
            Json::String(text) => text.trim().parse::<f64>().ok(),
            _ => None,
        }) {
            let scaled = (height * factor).round() as i64;
            object.insert("height".to_string(), Json::from(scaled));
        }
    }
}

/// Applies a text setting to a `multi_rich_text` node.
fn apply_to_multi_rich_text(node: &mut Json, setting: &TextSetting, text: Option<&str>) {
    if processor_of(node) != "multi_rich_text" {
        return;
    }
    let Some(object) = node.as_object_mut() else {
        return;
    };
    let Some(segments) = object.get_mut("text_segments").and_then(|value| value.as_array_mut()) else {
        return;
    };
    if let Some(text) = text {
        for segment in segments.iter_mut() {
            if let Some(segment) = segment.as_object_mut() {
                segment.insert("text".to_string(), Json::String(text.to_string()));
            }
        }
    }
    if let Some(font) = setting.font.as_deref() {
        for segment in segments.iter_mut() {
            if let Some(segment) = segment.as_object_mut() {
                segment.insert("font_path".to_string(), Json::String(font.to_string()));
            }
        }
    }
    if let Some(color) = setting.color.as_deref() {
        for segment in segments.iter_mut() {
            if let Some(segment) = segment.as_object_mut() {
                segment.insert("color".to_string(), Json::String(color.to_string()));
            }
        }
    }
    if let Some(size) = setting.size {
        let factor = size / 100.0;
        // The `multi_rich_text` node has one `height` for all its segments.
        if let Some(height) = object.get("height").and_then(|value| match value {
            Json::Number(number) => number.as_f64(),
            Json::String(text) => text.trim().parse::<f64>().ok(),
            _ => None,
        }) {
            let scaled = (height * factor).round() as i64;
            object.insert("height".to_string(), Json::from(scaled));
        }
    }
}

/// Applies a text setting to a single segment of a `multi_rich_text` node.
fn apply_to_segment(node: &mut Json, index: usize, setting: &TextSetting, text: Option<&str>) {
    if processor_of(node) != "multi_rich_text" {
        return;
    }
    let Some(object) = node.as_object_mut() else {
        return;
    };
    let Some(segments) = object.get_mut("text_segments").and_then(|value| value.as_array_mut()) else {
        return;
    };
    let Some(segment) = segments.get_mut(index).and_then(|value| value.as_object_mut()) else {
        return;
    };
    if let Some(text) = text {
        segment.insert("text".to_string(), Json::String(text.to_string()));
    }
    if let Some(font) = setting.font.as_deref() {
        segment.insert("font_path".to_string(), Json::String(font.to_string()));
    }
    if let Some(color) = setting.color.as_deref() {
        segment.insert("color".to_string(), Json::String(color.to_string()));
    }
}

/// Applies a setting to a text slot drawn by a composite processor.
fn apply_to_composite_text(
    node: &mut Json,
    processor: &str,
    key: &str,
    setting: &TextSetting,
    text: Option<&str>,
) {
    if processor_of(node) != processor {
        return;
    }
    let Some(object) = node.as_object_mut() else { return };
    if let Some(text) = text {
        object.insert(key.to_string(), Json::String(text.to_string()));
    }
    if let Some(font) = setting.font.as_deref() {
        object.insert(format!("{key}_font"), Json::String(font.into()));
    }
    if let Some(size) = setting.size {
        object.insert(format!("{key}_size"), Json::from(size));
    }
    if let Some(color) = setting.color.as_deref() {
        object.insert(format!("{key}_color"), Json::String(color.into()));
    }
}

/// Applies a text setting to one of the segments of a `watermark_with_timestamp` node.
fn apply_to_timestamp_segment(
    node: &mut Json,
    index: usize,
    setting: &TextSetting,
    text: Option<&str>,
) {
    if processor_of(node) != "watermark_with_timestamp" {
        return;
    }
    let Some(object) = node.as_object_mut() else {
        return;
    };
    let Some(segments) = object.get_mut("text_segments").and_then(|value| value.as_array_mut()) else {
        return;
    };
    let Some(segment) = segments.get_mut(index).and_then(|value| value.as_object_mut()) else {
        return;
    };
    if let Some(text) = text {
        segment.insert("text".to_string(), Json::String(text.to_string()));
    }
    if let Some(font) = setting.font.as_deref() {
        segment.insert("font_path".to_string(), Json::String(font.to_string()));
    }
    if let Some(color) = setting.color.as_deref() {
        segment.insert("color".to_string(), Json::String(color.to_string()));
    }
    if let Some(size) = setting.size {
        let factor = size / 100.0;
        if let Some(height) = object.get("height").and_then(|value| match value {
            Json::Number(number) => number.as_f64(),
            Json::String(text) => text.trim().parse::<f64>().ok(),
            _ => None,
        }) {
            let scaled = (height * factor).round() as i64;
            object.insert("height".to_string(), Json::from(scaled));
        }
    }
}

// ===========================================================================
// The visual settings
// ===========================================================================

/// Applies the visual settings to the node list.
fn apply_visual_settings(
    nodes: &mut Vec<Json>,
    template_name: Option<&str>,
    settings: &TemplateSettings,
    img_width: Option<u32>,
    img_height: Option<u32>,
) {
    if settings.visual.is_empty() {
        return;
    }

    let Some(params) = template_name.and_then(visual_params) else {
        return;
    };

    let geometry = Geometry {
        width: img_width.unwrap_or(0) as f64,
        height: img_height.unwrap_or(0) as f64,
    };

    // The nodes that the user switched off are removed *before* the other
    // parameters are applied — the removal changes the `select` indices of
    // the following nodes, therefore it has to happen first.
    for param in params {
        if param.kind != VisualKind::Boolean {
            continue;
        }
        let Some(value) = settings.visual.get(param.id) else {
            continue;
        };
        if json_bool(value) {
            continue;
        }
        match param.id {
            "rounded_corner" => crate::engine::template::remove_processors(nodes, "rounded_corner"),
            // The `shadow` filter is a node of its own …
            "show_shadow" => {
                crate::engine::template::remove_processors(nodes, "shadow");
                // … but the `canvas_fit` filter draws its own shadow and
                // therefore owns an `enable_shadow` flag.
                for node in nodes.iter_mut() {
                    if processor_of(node) == "canvas_fit" {
                        if let Some(object) = node.as_object_mut() {
                            if object.contains_key("enable_shadow") {
                                object.insert("enable_shadow".to_string(), Json::Bool(false));
                            }
                        }
                    }
                }
            }
            // The shadow of the `canvas_fit` filter.
            "canvas_shadow" => {
                for node in nodes.iter_mut() {
                    if processor_of(node) == "canvas_fit" {
                        if let Some(object) = node.as_object_mut() {
                            if object.contains_key("enable_shadow") {
                                object.insert("enable_shadow".to_string(), Json::Bool(false));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    for param in params {
        let Some(value) = settings.visual.get(param.id) else {
            continue;
        };
        // BEGIN GENERATED VISUAL NODE SCOPE
        let scoped_nodes: Option<&[usize]> = match (template_name.unwrap_or_default(), param.id) {
            ("柯达Portra胶片条", "frame_color") => Some(&[4]),
            ("依尔福黑白暗房", "frame_color") => Some(&[4]),
            ("依尔福黑白暗房", "text_color") => Some(&[5]),
            ("120中画幅6×6方片", "text_color") => Some(&[4]),
            ("博物馆超大留白", "frame_color") => Some(&[2]),
            ("联系印样网格", "frame_color") => Some(&[2, 14]),
            ("极简黑白线框", "frame_color") => Some(&[2]),
            ("极简黑白线框", "text_color") => Some(&[4]),
            ("暖色大地系", "frame_color") => Some(&[2]),
            ("暖色大地系", "text_color") => Some(&[4]),
            ("赛博霓虹", "frame_color") => Some(&[1]),
            ("赛博霓虹", "text_color") => Some(&[7]),
            ("小红书竖版3比4封面", "text_color") => Some(&[6]),
            ("宝丽来撕边", "frame_color") => Some(&[0]),
            _ => None,
        };
        for (index, node) in nodes.iter_mut().enumerate() {
            if scoped_nodes.is_some_and(|indices| !indices.contains(&index))
                || !target_matches(param.target, node)
            {
                continue;
            }
        // END GENERATED VISUAL NODE SCOPE
            apply_visual_param(node, param, value, &geometry);
        }
    }
}

/// `true` when a node is the node a visual parameter belongs to.
///
/// A template reuses the same node key (`color`) for very different things:
/// the paper of a `拍立得` and the background of its watermark are both
/// called `color`. The target therefore decides *which* node a parameter
/// may write to.
fn target_matches(target: VisualTarget, node: &Json) -> bool {
    let processor = processor_of(node);
    match target {
        VisualTarget::Watermark => processor == "watermark",
        VisualTarget::CanvasFit => processor == "canvas_fit",
        VisualTarget::Margin => processor == "margin",
        VisualTarget::RoundedCorner => processor == "rounded_corner",
        VisualTarget::Shadow => processor == "shadow",
        VisualTarget::Blur => processor == "blur",
        VisualTarget::FilmFrame => processor == "film_frame",
        VisualTarget::GlassCard => processor == "glass_card",
        VisualTarget::CameraBody => processor == "camera_body",
        VisualTarget::Alignment => processor == "alignment",
        VisualTarget::MagazineSidebar => processor == "magazine_sidebar",
        VisualTarget::ColorPalette => processor == "color_palette",
        VisualTarget::Concat => processor == "concat",
        // The text nodes carry their own colour — but a `watermark` node
        // holds its text in the four blocks, therefore the blocks count as
        // text nodes as well.
        VisualTarget::RichText => {
            processor == "rich_text"
                || processor == "multi_rich_text"
                || processor == "watermark_with_timestamp"
                || processor == "watermark"
        }
    }
}
/// The dimensions of the rendered image.
///
/// The templates express their sizes relative to the image (`{{ vh(2) }}`),
/// therefore the visual parameters that are percentages have to be
/// converted into pixels.
#[derive(Debug, Clone, Copy, Default)]
pub struct Geometry {
    /// The width of the image in pixels.
    pub width: f64,
    /// The height of the image in pixels.
    pub height: f64,
}

impl Geometry {
    /// A percentage of the height of the image (in pixels).
    pub fn percent_of_height(&self, percent: f64) -> i64 {
        if self.height <= 0.0 {
            return percent.round() as i64;
        }
        ((self.height * percent / 100.0).round() as i64).max(0)
    }

    /// A percentage of the width of the image (in pixels).
    pub fn percent_of_width(&self, percent: f64) -> i64 {
        if self.width <= 0.0 {
            return percent.round() as i64;
        }
        ((self.width * percent / 100.0).round() as i64).max(0)
    }
}

/// Applies a single visual parameter to a node.
fn apply_visual_param(
    node: &mut Json,
    param: &VisualParam,
    value: &Json,
    geometry: &Geometry,
) {
    match param.kind {
        VisualKind::Boolean => {
            let enabled = json_bool(value);
            match param.id {
                "show_sprockets" => node["show_sprockets"] = Json::Bool(enabled),
                "show_logo" => {
                    if !enabled {
                        for key in ["left_logo", "right_logo", "center_logo"] {
                            if let Some(object) = node.as_object_mut() {
                                object.remove(key);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        VisualKind::Number => {
            let Some(number) = json_f64(value) else {
                return;
            };
            match param.id {
                // The corner / shadow / blur radii of the templates are
                // expressed as a percentage of the image height.
                "corner_radius_vh" => {
                    // The `canvas_fit` filter owns its own `corner_radius_vh`
                    // (already a percentage), the `rounded_corner` filter
                    // owns a `border_radius` (in pixels).
                    if node.get("corner_radius_vh").is_some() {
                        set_ratio(node, "corner_radius_vh", number);
                    } else {
                        set_pixels(node, "border_radius", geometry.percent_of_height(number));
                    }
                }
                "shadow_radius_vh" => {
                    if node.get("shadow_radius_vh").is_some() {
                        set_ratio(node, "shadow_radius_vh", number);
                    } else {
                        set_pixels(node, "shadow_radius", geometry.percent_of_height(number));
                    }
                }
                "blur_radius_vh" => {
                    if node.get("blur_radius_vh").is_some() {
                        set_ratio(node, "blur_radius_vh", number);
                    } else {
                        set_pixels(node, "blur_radius", geometry.percent_of_height(number));
                    }
                }
                // The absolute pixel values.
                "shadow_radius" => {
                    set_pixels(node, "shadow_radius", number.round() as i64);
                }
                "blur_radius" => {
                    set_pixels(node, "blur_radius", number.round() as i64);
                }
                // The ratios of the `film_frame` / `glass_card` filters.
                "strip_ratio" => {
                    set_ratio(node, "strip_ratio", number);
                }
                "margin_vh" => {
                    set_ratio(node, "margin_vh", number);
                }
                "date_inset" => set_ratio(node, "inset_vh", number),
                "sidebar_width" => set_ratio(node, "sidebar_width", number),
                "tint_opacity" => set_ratio(node, "tint_opacity", number),
                // The margin around the camera body (a percentage of the body
                // width, like the `padding` of the `camera_body` filter).
                "body_padding" => set_ratio(node, "padding", number),
                "card_height_vh" => {
                    set_ratio(node, "card_height_vh", number);
                }
                "logo_height_vh" => {
                    set_ratio(node, "center_height", number);
                }
                // The `canvas_fit` filter owns its own percentage based
                // padding.
                "canvas_padding_vh" => {
                    set_ratio(node, "padding_vh", number);
                }
                "canvas_corner_radius_vh" => {
                    set_ratio(node, "corner_radius_vh", number);
                }
                _ => {}
            }
        }
        VisualKind::Color => {
            let Some(color) = value.as_str().map(|value| value.to_string()) else {
                return;
            };
            if parse_color(&Json::String(color.clone())).is_err() {
                return;
            }
            match param.id {
                // The background of the watermark (the `color` of the
                // `watermark` node).
                "background_color" => {
                    set_color(node, "color", &color);
                }
                "delimiter_color" => {
                    set_color(node, "delimiter_color", &color);
                }
                // The backdrop of the `canvas_fit` filter.
                "canvas_backdrop" => {
                    set_color(node, "color", &color);
                }
                "sidebar_color" => set_color(node, "sidebar_color", &color),
                // The colour of the paper / the frame (`margin`).
                "frame_color" => {
                    set_color(node, "color", &color);
                }
                "film_color" => {
                    set_color(node, "film_color", &color);
                }
                "hole_color" => {
                    set_color(node, "hole_color", &color);
                }
                // The ink of the text: the `film_frame` / `glass_card` filters
                // own a `text_color`, a plain text node owns its `color`.
                "text_color" => {
                    if node.get("text_color").is_some() {
                        set_color(node, "text_color", &color);
                    } else if param.target.is_text() {
                        set_color(node, "color", &color);
                    }
                }
                "tint_color" => {
                    set_color(node, "tint_color", &color);
                }
                "border_color" => {
                    set_color(node, "border_color", &color);
                }
                "muted_color" => {
                    set_color(node, "muted_color", &color);
                }
                // The background of the colour palette.
                "palette_background" => {
                    set_color(node, "background", &color);
                }
                // The paper and the caption colour of the `camera_body` filter.
                "camera_background" => {
                    set_color(node, "background", &color);
                }
                "caption_color" => set_color(node, "caption_color", &color),
                _ => {}
            }
        }
        VisualKind::Enum => {
            let Some(text) = value.as_str().map(|value| value.to_string()) else {
                return;
            };
            match param.id {
                // The shape of the colour palette of the `色卡画廊` template.
                "palette_shape" => {
                    if !matches!(text.as_str(), "pill" | "circle" | "bar") {
                        return;
                    }
                    set_string(node, "shape", &text);
                }
                "camera_model" => {
                    set_string(node, "body", if text == "auto" { "" } else { &text });
                }
                // The fill mode of the photo inside the screen.
                "photo_fit" => {
                    if !matches!(text.as_str(), "cover" | "contain") {
                        return;
                    }
                    set_string(node, "photo_fit", &text);
                }
                _ => {}
            }
        }
    }
}

/// Sets a pixel based parameter of a node (the value is an integer).
///
/// The parameter is only written when the node actually has it — a template
/// without a `shadow` node must not get one.
fn set_pixels(node: &mut Json, key: &str, value: i64) {
    let Some(object) = node.as_object_mut() else {
        return;
    };
    if !object.contains_key(key) {
        return;
    }
    object.insert(key.to_string(), Json::from(value));
}

/// Sets a ratio based parameter of a node (the value is a float).
fn set_ratio(node: &mut Json, key: &str, value: f64) {
    let Some(object) = node.as_object_mut() else {
        return;
    };
    if !object.contains_key(key) {
        return;
    }
    object.insert(key.to_string(), serde_json::json!(value));
}

/// Sets a colour parameter of a node.
fn set_color(node: &mut Json, key: &str, color: &str) {
    let Some(object) = node.as_object_mut() else {
        return;
    };
    if !object.contains_key(key) {
        return;
    }
    object.insert(key.to_string(), Json::String(color.to_string()));
}

/// Sets a string parameter of a node.
fn set_string(node: &mut Json, key: &str, value: &str) {
    let Some(object) = node.as_object_mut() else {
        return;
    };
    if !object.contains_key(key) {
        return;
    }
    object.insert(key.to_string(), Json::String(value.to_string()));
}

/// Reads a boolean out of a JSON value.
fn json_bool(value: &Json) -> bool {
    match value {
        Json::Bool(value) => *value,
        Json::Number(number) => number.as_f64().map(|value| value != 0.0).unwrap_or(false),
        Json::String(text) => !text.is_empty() && text != "false" && text != "0",
        _ => false,
    }
}

/// Reads a number out of a JSON value.
fn json_f64(value: &Json) -> Option<f64> {
    match value {
        Json::Number(number) => number.as_f64(),
        Json::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    }
}

// ===========================================================================
// Merging
// ===========================================================================

/// Merges two `template_settings` objects (the per-photo settings win).
///
/// The merge is *deep* on the region level: a per-photo region only replaces
/// the fields it actually sets, so a global font stays global.
pub fn merge_template_settings(global: Option<&Json>, per_photo: Option<&Json>) -> Option<Json> {
    let global = global.and_then(|value| value.get("template_settings"));
    let per_photo = per_photo.and_then(|value| value.get("template_settings"));
    if global.is_none() && per_photo.is_none() {
        return None;
    }

    let mut text: serde_json::Map<String, Json> = serde_json::Map::new();
    let mut visual: serde_json::Map<String, Json> = serde_json::Map::new();

    for source in [global, per_photo].into_iter().flatten() {
        if let Some(entries) = source.get("text").and_then(|value| value.as_object()) {
            for (region, value) in entries {
                match text.get_mut(region) {
                    Some(existing) => {
                        if let (Some(existing), Some(value)) =
                            (existing.as_object_mut(), value.as_object())
                        {
                            for (key, item) in value {
                                if !item.is_null() {
                                    existing.insert(key.clone(), item.clone());
                                }
                            }
                        } else {
                            text.insert(region.clone(), value.clone());
                        }
                    }
                    None => {
                        text.insert(region.clone(), value.clone());
                    }
                }
            }
        }
        if let Some(entries) = source.get("visual").and_then(|value| value.as_object()) {
            for (id, value) in entries {
                if !value.is_null() {
                    visual.insert(id.clone(), value.clone());
                }
            }
        }
    }

    if text.is_empty() && visual.is_empty() {
        return None;
    }

    Some(serde_json::json!({
        "text": Json::Object(text),
        "visual": Json::Object(visual),
    }))
}

#[cfg(test)]
mod tests {

    use super::*;
    use serde_json::json;

    #[test]
    fn parses_the_text_settings() {
        let overrides = json!({
            "template_settings": {
                "text": {
                    "left_top": {"content": "camera", "size": 120, "color": "#FF0000"},
                    "left_bottom": {"content": "hidden"},
                },
                "visual": {"rounded_corner": false},
            }
        });
        let settings = TemplateSettings::from_overrides(Some(&overrides));
        assert_eq!(settings.text.len(), 2);
        let left_top = settings.text_setting("left_top").unwrap();
        assert_eq!(left_top.content, Some(TextContent::Camera));
        assert_eq!(left_top.size, Some(120.0));
        assert_eq!(left_top.color.as_deref(), Some("#FF0000"));
        assert_eq!(
            settings.text_setting("left_bottom").unwrap().content,
            Some(TextContent::Hidden)
        );
        assert_eq!(settings.visual.get("rounded_corner"), Some(&json!(false)));
    }

    #[test]
    fn camera_selection_can_override_and_restore_exif_matching() {
        for template in ["相机机身合成", "相机机身合成-横版"] {
            let mut nodes = vec![json!({"processor_name":"camera_body", "body":""})];
            for (choice, expected) in [("FUJIFILM X-T3", "FUJIFILM X-T3"), ("auto", "")] {
                let overrides = json!({"template_settings":{"visual":{"camera_model":choice}}});
                let settings = TemplateSettings::from_overrides(Some(&overrides));
                apply_visual_settings(&mut nodes, Some(template), &settings, None, None);
                assert_eq!(nodes[0]["body"], expected);
            }
        }
    }

    #[test]
    fn ignores_empty_settings() {
        let overrides = json!({"template_settings": {"text": {"left_top": {}}}});
        let settings = TemplateSettings::from_overrides(Some(&overrides));
        assert!(settings.is_empty());
    }

    #[test]
    fn applies_the_text_to_a_watermark_block() {
        let mut nodes = vec![json!({
            "processor_name": "watermark",
            "left_top": {"processor_name": "rich_text", "text": "old", "color": "#000000"},
        })];
        let overrides = json!({
            "template_settings": {
                "text": {"left_top": {"content": "custom", "value": "hello", "color": "#FF0000"}},
            }
        });
        let settings = TemplateSettings::from_overrides(Some(&overrides));
        let context = TextContext::default();
        apply_template_settings(&mut nodes, Some("标准水印"), &settings, &context, Some(1000), Some(500));
        assert_eq!(nodes[0]["left_top"]["text"], "hello");
        assert_eq!(nodes[0]["left_top"]["color"], "#FF0000");
    }

    #[test]
    fn hides_a_region() {
        let mut nodes = vec![json!({
            "processor_name": "watermark",
            "left_top": {"processor_name": "rich_text", "text": "old"},
        })];
        let overrides = json!({
            "template_settings": {"text": {"left_top": {"content": "hidden"}}},
        });
        let settings = TemplateSettings::from_overrides(Some(&overrides));
        let context = TextContext::default();
        apply_template_settings(&mut nodes, Some("标准水印"), &settings, &context, Some(1000), Some(500));
        // A hidden region keeps its key but loses its text.
        assert_eq!(nodes[0]["left_top"]["text"], "");
    }

    #[test]
    fn resolves_the_camera_parameters() {
        let mut exif = crate::engine::exif::ExifData::new();
        exif.insert("FocalLengthIn35mmFormat".to_string(), "35".to_string());
        exif.insert("FNumber".to_string(), "1.8".to_string());
        exif.insert("ShutterSpeed".to_string(), "1/250".to_string());
        exif.insert("ISO".to_string(), "400".to_string());
        let context = TextContext::from_exif(&exif);
        assert_eq!(
            context.camera.as_deref(),
            Some("35 f/1.8 1/250s ISO400")
        );
    }

    #[test]
    fn resolves_the_date() {
        let mut exif = crate::engine::exif::ExifData::new();
        exif.insert(
            "DateTimeOriginal".to_string(),
            "2026:06:15 18:30:12".to_string(),
        );
        let context = TextContext::from_exif(&exif);
        assert_eq!(context.date.as_deref(), Some("2026-06-15 18:30"));
    }

    #[test]
    fn merges_the_template_settings() {
        let global = json!({
            "template_settings": {
                "text": {"left_top": {"font": "A.otf", "size": 120}},
                "visual": {"shadow_radius": 10},
            }
        });
        let per_photo = json!({
            "template_settings": {
                "text": {"left_top": {"size": 200}},
                "visual": {"shadow_radius": 20},
            }
        });
        let merged = merge_template_settings(Some(&global), Some(&per_photo)).unwrap();
        assert_eq!(merged["text"]["left_top"]["font"], "A.otf");
        assert_eq!(merged["text"]["left_top"]["size"], 200);
        assert_eq!(merged["visual"]["shadow_radius"], 20);
    }

    #[test]
    fn every_builtin_template_has_regions_and_params() {
        assert_eq!(TEXT_REGIONS.len(), VISUAL_PARAMS.len());
        for (name, regions) in TEXT_REGIONS {
            assert!(visual_params(name).is_some(), "{name} has no visual params");
            assert_eq!(regions.is_empty(), *name == "65比24全景留边", "{name}");
            let mut ids: Vec<&str> = regions.iter().map(|region| region.id).collect();
            ids.sort_unstable();
            let count = ids.len();
            ids.dedup();
            assert_eq!(ids.len(), count, "{name} has duplicate region ids");
        }
    }
}

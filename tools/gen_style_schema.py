#!/usr/bin/env python3
"""The single source of truth of the per-style fine settings.

The script generates

* `desktop/src-tauri/src/engine/template_settings.rs` — the `VISUAL_PARAMS`
  table (the Rust side of the contract),
* `desktop/src/lib/style-schema.ts` — the `TEMPLATE_STYLE_SCHEMAS` table (the
  TypeScript side of the contract),

so that the two can never drift apart.

Every visual parameter states the node it belongs to (`target`). A template
reuses the very same node key (`color`) for completely different things — the
paper of a `拍立得` and the background of its watermark are both called
`color` — therefore the target is what keeps a parameter from repainting
every node that happens to own the key.

Usage:
    python3 tools/gen_style_schema.py [--check]

`--check` verifies that the generated files are up to date (it exits with a
non-zero status when they are not).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
RUST_FILE = ROOT / "desktop/src-tauri/src/engine/template_settings.rs"
TS_FILE = ROOT / "desktop/src/lib/style-schema.ts"

# --------------------------------------------------------------------------
# The kinds of a visual parameter
# --------------------------------------------------------------------------

BOOL = "boolean"
NUMBER = "number"
COLOR = "color"
ENUM = "enum"

# The node a visual parameter is written to. The Rust names are the
# `VisualTarget` variants, the TypeScript names are the same.
TARGETS = {
    "watermark": "Watermark",
    "canvas_fit": "CanvasFit",
    "margin": "Margin",
    "rounded_corner": "RoundedCorner",
    "shadow": "Shadow",
    "blur": "Blur",
    "film_frame": "FilmFrame",
    "glass_card": "GlassCard",
    "color_palette": "ColorPalette",
    "concat": "Concat",
    "rich_text": "RichText",
    "alignment": "Alignment",
    "magazine_sidebar": "MagazineSidebar",
}

# --------------------------------------------------------------------------
# The text regions of the built-in templates
# --------------------------------------------------------------------------

WATERMARK = [
    ("left_top", "左上"),
    ("left_bottom", "左下"),
    ("right_top", "右上"),
    ("right_bottom", "右下"),
]
POLAROID = [
    ("left_top", "左上"),
    ("left_bottom", "左下"),
    ("right_top", "右上"),
    ("right_bottom", "右下"),
]
FILM = [
    ("top_left", "左上"),
    ("top_right", "右上"),
    ("bottom_left", "左下"),
    ("bottom_right", "右下"),
]
GLASS = [
    ("title", "标题"),
    ("subtitle", "副标题"),
    ("right_top", "右上"),
    ("right_bottom", "右下"),
]
CAPTION = [("caption", "说明")]
TITLE_CAPTION = [("title", "机型"), ("caption", "参数")]
TIMESTAMP = [("folder", "文件夹名"), ("timestamp", "时间")]


def p(id, label, kind, default, target, **extra):
    """Builds the description of a visual parameter."""
    entry = {"id": id, "label": label, "kind": kind, "default": default, "target": target}
    entry.update(extra)
    return entry


# --------------------------------------------------------------------------
# The visual parameters of the built-in templates
# --------------------------------------------------------------------------

VISUAL: dict[str, list[dict]] = {
    "标准水印": [
        p("background_color", "水印底色", COLOR, "#FFFFFF", "watermark"),
        p("delimiter_color", "分隔线颜色", COLOR, "#D8D8D6", "watermark"),
        p("show_logo", "显示品牌 Logo", BOOL, True, "watermark"),
    ],
    "标准水印2": [
        p("rounded_corner", "圆角", BOOL, True, "rounded_corner"),
        p("corner_radius_vh", "圆角半径 (% 高)", NUMBER, 1.0, "rounded_corner", min=0, max=10, step=0.1),
        p("shadow_radius", "阴影半径 (px)", NUMBER, 100, "shadow", min=0, max=400, step=1),
        p("background_color", "水印底色", COLOR, "#FFFFFF", "watermark"),
        p("show_logo", "显示品牌 Logo", BOOL, True, "watermark"),
    ],
    "小红书3比4画幅": [
        p("background_color", "水印底色", COLOR, "#FFFFFF", "watermark"),
        p("delimiter_color", "分隔线颜色", COLOR, "#D8D8D6", "watermark"),
        p("show_logo", "显示品牌 Logo", BOOL, True, "watermark"),
        p("canvas_backdrop", "画幅底色", COLOR, "#F6F6F4", "canvas_fit"),
        p("canvas_shadow", "画幅阴影", BOOL, True, "canvas_fit"),
        p("canvas_corner_radius_vh", "画幅圆角 (% 高)", NUMBER, 1.2, "canvas_fit", min=0, max=10, step=0.1),
    ],
    "色卡画廊": [
        p("background_color", "水印底色", COLOR, "#F6F6F4", "watermark"),
        p("delimiter_color", "分隔线颜色", COLOR, "#D4D4D0", "watermark"),
        p("show_logo", "显示品牌 Logo", BOOL, True, "watermark"),
        p("palette_shape", "色卡形状", ENUM, "pill", "color_palette", options=["pill", "circle", "bar"]),
        p("palette_background", "色卡底色", COLOR, "#F6F6F4", "color_palette"),
    ],
    "美术馆卡纸": [
        p("background_color", "水印底色", COLOR, "#F7F6F2", "watermark"),
        p("show_logo", "显示品牌 Logo", BOOL, True, "watermark"),
        p("logo_height_vh", "Logo 高度 (% 高)", NUMBER, 2.0, "watermark", min=0.5, max=10, step=0.1),
        p("frame_color", "卡纸颜色", COLOR, "#FFFFFF", "margin"),
    ],
    "暗黑徕卡极简": [
        p("background_color", "水印底色", COLOR, "#111111", "watermark"),
        p("delimiter_color", "分隔线颜色", COLOR, "#2E2E30", "watermark"),
        p("frame_color", "外框颜色", COLOR, "#111111", "margin"),
    ],
    "拍立得": [
        p("background_color", "水印底色", COLOR, "#FBFBF8", "watermark"),
        p("frame_color", "相纸颜色", COLOR, "#E4E2DC", "margin"),
    ],
    "哈苏中画幅1比1": [
        p("background_color", "水印底色", COLOR, "#FFFFFF", "watermark"),
        p("canvas_backdrop", "画幅底色", COLOR, "#FFFFFF", "canvas_fit"),
        p("show_shadow", "画幅阴影", BOOL, True, "canvas_fit"),
        p("canvas_padding_vh", "画幅留白 (% 高)", NUMBER, 8.0, "canvas_fit", min=0, max=30, step=0.1),
    ],
    "logo居中": [
        p("background_color", "水印底色", COLOR, "#FFFFFF", "watermark"),
        p("show_logo", "显示品牌 Logo", BOOL, True, "watermark"),
        p("logo_height_vh", "Logo 高度 (% 高)", NUMBER, 2.0, "watermark", min=0.5, max=10, step=0.1),
    ],
    "135胶片底片": [
        p("film_color", "胶片颜色", COLOR, "#141413", "film_frame"),
        p("show_sprockets", "显示齿孔", BOOL, True, "film_frame"),
        p("hole_color", "齿孔颜色", COLOR, "#F4F3EE", "film_frame"),
        p("text_color", "字样颜色", COLOR, "#E6A84C", "film_frame"),
        p("strip_ratio", "胶片边比例", NUMBER, 0.125, "film_frame", min=0.06, max=0.25, step=0.005),
    ],
    "磨砂玻璃浮卡": [
        p("tint_opacity", "玻璃底色不透明度 (%)", NUMBER, 46, "glass_card", min=0, max=100, step=1),
        p("tint_color", "玻璃底色", COLOR, "#12141A76", "glass_card"),
        p("border_color", "描边颜色", COLOR, "#FFFFFF60", "glass_card"),
        p("text_color", "标题颜色", COLOR, "#FFFFFFF8", "glass_card"),
        p("muted_color", "副标题颜色", COLOR, "#E4E8F0C6", "glass_card"),
        p("blur_radius", "背景模糊半径", NUMBER, 36, "glass_card", min=4, max=120, step=1),
        p("margin_vh", "边距 (% 高)", NUMBER, 3.6, "glass_card", min=1, max=12, step=0.1),
        p("card_height_vh", "卡片高度 (% 高)", NUMBER, 10.5, "glass_card", min=6, max=22, step=0.1),
        p("corner_radius_vh", "圆角半径 (% 高)", NUMBER, 2.2, "glass_card", min=0.4, max=8, step=0.1),
    ],
    "右下角参数": [
        p("text_color", "文字颜色", COLOR, "#FFFFFF", "rich_text"),
    ],
    "暗房黑边留白": [
        p("text_color", "文字颜色", COLOR, "#3A3936", "rich_text"),
        p("frame_color", "外框颜色", COLOR, "#141413", "margin"),
    ],
    "电影宽银幕": [
        p("text_color", "文字颜色", COLOR, "#E6E4DE", "rich_text"),
        p("frame_color", "黑边颜色", COLOR, "#0C0C0C", "margin"),
    ],
    "背景模糊": [
        p("text_color", "文字颜色", COLOR, "#FFFFFF", "rich_text"),
        p("corner_radius_vh", "圆角半径 (% 高)", NUMBER, 2.0, "rounded_corner", min=0, max=10, step=0.1),
        p("shadow_radius_vh", "阴影半径 (% 高)", NUMBER, 1.0, "shadow", min=0, max=10, step=0.1),
        p("blur_radius_vh", "背景模糊半径 (% 高)", NUMBER, 3.0, "blur", min=0, max=15, step=0.1),
    ],
    "智能背景模糊": [
        p("blur_brand", "相机风格", ENUM, "auto", "rich_text", options=["auto", "generic", "nikon", "sony", "fujifilm"]),
        p("corner_radius_vh", "圆角半径 (% 高)", NUMBER, 2.0, "rounded_corner", min=0, max=10, step=0.1),
        p("shadow_radius_vh", "阴影半径 (% 高)", NUMBER, 1.0, "shadow", min=0, max=10, step=0.1),
        p("blur_radius_vh", "背景模糊半径 (% 高)", NUMBER, 3.0, "blur", min=0, max=15, step=0.1),
    ],
    "尼康专用背景模糊": [
        p("text_color", "文字颜色", COLOR, "#FFFFFF", "rich_text"),
        p("corner_radius_vh", "圆角半径 (% 高)", NUMBER, 2.0, "rounded_corner", min=0, max=10, step=0.1),
        p("shadow_radius_vh", "阴影半径 (% 高)", NUMBER, 1.0, "shadow", min=0, max=10, step=0.1),
        p("blur_radius_vh", "背景模糊半径 (% 高)", NUMBER, 3.0, "blur", min=0, max=15, step=0.1),
    ],
    "索尼专用背景模糊": [
        p("text_color", "文字颜色", COLOR, "#FFFFFF", "rich_text"),
        p("corner_radius_vh", "圆角半径 (% 高)", NUMBER, 2.0, "rounded_corner", min=0, max=10, step=0.1),
        p("shadow_radius_vh", "阴影半径 (% 高)", NUMBER, 1.0, "shadow", min=0, max=10, step=0.1),
        p("blur_radius_vh", "背景模糊半径 (% 高)", NUMBER, 3.0, "blur", min=0, max=15, step=0.1),
    ],
    "富士专用背景模糊": [
        p("text_color", "文字颜色", COLOR, "#FFFFFF", "rich_text"),
        p("corner_radius_vh", "圆角半径 (% 高)", NUMBER, 2.0, "rounded_corner", min=0, max=10, step=0.1),
        p("shadow_radius_vh", "阴影半径 (% 高)", NUMBER, 1.0, "shadow", min=0, max=10, step=0.1),
        p("blur_radius_vh", "背景模糊半径 (% 高)", NUMBER, 3.0, "blur", min=0, max=15, step=0.1),
    ],
    "文件夹名+右下角参数": [
        p("text_color", "文字颜色", COLOR, "#E88D34", "rich_text"),
    ],
    "65比24全景留边": [
        p("canvas_backdrop", "画幅底色", COLOR, "#171717", "canvas_fit"),
        p("canvas_padding_vh", "留白 (% 画幅高)", NUMBER, 4.0, "canvas_fit", min=0, max=20, step=0.5),
    ],
    "橙色日期压印": [
        p("date_inset", "边距 (% 高)", NUMBER, 4.0, "alignment", min=0, max=15, step=0.5),
    ],
    "杂志边栏": [
        p("sidebar_width", "栏宽 (% 原图宽)", NUMBER, 32.0, "magazine_sidebar", min=15, max=55, step=1),
        p("sidebar_color", "栏底色", COLOR, "#F7F2E9", "magazine_sidebar"),
    ],
}

# The text regions of the built-in templates.
TEXT: dict[str, list[tuple[str, str]]] = {
    "标准水印": WATERMARK,
    "标准水印2": WATERMARK,
    "小红书3比4画幅": WATERMARK,
    "色卡画廊": WATERMARK,
    "美术馆卡纸": WATERMARK,
    "暗黑徕卡极简": WATERMARK,
    "拍立得": POLAROID,
    "哈苏中画幅1比1": WATERMARK,
    "logo居中": [
        ("left_top", "左上"),
        ("left_bottom", "左下"),
        ("right_top", "右上"),
        ("right_bottom", "右下"),
    ],
    "135胶片底片": FILM,
    "磨砂玻璃浮卡": GLASS,
    "右下角参数": CAPTION,
    "暗房黑边留白": CAPTION,
    "电影宽银幕": CAPTION,
    "背景模糊": TITLE_CAPTION,
    "智能背景模糊": TITLE_CAPTION,
    "尼康专用背景模糊": TITLE_CAPTION,
    "索尼专用背景模糊": TITLE_CAPTION,
    "富士专用背景模糊": TITLE_CAPTION,
    "文件夹名+右下角参数": TIMESTAMP,
    "65比24全景留边": [],
    "橙色日期压印": [("date", "日期压印")],
    "杂志边栏": [("title", "标题"), ("subtitle", "小字")],
}

# The order of the templates (the gallery shows them in this order).
TEMPLATE_ORDER = list(VISUAL.keys())


# --------------------------------------------------------------------------
# The Rust generator
# --------------------------------------------------------------------------

def rust_literal(value) -> str:
    """A Rust literal for a JSON value."""
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        # The `Number` variant of `VisualValue` holds an `f64`, therefore the
        # literal always carries a decimal point.
        return repr(float(value))
    if isinstance(value, str):
        return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'
    raise TypeError(value)


def rust_kind(kind: str) -> str:
    return {
        BOOL: "VisualKind::Boolean",
        NUMBER: "VisualKind::Number",
        COLOR: "VisualKind::Color",
        ENUM: "VisualKind::Enum",
    }[kind]


def rust_default(entry: dict) -> str:
    kind = entry["kind"]
    value = entry["default"]
    if kind == BOOL:
        return f"VisualValue::Boolean({rust_literal(value)})"
    if kind == NUMBER:
        return f"VisualValue::Number({rust_literal(value)})"
    if kind == COLOR:
        return f"VisualValue::Color({rust_literal(value)})"
    return f"VisualValue::Enum({rust_literal(value)})"


def render_rust_visual() -> str:
    out = ["pub const VISUAL_PARAMS: &[(&str, &[VisualParam])] = &["]
    for name in TEMPLATE_ORDER:
        out.append("    (")
        out.append(f"        {rust_literal(name)},")
        out.append("        &[")
        for entry in VISUAL[name]:
            out.append("            VisualParam {")
            out.append(f"                id: {rust_literal(entry['id'])},")
            out.append(f"                label: {rust_literal(entry['label'])},")
            out.append(f"                kind: {rust_kind(entry['kind'])},")
            out.append(f"                default: {rust_default(entry)},")
            out.append(f"                target: VisualTarget::{TARGETS[entry['target']]},")
            out.append("            },")
        out.append("        ],")
        out.append("    ),")
    out.append("];")
    return "\n".join(out)


def render_rust_text() -> str:
    out = ["pub const TEXT_REGIONS: &[(&str, &[TextRegion])] = &["]
    for name in TEMPLATE_ORDER:
        out.append("    (")
        out.append(f"        {rust_literal(name)},")
        out.append("        &[")
        for region_id, label in TEXT[name]:
            out.append(
                f"            TextRegion {{ id: {rust_literal(region_id)}, "
                f"label: {rust_literal(label)}, kind: {rust_region_kind(name, region_id)} }},"
            )
        out.append("        ],")
        out.append("    ),")
    out.append("];")
    return "\n".join(out)


def rust_region_kind(template: str, region_id: str) -> str:
    """The `RegionKind` of a text region.

    The kind tells the renderer where it has to look for the region: the four
    blocks of a `watermark` node, the text of a `rich_text` node, one of the
    typography slots of a `film_frame` / `glass_card` node, ...
    """
    # The `watermark` templates: the four blocks of the node.
    if template in (
        "标准水印",
        "标准水印2",
        "小红书3比4画幅",
        "色卡画廊",
        "美术馆卡纸",
        "暗黑徕卡极简",
        "拍立得",
        "哈苏中画幅1比1",
        "logo居中",
    ):
        return f"RegionKind::WatermarkBlock({rust_literal(region_id)})"
    # The `film_frame` / `glass_card` filters draw their own typography.
    if template == "135胶片底片":
        return f"RegionKind::FilmFrame({rust_literal(region_id)})"
    if template == "磨砂玻璃浮卡":
        return f"RegionKind::GlassCard({rust_literal(region_id)})"
    if template == "杂志边栏":
        return f"RegionKind::MagazineSidebar({rust_literal(region_id)})"
    # The `watermark_with_timestamp` filter.
    if template == "文件夹名+右下角参数":
        index = 0 if region_id == "folder" else 2
        return f"RegionKind::TimestampSegment({index})"
    # The brand specific templates pair a `multi_rich_text` (the model) with a
    # `rich_text` (the parameters).
    if template in ("智能背景模糊", "尼康专用背景模糊", "索尼专用背景模糊", "富士专用背景模糊"):
        return (
            "RegionKind::MultiRichTextNode(0)"
            if region_id == "title"
            else "RegionKind::RichTextNode(0)"
        )
    # The `背景模糊` family owns two `rich_text` nodes: the model (the first
    # one) and the parameters (the second one).
    if template in ("背景模糊",):
        return (
            "RegionKind::RichTextNode(0)"
            if region_id == "title"
            else "RegionKind::RichTextNode(1)"
        )
    # The plain caption templates.
    return "RegionKind::RichTextNode(0)"


# --------------------------------------------------------------------------
# The TypeScript generator
# --------------------------------------------------------------------------

def ts_literal(value) -> str:
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        return repr(float(value))
    if isinstance(value, str):
        return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'
    raise TypeError(value)


def render_ts() -> str:
    out: list[str] = []
    out.append("/**")
    out.append(" * The per-style fine settings of the built-in templates.")
    out.append(" *")
    out.append(" * This file is **generated** by `tools/gen_style_schema.py`; do not edit it")
    out.append(" * by hand. The backend owns the very same table")
    out.append(" * (`desktop/src-tauri/src/engine/template_settings.rs`), therefore the")
    out.append(" * region ids and the parameter ids of the two sides can never drift apart.")
    out.append(" *")
    out.append(" * ```ts")
    out.append(' * const schema = getStyleSchema("标准水印");')
    out.append(' * // schema.text  → [{ id: "left_top", label: "左上" }, …]')
    out.append(' * // schema.visual → [{ id: "background_color", label: "水印底色", type: "color", … }]')
    out.append(" * ```")
    out.append(" *")
    out.append(" * The values are stored inside `style_overrides.template_settings`:")
    out.append(" *")
    out.append(" * ```ts")
    out.append(" * interface TemplateSettingsValue {")
    out.append(" *   text?: Record<string, TextSetting>;")
    out.append(" *   visual?: Record<string, boolean | number | string>;")
    out.append(" * }")
    out.append(" * ```")
    out.append(" */")
    out.append("")
    out.append("/** The content source of a text region. */")
    out.append("export type TextContent =")
    out.append('  | "default"')
    out.append('  | "camera"')
    out.append('  | "date"')
    out.append('  | "gps"')
    out.append('  | "place"')
    out.append('  | "custom"')
    out.append('  | "hidden";')
    out.append("")
    out.append("/** The settings of a single text region. */")
    out.append("export type TextSetting = {")
    out.append("  /** The content source (`undefined` keeps the template default). */")
    out.append("  content?: TextContent;")
    out.append("  /** The bundled font file (`undefined` keeps the template default). */")
    out.append("  font?: string;")
    out.append("  /** The size in percent of the normal size (100 = unchanged). */")
    out.append("  size?: number;")
    out.append("  /** The colour as a hex string (`undefined` keeps the template default). */")
    out.append("  color?: string;")
    out.append("  /** The literal text of the `custom` content source. */")
    out.append("  value?: string;")
    out.append("  /** The text that is shown when the chosen source has no metadata. */")
    out.append("  fallback?: string;")
    out.append("};")
    out.append("")
    out.append("/** The settings of one template. */")
    out.append("export type TemplateSettingsValue = {")
    out.append("  /** The text settings, keyed by the region id. */")
    out.append("  text?: Record<string, TextSetting>;")
    out.append("  /** The visual settings, keyed by the parameter id. */")
    out.append("  visual?: Record<string, boolean | number | string>;")
    out.append("};")
    out.append("")
    out.append("/** A switch of the visual settings. */")
    out.append("export type BooleanVisualControl = {")
    out.append("  id: string;")
    out.append("  label: string;")
    out.append('  type: "boolean";')
    out.append("  default: boolean;")
    out.append("};")
    out.append("")
    out.append("/** A number of the visual settings. */")
    out.append("export type NumberVisualControl = {")
    out.append("  id: string;")
    out.append("  label: string;")
    out.append('  type: "number";')
    out.append("  default: number;")
    out.append("  min: number;")
    out.append("  max: number;")
    out.append("  step?: number;")
    out.append("};")
    out.append("")
    out.append("/** A colour of the visual settings. */")
    out.append("export type ColorVisualControl = {")
    out.append("  id: string;")
    out.append("  label: string;")
    out.append('  type: "color";')
    out.append("  default: string;")
    out.append("};")
    out.append("")
    out.append("/** An enumeration of the visual settings. */")
    out.append("export type EnumVisualControl = {")
    out.append("  id: string;")
    out.append("  label: string;")
    out.append('  type: "enum";')
    out.append("  default: string;")
    out.append("  options: readonly string[];")
    out.append("};")
    out.append("")
    out.append("/** A control of the visual settings. */")
    out.append("export type VisualControl =")
    out.append("  | BooleanVisualControl")
    out.append("  | NumberVisualControl")
    out.append("  | ColorVisualControl")
    out.append("  | EnumVisualControl;")
    out.append("")
    out.append("/** A text region of a template. */")
    out.append("export type TextRegionControl = {")
    out.append("  id: string;")
    out.append("  label: string;")
    out.append("};")
    out.append("")
    out.append("/** The schema of the per-style settings of one template. */")
    out.append("export type TemplateSettingsSchema = {")
    out.append("  /** The text regions of the template. */")
    out.append("  text: readonly TextRegionControl[];")
    out.append("  /** The visual parameters of the template. */")
    out.append("  visual: readonly VisualControl[];")
    out.append("};")
    out.append("")
    out.append("/** The bundled fonts the user can pick from. */")
    out.append("export const TEMPLATE_FONTS: readonly { file: string; label: string }[] = [")
    out.append('  { file: "", label: "模板默认" },')
    out.append('  { file: "AlibabaPuHuiTi-2-85-Bold.otf", label: "阿里巴巴普惠体 粗体" },')
    out.append('  { file: "AlibabaPuHuiTi-2-45-Light.otf", label: "阿里巴巴普惠体 细体" },')
    out.append('  { file: "Roboto-Bold.ttf", label: "Roboto Bold" },')
    out.append('  { file: "Roboto-Medium.ttf", label: "Roboto Medium" },')
    out.append('  { file: "Roboto-Regular.ttf", label: "Roboto Regular" },')
    out.append('  { file: "Roboto-Light.ttf", label: "Roboto Light" },')
    out.append("];")
    out.append("")
    out.append("/** The labels of the content sources. */")
    out.append("export const TEXT_CONTENT_LABELS: Record<TextContent, string> = {")
    out.append('  default: "模板原内容",')
    out.append('  camera: "相机参数",')
    out.append('  date: "拍摄日期",')
    out.append('  gps: "经纬度",')
    out.append('  place: "地点",')
    out.append('  custom: "自定义文字",')
    out.append('  hidden: "隐藏",')
    out.append("};")
    out.append("")
    out.append("// ===========================================================================")
    out.append("// The schema of every built-in template")
    out.append("// ===========================================================================")
    out.append("")
    out.append("/** The schema of every built-in template. */")
    out.append("export const TEMPLATE_STYLE_SCHEMAS: Record<string, TemplateSettingsSchema> = {")
    for name in TEMPLATE_ORDER:
        out.append(f"  {ts_literal(name)}: {{")
        out.append("    text: [")
        for region_id, label in TEXT[name]:
            out.append(f"      {{ id: {ts_literal(region_id)}, label: {ts_literal(label)} }},")
        out.append("    ],")
        out.append("    visual: [")
        for entry in VISUAL[name]:
            out.append("      {")
            out.append(f"        id: {ts_literal(entry['id'])},")
            out.append(f"        label: {ts_literal(entry['label'])},")
            out.append(f"        type: {ts_literal(entry['kind'])},")
            out.append(f"        default: {ts_literal(entry['default'])},")
            if entry["kind"] == NUMBER:
                out.append(f"        min: {ts_literal(entry['min'])},")
                out.append(f"        max: {ts_literal(entry['max'])},")
                if "step" in entry:
                    out.append(f"        step: {ts_literal(entry['step'])},")
            if entry["kind"] == ENUM:
                options = ", ".join(ts_literal(option) for option in entry["options"])
                out.append(f"        options: [{options}],")
            out.append("      },")
        out.append("    ],")
        out.append("  },")
    out.append("};")
    out.append("")
    out.append("/**")
    out.append(" * The schema of the per-style settings of a template.")
    out.append(" *")
    out.append(" * `undefined` is returned for a custom template — such a template has no")
    out.append(" * known regions, therefore the UI shows no fine settings.")
    out.append(" */")
    out.append("export function getStyleSchema(name: string): TemplateSettingsSchema | undefined {")
    out.append("  return TEMPLATE_STYLE_SCHEMAS[name];")
    out.append("}")
    out.append("")
    out.append("/** The names of all templates that support the per-style fine settings. */")
    out.append("export function styleTemplateNames(): string[] {")
    out.append("  return Object.keys(TEMPLATE_STYLE_SCHEMAS);")
    out.append("}")
    out.append("")
    return "\n".join(out)


# --------------------------------------------------------------------------
# The driver
# --------------------------------------------------------------------------

def replace_block(text: str, start_marker: str, end_marker: str, replacement: str) -> str:
    """Replaces the block that starts with `start_marker` and ends with `end_marker`.

    The replacement carries the terminator itself, therefore the block is
    replaced as a whole.
    """
    start = text.index(start_marker)
    end = text.index(end_marker, start)
    return text[:start] + replacement + text[end + len(end_marker):]


def main() -> int:
    check = "--check" in sys.argv

    rust = RUST_FILE.read_text()
    rust_new = replace_block(
        rust,
        "pub const VISUAL_PARAMS: &[(&str, &[VisualParam])] = &[",
        "\n];",
        render_rust_visual(),
    )
    rust_new = replace_block(
        rust_new,
        "pub const TEXT_REGIONS: &[(&str, &[TextRegion])] = &[",
        "\n];",
        render_rust_text(),
    )

    ts = TS_FILE.read_text()
    ts_new = (
        ts[: ts.index("/**\n * The per-style fine settings of the built-in templates.")]
        + render_ts()
    )

    if check:
        stale = []
        if rust_new != rust:
            stale.append(str(RUST_FILE.relative_to(ROOT)))
        if ts_new != ts:
            stale.append(str(TS_FILE.relative_to(ROOT)))
        if stale:
            print("out of date: " + ", ".join(stale), file=sys.stderr)
            return 1
        print("up to date")
        return 0

    RUST_FILE.write_text(rust_new)
    TS_FILE.write_text(ts_new)
    print("generated")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

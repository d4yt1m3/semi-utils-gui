/**
 * The per-style fine settings of the built-in templates.
 *
 * This file is **generated** by `tools/gen_style_schema.py`; do not edit it
 * by hand. The backend owns the very same table
 * (`desktop/src-tauri/src/engine/template_settings.rs`), therefore the
 * region ids and the parameter ids of the two sides can never drift apart.
 *
 * ```ts
 * const schema = getStyleSchema("标准水印");
 * // schema.text  → [{ id: "left_top", label: "左上" }, …]
 * // schema.visual → [{ id: "background_color", label: "水印底色", type: "color", … }]
 * ```
 *
 * The values are stored inside `style_overrides.template_settings`:
 *
 * ```ts
 * interface TemplateSettingsValue {
 *   text?: Record<string, TextSetting>;
 *   visual?: Record<string, boolean | number | string>;
 * }
 * ```
 */

/** The content source of a text region. */
export type TextContent =
  | "default"
  | "camera"
  | "date"
  | "gps"
  | "place"
  | "custom"
  | "hidden";

/** The settings of a single text region. */
export type TextSetting = {
  /** The content source (`undefined` keeps the template default). */
  content?: TextContent;
  /** The bundled font file (`undefined` keeps the template default). */
  font?: string;
  /** The size in percent of the normal size (100 = unchanged). */
  size?: number;
  /** The colour as a hex string (`undefined` keeps the template default). */
  color?: string;
  /** The literal text of the `custom` content source. */
  value?: string;
  /** The text that is shown when the chosen source has no metadata. */
  fallback?: string;
};

/** The settings of one template. */
export type TemplateSettingsValue = {
  /** The text settings, keyed by the region id. */
  text?: Record<string, TextSetting>;
  /** The visual settings, keyed by the parameter id. */
  visual?: Record<string, boolean | number | string>;
};

/** A switch of the visual settings. */
export type BooleanVisualControl = {
  id: string;
  label: string;
  type: "boolean";
  default: boolean;
};

/** A number of the visual settings. */
export type NumberVisualControl = {
  id: string;
  label: string;
  type: "number";
  default: number;
  min: number;
  max: number;
  step?: number;
};

/** A colour of the visual settings. */
export type ColorVisualControl = {
  id: string;
  label: string;
  type: "color";
  default: string;
};

/** An enumeration of the visual settings. */
export type EnumVisualControl = {
  id: string;
  label: string;
  type: "enum";
  default: string;
  options: readonly string[];
};

/** A control of the visual settings. */
export type VisualControl =
  | BooleanVisualControl
  | NumberVisualControl
  | ColorVisualControl
  | EnumVisualControl;

/** A text region of a template. */
export type TextRegionControl = {
  id: string;
  label: string;
};

/** The schema of the per-style settings of one template. */
export type TemplateSettingsSchema = {
  /** The text regions of the template. */
  text: readonly TextRegionControl[];
  /** The visual parameters of the template. */
  visual: readonly VisualControl[];
};

/** The bundled fonts the user can pick from. */
export const TEMPLATE_FONTS: readonly { file: string; label: string }[] = [
  { file: "", label: "模板默认" },
  { file: "AlibabaPuHuiTi-2-85-Bold.otf", label: "阿里巴巴普惠体 粗体" },
  { file: "AlibabaPuHuiTi-2-45-Light.otf", label: "阿里巴巴普惠体 细体" },
  { file: "Roboto-Bold.ttf", label: "Roboto Bold" },
  { file: "Roboto-Medium.ttf", label: "Roboto Medium" },
  { file: "Roboto-Regular.ttf", label: "Roboto Regular" },
  { file: "Roboto-Light.ttf", label: "Roboto Light" },
];

/** The labels of the content sources. */
export const TEXT_CONTENT_LABELS: Record<TextContent, string> = {
  default: "模板原内容",
  camera: "相机参数",
  date: "拍摄日期",
  gps: "经纬度",
  place: "地点",
  custom: "自定义文字",
  hidden: "隐藏",
};

// ===========================================================================
// The schema of every built-in template
// ===========================================================================

/** The schema of every built-in template. */
export const TEMPLATE_STYLE_SCHEMAS: Record<string, TemplateSettingsSchema> = {
  "标准水印": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "delimiter_color",
        label: "分隔线颜色",
        type: "color",
        default: "#D8D8D6",
      },
      {
        id: "show_logo",
        label: "显示品牌 Logo",
        type: "boolean",
        default: true,
      },
    ],
  },
  "标准水印2": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "rounded_corner",
        label: "圆角",
        type: "boolean",
        default: true,
      },
      {
        id: "corner_radius_vh",
        label: "圆角半径 (% 高)",
        type: "number",
        default: 1.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "shadow_radius",
        label: "阴影半径 (px)",
        type: "number",
        default: 100.0,
        min: 0.0,
        max: 400.0,
        step: 1.0,
      },
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "show_logo",
        label: "显示品牌 Logo",
        type: "boolean",
        default: true,
      },
    ],
  },
  "小红书3比4画幅": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "delimiter_color",
        label: "分隔线颜色",
        type: "color",
        default: "#D8D8D6",
      },
      {
        id: "show_logo",
        label: "显示品牌 Logo",
        type: "boolean",
        default: true,
      },
      {
        id: "canvas_backdrop",
        label: "画幅底色",
        type: "color",
        default: "#F6F6F4",
      },
      {
        id: "canvas_shadow",
        label: "画幅阴影",
        type: "boolean",
        default: true,
      },
      {
        id: "canvas_corner_radius_vh",
        label: "画幅圆角 (% 高)",
        type: "number",
        default: 1.2,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
    ],
  },
  "色卡画廊": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#F6F6F4",
      },
      {
        id: "delimiter_color",
        label: "分隔线颜色",
        type: "color",
        default: "#D4D4D0",
      },
      {
        id: "show_logo",
        label: "显示品牌 Logo",
        type: "boolean",
        default: true,
      },
      {
        id: "palette_shape",
        label: "色卡形状",
        type: "enum",
        default: "pill",
        options: ["pill", "circle", "bar"],
      },
      {
        id: "palette_background",
        label: "色卡底色",
        type: "color",
        default: "#F6F6F4",
      },
    ],
  },
  "美术馆卡纸": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#F7F6F2",
      },
      {
        id: "show_logo",
        label: "显示品牌 Logo",
        type: "boolean",
        default: true,
      },
      {
        id: "logo_height_vh",
        label: "Logo 高度 (% 高)",
        type: "number",
        default: 2.0,
        min: 0.5,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "frame_color",
        label: "卡纸颜色",
        type: "color",
        default: "#FFFFFF",
      },
    ],
  },
  "暗黑徕卡极简": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#111111",
      },
      {
        id: "delimiter_color",
        label: "分隔线颜色",
        type: "color",
        default: "#2E2E30",
      },
      {
        id: "frame_color",
        label: "外框颜色",
        type: "color",
        default: "#111111",
      },
    ],
  },
  "拍立得": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#FBFBF8",
      },
      {
        id: "frame_color",
        label: "相纸颜色",
        type: "color",
        default: "#E4E2DC",
      },
    ],
  },
  "哈苏中画幅1比1": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "canvas_backdrop",
        label: "画幅底色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "show_shadow",
        label: "画幅阴影",
        type: "boolean",
        default: true,
      },
      {
        id: "canvas_padding_vh",
        label: "画幅留白 (% 高)",
        type: "number",
        default: 8.0,
        min: 0.0,
        max: 30.0,
        step: 0.1,
      },
    ],
  },
  "logo居中": {
    text: [
      { id: "left_top", label: "左上" },
      { id: "left_bottom", label: "左下" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "background_color",
        label: "水印底色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "show_logo",
        label: "显示品牌 Logo",
        type: "boolean",
        default: true,
      },
      {
        id: "logo_height_vh",
        label: "Logo 高度 (% 高)",
        type: "number",
        default: 2.0,
        min: 0.5,
        max: 10.0,
        step: 0.1,
      },
    ],
  },
  "135胶片底片": {
    text: [
      { id: "top_left", label: "左上" },
      { id: "top_right", label: "右上" },
      { id: "bottom_left", label: "左下" },
      { id: "bottom_right", label: "右下" },
    ],
    visual: [
      {
        id: "film_color",
        label: "胶片颜色",
        type: "color",
        default: "#141413",
      },
      {
        id: "show_sprockets",
        label: "显示齿孔",
        type: "boolean",
        default: true,
      },
      {
        id: "hole_color",
        label: "齿孔颜色",
        type: "color",
        default: "#F4F3EE",
      },
      {
        id: "text_color",
        label: "字样颜色",
        type: "color",
        default: "#E6A84C",
      },
      {
        id: "strip_ratio",
        label: "胶片边比例",
        type: "number",
        default: 0.125,
        min: 0.06,
        max: 0.25,
        step: 0.005,
      },
    ],
  },
  "磨砂玻璃浮卡": {
    text: [
      { id: "title", label: "标题" },
      { id: "subtitle", label: "副标题" },
      { id: "right_top", label: "右上" },
      { id: "right_bottom", label: "右下" },
    ],
    visual: [
      {
        id: "tint_opacity",
        label: "玻璃底色不透明度 (%)",
        type: "number",
        default: 46.0,
        min: 0.0,
        max: 100.0,
        step: 1.0,
      },
      {
        id: "tint_color",
        label: "玻璃底色",
        type: "color",
        default: "#12141A76",
      },
      {
        id: "border_color",
        label: "描边颜色",
        type: "color",
        default: "#FFFFFF60",
      },
      {
        id: "text_color",
        label: "标题颜色",
        type: "color",
        default: "#FFFFFFF8",
      },
      {
        id: "muted_color",
        label: "副标题颜色",
        type: "color",
        default: "#E4E8F0C6",
      },
      {
        id: "blur_radius",
        label: "背景模糊半径",
        type: "number",
        default: 36.0,
        min: 4.0,
        max: 120.0,
        step: 1.0,
      },
      {
        id: "margin_vh",
        label: "边距 (% 高)",
        type: "number",
        default: 3.6,
        min: 1.0,
        max: 12.0,
        step: 0.1,
      },
      {
        id: "card_height_vh",
        label: "卡片高度 (% 高)",
        type: "number",
        default: 10.5,
        min: 6.0,
        max: 22.0,
        step: 0.1,
      },
      {
        id: "corner_radius_vh",
        label: "圆角半径 (% 高)",
        type: "number",
        default: 2.2,
        min: 0.4,
        max: 8.0,
        step: 0.1,
      },
    ],
  },
  "右下角参数": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#FFFFFF",
      },
    ],
  },
  "暗房黑边留白": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#3A3936",
      },
      {
        id: "frame_color",
        label: "外框颜色",
        type: "color",
        default: "#141413",
      },
    ],
  },
  "电影宽银幕": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#E6E4DE",
      },
      {
        id: "frame_color",
        label: "黑边颜色",
        type: "color",
        default: "#0C0C0C",
      },
    ],
  },
  "背景模糊": {
    text: [
      { id: "title", label: "机型" },
      { id: "caption", label: "参数" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "corner_radius_vh",
        label: "圆角半径 (% 高)",
        type: "number",
        default: 2.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "shadow_radius_vh",
        label: "阴影半径 (% 高)",
        type: "number",
        default: 1.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "blur_radius_vh",
        label: "背景模糊半径 (% 高)",
        type: "number",
        default: 3.0,
        min: 0.0,
        max: 15.0,
        step: 0.1,
      },
    ],
  },
  "智能背景模糊": {
    text: [
      { id: "title", label: "机型" },
      { id: "caption", label: "参数" },
    ],
    visual: [
      {
        id: "blur_brand",
        label: "相机风格",
        type: "enum",
        default: "auto",
        options: ["auto", "generic", "nikon", "sony", "fujifilm"],
      },
      {
        id: "corner_radius_vh",
        label: "圆角半径 (% 高)",
        type: "number",
        default: 2.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "shadow_radius_vh",
        label: "阴影半径 (% 高)",
        type: "number",
        default: 1.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "blur_radius_vh",
        label: "背景模糊半径 (% 高)",
        type: "number",
        default: 3.0,
        min: 0.0,
        max: 15.0,
        step: 0.1,
      },
    ],
  },
  "尼康专用背景模糊": {
    text: [
      { id: "title", label: "机型" },
      { id: "caption", label: "参数" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "corner_radius_vh",
        label: "圆角半径 (% 高)",
        type: "number",
        default: 2.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "shadow_radius_vh",
        label: "阴影半径 (% 高)",
        type: "number",
        default: 1.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "blur_radius_vh",
        label: "背景模糊半径 (% 高)",
        type: "number",
        default: 3.0,
        min: 0.0,
        max: 15.0,
        step: 0.1,
      },
    ],
  },
  "索尼专用背景模糊": {
    text: [
      { id: "title", label: "机型" },
      { id: "caption", label: "参数" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "corner_radius_vh",
        label: "圆角半径 (% 高)",
        type: "number",
        default: 2.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "shadow_radius_vh",
        label: "阴影半径 (% 高)",
        type: "number",
        default: 1.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "blur_radius_vh",
        label: "背景模糊半径 (% 高)",
        type: "number",
        default: 3.0,
        min: 0.0,
        max: 15.0,
        step: 0.1,
      },
    ],
  },
  "富士专用背景模糊": {
    text: [
      { id: "title", label: "机型" },
      { id: "caption", label: "参数" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#FFFFFF",
      },
      {
        id: "corner_radius_vh",
        label: "圆角半径 (% 高)",
        type: "number",
        default: 2.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "shadow_radius_vh",
        label: "阴影半径 (% 高)",
        type: "number",
        default: 1.0,
        min: 0.0,
        max: 10.0,
        step: 0.1,
      },
      {
        id: "blur_radius_vh",
        label: "背景模糊半径 (% 高)",
        type: "number",
        default: 3.0,
        min: 0.0,
        max: 15.0,
        step: 0.1,
      },
    ],
  },
  "文件夹名+右下角参数": {
    text: [
      { id: "folder", label: "文件夹名" },
      { id: "timestamp", label: "时间" },
    ],
    visual: [
      {
        id: "text_color",
        label: "文字颜色",
        type: "color",
        default: "#E88D34",
      },
    ],
  },
  "65比24全景留边": {
    text: [
    ],
    visual: [
      {
        id: "canvas_backdrop",
        label: "画幅底色",
        type: "color",
        default: "#171717",
      },
      {
        id: "canvas_padding_vh",
        label: "留白 (% 画幅高)",
        type: "number",
        default: 4.0,
        min: 0.0,
        max: 20.0,
        step: 0.5,
      },
    ],
  },
  "橙色日期压印": {
    text: [
      { id: "date", label: "日期压印" },
    ],
    visual: [
      {
        id: "date_inset",
        label: "边距 (% 高)",
        type: "number",
        default: 4.0,
        min: 0.0,
        max: 15.0,
        step: 0.5,
      },
    ],
  },
  "杂志边栏": {
    text: [
      { id: "title", label: "标题" },
      { id: "subtitle", label: "小字" },
    ],
    visual: [
      {
        id: "sidebar_width",
        label: "栏宽 (% 原图宽)",
        type: "number",
        default: 32.0,
        min: 15.0,
        max: 55.0,
        step: 1.0,
      },
      {
        id: "sidebar_color",
        label: "栏底色",
        type: "color",
        default: "#F7F2E9",
      },
    ],
  },
  "柯达Portra胶片条": {
    text: [
      { id: "top_left", label: "左上" },
      { id: "top_right", label: "右上" },
      { id: "bottom_left", label: "左下" },
      { id: "bottom_right", label: "右下" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "外框颜色",
        type: "color",
        default: "#F2EDE4",
      },
      {
        id: "film_color",
        label: "胶片颜色",
        type: "color",
        default: "#2A1F16",
      },
      {
        id: "hole_color",
        label: "齿孔颜色",
        type: "color",
        default: "#F4F3EE",
      },
      {
        id: "text_color",
        label: "印字颜色",
        type: "color",
        default: "#E8A848",
      },
      {
        id: "strip_ratio",
        label: "胶片边比例",
        type: "number",
        default: 0.16,
        min: 0.06,
        max: 0.25,
        step: 0.005,
      },
    ],
  },
  "依尔福黑白暗房": {
    text: [
      { id: "caption", label: "感光度" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "暗房底色",
        type: "color",
        default: "#0E0E10",
      },
      {
        id: "text_color",
        label: "片名颜色",
        type: "color",
        default: "#FFFFFF",
      },
    ],
  },
  "120中画幅6×6方片": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "canvas_backdrop",
        label: "画幅底色",
        type: "color",
        default: "#252420",
      },
      {
        id: "canvas_padding_vh",
        label: "画幅留白 (%)",
        type: "number",
        default: 11.0,
        min: 5.0,
        max: 30.0,
        step: 0.5,
      },
      {
        id: "text_color",
        label: "参数颜色",
        type: "color",
        default: "#DBCEB7",
      },
    ],
  },
  "博物馆超大留白": {
    text: [
      { id: "caption", label: "馆藏标签" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "卡纸颜色",
        type: "color",
        default: "#FAFAF8",
      },
      {
        id: "text_color",
        label: "馆藏标签颜色",
        type: "color",
        default: "#2E2A24",
      },
    ],
  },
  "联系印样网格": {
    text: [
      { id: "frame_1", label: "帧号 1" },
      { id: "frame_2", label: "帧号 2" },
      { id: "frame_3", label: "帧号 3" },
      { id: "frame_4", label: "帧号 4" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "印样底色",
        type: "color",
        default: "#111111",
      },
      {
        id: "text_color",
        label: "帧号颜色",
        type: "color",
        default: "#FFFFFF",
      },
    ],
  },
  "极简黑白线框": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "细线颜色",
        type: "color",
        default: "#D0D0CC",
      },
      {
        id: "text_color",
        label: "参数颜色",
        type: "color",
        default: "#5F5F5F",
      },
    ],
  },
  "暖色大地系": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "留白底色",
        type: "color",
        default: "#F2ECE2",
      },
      {
        id: "text_color",
        label: "题注颜色",
        type: "color",
        default: "#1A1A1A",
      },
    ],
  },
  "赛博霓虹": {
    text: [
      { id: "title", label: "标题" },
      { id: "caption", label: "感光度" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "霓虹描边颜色",
        type: "color",
        default: "#00FFF0",
      },
      {
        id: "text_color",
        label: "标题霓虹色",
        type: "color",
        default: "#00FFF0",
      },
    ],
  },
  "小红书竖版3比4封面": {
    text: [
      { id: "title", label: "封面标题" },
      { id: "caption", label: "账号署名" },
    ],
    visual: [
      {
        id: "canvas_backdrop",
        label: "封面底色",
        type: "color",
        default: "#E9E4DF",
      },
      {
        id: "canvas_padding_vh",
        label: "封面留白 (%)",
        type: "number",
        default: 0.0,
        min: 0.0,
        max: 12.0,
        step: 0.5,
      },
      {
        id: "text_color",
        label: "标题颜色",
        type: "color",
        default: "#FFFFFF",
      },
    ],
  },
  "宝丽来撕边": {
    text: [
      { id: "date", label: "日期" },
    ],
    visual: [
      {
        id: "frame_color",
        label: "相纸颜色",
        type: "color",
        default: "#FBFAF6",
      },
      {
        id: "text_color",
        label: "日期颜色",
        type: "color",
        default: "#344A67",
      },
    ],
  },
  "相机机身合成": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "camera_model",
        label: "相机机身",
        type: "enum",
        default: "auto",
        options: ["auto", "Canon EOS 5D Mark IV", "Canon EOS R5 Mark II", "FUJIFILM X-T3", "Hasselblad CFV 100C", "Hasselblad X2D 100C", "Hasselblad X2D II 100C", "LEGO Camera", "Leica D-LUX 8", "Leica Q2", "Leica Q3", "Leica SL2", "Leica SL3", "Nikon D850", "Nikon Z 30", "Nikon Z 5", "Nikon Z 5 II", "Nikon Z 5 II C", "Nikon Z 50 II", "Nikon Z 6", "Nikon Z 6 II", "Nikon Z 6 III", "Nikon Z 7", "Nikon Z 7 II", "Nikon Z 8", "Nikon Z 9", "Nikon Z fc", "Nikon Zf", "Nikon ZR", "Panasonic S1 II", "Panasonic S1R II", "Panasonic S9", "Ricoh GR II", "Ricoh GR III", "Ricoh GR III HDF", "Ricoh GR IIIx", "Ricoh GR IV", "Sony A1 II", "Sony A6400", "Sony A6700", "Sony A7 III", "Sony A7 IV", "Sony A7 V", "Sony A7C II", "Sony A7R III", "Sony A7R IV", "Sony A7R V", "Sony RX1R II", "Sony RX1R III", "Sony ZV-E10"],
      },
      {
        id: "camera_background",
        label: "卡片底色",
        type: "color",
        default: "#F4F2ED",
      },
      {
        id: "photo_fit",
        label: "照片填充",
        type: "enum",
        default: "cover",
        options: ["cover", "contain"],
      },
      {
        id: "body_padding",
        label: "机身留白 (%)",
        type: "number",
        default: 6.0,
        min: 0.0,
        max: 20.0,
        step: 0.5,
      },
      {
        id: "caption_color",
        label: "说明颜色",
        type: "color",
        default: "#8A8580",
      },
    ],
  },
  "相机机身合成-横版": {
    text: [
      { id: "caption", label: "说明" },
    ],
    visual: [
      {
        id: "camera_model",
        label: "相机机身",
        type: "enum",
        default: "auto",
        options: ["auto", "Canon EOS 5D Mark IV", "Canon EOS R5 Mark II", "FUJIFILM X-T3", "Hasselblad CFV 100C", "Hasselblad X2D 100C", "Hasselblad X2D II 100C", "LEGO Camera", "Leica D-LUX 8", "Leica Q2", "Leica Q3", "Leica SL2", "Leica SL3", "Nikon D850", "Nikon Z 30", "Nikon Z 5", "Nikon Z 5 II", "Nikon Z 5 II C", "Nikon Z 50 II", "Nikon Z 6", "Nikon Z 6 II", "Nikon Z 6 III", "Nikon Z 7", "Nikon Z 7 II", "Nikon Z 8", "Nikon Z 9", "Nikon Z fc", "Nikon Zf", "Nikon ZR", "Panasonic S1 II", "Panasonic S1R II", "Panasonic S9", "Ricoh GR II", "Ricoh GR III", "Ricoh GR III HDF", "Ricoh GR IIIx", "Ricoh GR IV", "Sony A1 II", "Sony A6400", "Sony A6700", "Sony A7 III", "Sony A7 IV", "Sony A7 V", "Sony A7C II", "Sony A7R III", "Sony A7R IV", "Sony A7R V", "Sony RX1R II", "Sony RX1R III", "Sony ZV-E10"],
      },
      {
        id: "camera_background",
        label: "卡片底色",
        type: "color",
        default: "#F4F2ED",
      },
      {
        id: "photo_fit",
        label: "照片填充",
        type: "enum",
        default: "cover",
        options: ["cover", "contain"],
      },
      {
        id: "body_padding",
        label: "机身留白 (%)",
        type: "number",
        default: 5.0,
        min: 0.0,
        max: 20.0,
        step: 0.5,
      },
      {
        id: "caption_color",
        label: "说明颜色",
        type: "color",
        default: "#8A8580",
      },
    ],
  },
};

/**
 * The schema of the per-style settings of a template.
 *
 * `undefined` is returned for a custom template — such a template has no
 * known regions, therefore the UI shows no fine settings.
 */
export function getStyleSchema(name: string): TemplateSettingsSchema | undefined {
  return TEMPLATE_STYLE_SCHEMAS[name];
}

/** The names of all templates that support the per-style fine settings. */
export function styleTemplateNames(): string[] {
  return Object.keys(TEMPLATE_STYLE_SCHEMAS);
}

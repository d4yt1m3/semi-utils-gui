import type { TemplateSettingsValue } from "@/lib/style-schema";

/**
 * Types mirroring the Rust backend (`desktop/src-tauri`) 1:1.
 *
 * Do not rename fields: Tauri serialises the structs with
 * `#[serde(rename_all = "snake_case")]`, therefore every field on the wire is
 * snake_case — including the *arguments* of the commands.
 */

/** Payload returned by `get_config`. */
export interface AppConfigResponse {
  input_folder: string;
  output_folder: string;
  override_existed: boolean;
  quality: number;
  subsampling: number;
  supported_file_suffixes: string;
  template_name: string;
  template: string;
  templates: string[];
  app_version: string;
}

/** Payload accepted by `save_config`. */
export interface SaveConfigPayload {
  input_folder: string;
  output_folder: string;
  override_existed: boolean;
  quality: number;
  /** Optional — the backend keeps the stored value when omitted. */
  subsampling?: number;
  template_name: string;
  template: string;
}

/** A single photo returned by `expand_import_paths`. */
export interface PhotoEntry {
  path: string;
  name: string;
  dir: string;
  size: number;
  mtime: number;
}

/** Deterministic 5-color OKLab palette extracted from a photo. */
export interface PhotoPalette {
  colors: string[];
  adaptive_bg: string;
  suggested_fg: string;
  suggested_muted: string;
}

/** Manual EXIF overrides (ideal for film scans or stripped photos). */
export interface ExifOverrides {
  CameraModelName?: string;
  LensModel?: string;
  FocalLengthIn35mmFormat?: string;
  FNumber?: string;
  ShutterSpeed?: string;
  ISO?: string;
  DateTimeOriginal?: string;
}

export type AspectRatioPreset = "original" | "3:4" | "4:5" | "1:1" | "16:9";
export type BackdropMode = "solid" | "adaptive" | "blur";

/** The anchor of a signature on the photo. */
export type SignatureAnchor =
  | "top_left"
  | "top_center"
  | "top_right"
  | "middle_left"
  | "center"
  | "middle_right"
  | "bottom_left"
  | "bottom_center"
  | "bottom_right";

/** How the width of a signature is expressed. */
export type SignatureSizeMode = "percent" | "absolute";

/**
 * The description of a PNG signature.
 *
 * Mirrors `engine::signature::SignatureSpec` of the Rust backend — do not
 * rename the fields, they are serialised with `rename_all = "snake_case"`.
 */
export interface SignatureSpec {
  /** The identifier of the signature (the file name without the extension). */
  id: string;
  /** The display name of the signature. */
  name: string;
  /** The file name of the PNG inside the signature folder. */
  png: string;
  /** The anchor of the signature. */
  anchor: SignatureAnchor;
  /** The mode of `width`. */
  size_mode: SignatureSizeMode;
  /** The width of the signature (percent of the photo width or pixels). */
  width: number;
  /** The opacity of the signature (`0.0` – `1.0`). */
  opacity: number;
  /** The margin in percent of the photo width (horizontal). */
  margin_x: number;
  /** The margin in percent of the photo height (vertical). */
  margin_y: number;
  /** A free-form offset in percent of the photo width (added on top of the anchor). */
  offset_x: number;
  /** A free-form offset in percent of the photo height (added on top of the anchor). */
  offset_y: number;
  /** `true` when the signature was shipped with the application. */
  builtin: boolean;
}

/** Payload returned by `verify_signature`. */
export interface SignatureVerifyResponse {
  /** The identifier of the signature. */
  id: string;
  /** `true` when the PNG exists and can be decoded. */
  ok: boolean;
  /** The width of the PNG in pixels (`0` when it could not be read). */
  width: number;
  /** The height of the PNG in pixels (`0` when it could not be read). */
  height: number;
  /** The reason the signature is not usable (empty when it is). */
  error: string;
}

/** Payload returned by `list_signatures`. */
export interface SignatureListResponse {
  signatures: SignatureSpec[];
  /** The absolute path of the signature folder. */
  signatures_dir: string;
  /** The identifiers of the built-in signatures. */
  builtin_ids: string[];
}

/** Payload accepted by `import_signature_png`. */
export interface ImportSignaturePayload {
  /** The absolute path of the PNG that should be imported. */
  path: string;
  /** The identifier of the new signature (defaults to the file name). */
  id?: string;
  /** The display name of the new signature. */
  name?: string;
}

/**
 * Visual tweaks that can be applied on top of a template.
 *
 * The very same object is sent to `render_watermark_preview` and to
 * `start_process`, so what the user sees in the canvas is what gets exported.
 */
export interface StyleOverrides {
  /** Per-style fine settings of the built-in templates (样式设置). */
  template_settings?: TemplateSettingsValue;
  /** Rounds the corners of the watermark block. */
  enable_rounded_corner?: boolean;
  /** Corner radius of the watermark block, in percent of the image height. */
  rounded_radius_vh?: number;
  /** Adds a drop shadow below the watermark block. */
  enable_shadow?: boolean;
  /** Blurs the background behind the watermark block. */
  enable_blur_bg?: boolean;
  /** Replaces the default EXIF caption with a custom text. */
  custom_text?: string;
  /** Non-cropping target canvas aspect ratio (e.g. "3:4", "4:5", "1:1"). */
  aspect_ratio?: AspectRatioPreset;
  /** Canvas backdrop mode when `aspect_ratio` is active. */
  backdrop_mode?: BackdropMode;
  /** Locked 5-color hex palette shared across a batch (整组锁色). */
  locked_palette?: string[];
  /** Manual EXIF field overrides applied before template rendering. */
  exif_overrides?: ExifOverrides;
  /** The PNG signature that is stamped onto the photo. */
  signature?: SignatureSpec;
  /** Preview side for the postcard, supplied only to the preview request. */
  postcard_preview_side?: "front" | "back";
}

/** Result of `preview_image`, `get_thumbnail` and `render_watermark_preview`. */
export interface PreviewImageResponse {
  resolved_path: string;
  is_converted: boolean;
}

/** Payload accepted by `render_watermark_preview`. */
export interface RenderPreviewPayload {
  path: string;
  template_name?: string;
  template_content?: string;
  style_overrides?: StyleOverrides;
  /** Longest edge of the generated preview, in pixels. */
  max_size?: number;
}

/** Payload accepted by `start_process`. */
export interface StartProcessPayload {
  files: string[];
  input_folder: string;
  output_folder: string;
  template_name: string;
  override_existed: boolean;
  quality: number;
  subsampling: number;
  style_overrides?: StyleOverrides;
  per_photo_overrides?: Record<string, StyleOverrides>;
}

export type ProcessEventType = "start" | "progress" | "complete" | "error";
export type ProcessEventStatus = "success" | "skipped" | "failure";

/** Payload of the `process:event` Tauri event. */
export interface ProcessEvent {
  id: string;
  type: ProcessEventType;
  total?: number;
  processed?: number;
  success?: number;
  skipped?: number;
  failure?: number;
  percent?: number;
  current?: string;
  status?: ProcessEventStatus;
  output_path?: string | null;
  error?: string | null;
  cancelled?: boolean;
}

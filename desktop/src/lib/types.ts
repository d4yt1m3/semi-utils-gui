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

/**
 * Visual tweaks that can be applied on top of a template.
 *
 * The very same object is sent to `render_watermark_preview` and to
 * `start_process`, so what the user sees in the canvas is what gets exported.
 */
export interface StyleOverrides {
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
  output_path?: string;
  error?: string | null;
  cancelled?: boolean;
}

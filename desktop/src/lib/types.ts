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
  /** `true` when the GPU acceleration is switched on. */
  use_gpu: boolean;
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
  /** Optional — enables or disables the GPU acceleration. */
  use_gpu?: boolean;
}

/** The description of the GPU the application runs on. */
export interface GpuInfo {
  /** `true` when a usable adapter was found. */
  available: boolean;
  /** The name of the adapter (`Apple M2 Pro`, `NVIDIA RTX 4090`, …). */
  adapter_name: string;
  /** The graphics API of the adapter (`Metal`, `Vulkan`, `Dx12`, …). */
  backend: string;
  /** The size of the biggest buffer the adapter accepts (in megabytes). */
  max_buffer_mb: number;
}

/** A single photo returned by `expand_import_paths`. */
export interface PhotoEntry {
  path: string;
  name: string;
  dir: string;
  size: number;
  mtime: number;
}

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

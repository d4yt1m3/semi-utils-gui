/**
 * Types mirroring the Rust backend (`desktop/src-tauri`) 1:1.
 * Do not rename fields: Tauri serialises snake_case on the wire.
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
  template_name: string;
  template: string;
}

/** A node of the recursive file tree returned by `scan_file_trees`. */
export interface FileTreeNode {
  label: string;
  value: string;
  is_file: boolean;
  children?: FileTreeNode[];
}

/** Response of `scan_file_trees`. */
export interface FileTreesResponse {
  input_files: FileTreeNode[];
  output_files: FileTreeNode[];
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
}

/** Result of `preview_image`. */
export interface PreviewImageResponse {
  resolved_path: string;
  is_converted: boolean;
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

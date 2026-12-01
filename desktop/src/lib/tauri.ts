import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AppConfigResponse,
  FileTreesResponse,
  PreviewImageResponse,
  ProcessEvent,
  SaveConfigPayload,
  StartProcessPayload,
} from "./types";

/**
 * Detects whether we are running inside a Tauri webview.
 *
 * Every backend call goes through the helpers below so that opening the
 * production bundle in a plain browser degrades gracefully instead of
 * white-screening the app.
 */
export function isTauriRuntime(): boolean {
  if (typeof window === "undefined") return false;
  return "__TAURI_INTERNALS__" in window || "__TAURI__" in window;
}

/** Thrown when a backend command is unavailable (browser preview mode). */
export class TauriUnavailableError extends Error {
  constructor(command: string) {
    super(`Tauri command "${command}" is unavailable outside the desktop runtime.`);
    this.name = "TauriUnavailableError";
  }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauriRuntime()) {
    throw new TauriUnavailableError(command);
  }
  return invoke<T>(command, args);
}

/* ------------------------------------------------------------------ */
/* Commands                                                            */
/* ------------------------------------------------------------------ */

export const getConfig = () => call<AppConfigResponse>("get_config");

export const saveConfig = (payload: SaveConfigPayload) =>
  call<void>("save_config", { payload });

export const listTemplates = () => call<string[]>("list_templates");

export const getTemplate = (templateName: string) =>
  call<string>("get_template", { template_name: templateName });

export const createTemplate = (templateName: string, content: string) =>
  call<void>("create_template", { template_name: templateName, content });

export const deleteTemplate = (templateName: string) =>
  call<void>("delete_template", { template_name: templateName });

export const scanFileTrees = (
  inputFolder: string,
  outputFolder: string,
  suffixes: string,
) => {
  const suffixList = suffixes
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  return call<FileTreesResponse>("scan_file_trees", {
    input_folder: inputFolder,
    output_folder: outputFolder,
    suffixes: suffixList.length > 0 ? suffixList : null,
  });
};

export const pickFolder = (defaultPath?: string) =>
  call<string | null>("pick_folder", { default_path: defaultPath || null });

export const revealInFileManager = (path: string) =>
  call<void>("reveal_in_file_manager", { path });

export const previewImage = (path: string) =>
  call<PreviewImageResponse>("preview_image", { path });

export const getImageExif = (path: string) =>
  call<Record<string, string>>("get_image_exif", { path });

export const startProcess = (payload: StartProcessPayload) =>
  call<string>("start_process", { payload });

export const cancelProcess = (batchId: string) =>
  call<void>("cancel_process", { batch_id: batchId || null });

/* ------------------------------------------------------------------ */
/* Events                                                              */
/* ------------------------------------------------------------------ */

export const onProcessEvent = (
  handler: (event: ProcessEvent) => void,
): Promise<UnlistenFn> => {
  if (!isTauriRuntime()) {
    return Promise.resolve(() => undefined);
  }
  return listen<ProcessEvent>("process:event", (event) => {
    handler(event.payload);
  });
};

/* ------------------------------------------------------------------ */
/* Assets                                                              */
/* ------------------------------------------------------------------ */

/**
 * Converts an absolute filesystem path into a URL the webview can load.
 * Outside Tauri this returns an empty string, which renders as a broken
 * image; callers guard with {@link isTauriRuntime} first.
 */
export function toAssetUrl(path: string, cacheBust?: number): string {
  if (!path) return "";
  if (!isTauriRuntime()) return "";
  const url = convertFileSrc(path);
  if (!cacheBust) return url;
  return `${url}?t=${cacheBust}`;
}

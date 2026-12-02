import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type {
  AppConfigResponse,
  ImportSignaturePayload,
  PhotoEntry,
  PhotoPalette,
  PreviewImageResponse,
  ProcessEvent,
  RenderPreviewPayload,
  SaveConfigPayload,
  SignatureListResponse,
  SignatureSpec,
  SignatureVerifyResponse,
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

export interface SystemFont {
  id: string;
  label: string;
}

export const listSystemFonts = () => call<SystemFont[]>("list_system_fonts");

/** Reads the persisted configuration of the application. */
export const getConfig = () => call<AppConfigResponse>("get_config");

/** Persists the configuration (and the selected template) to `config.ini`. */
export const saveConfig = (payload: SaveConfigPayload) =>
  call<void>("save_config", { payload });

/** Lists the names of every available template. */
export const listTemplates = () => call<string[]>("list_templates");

/** Returns the raw JSON content of a template. */
export const getTemplate = (templateName: string) =>
  call<string>("get_template", { template_name: templateName });

/** Creates a new template (fails when it already exists). */
export const createTemplate = (templateName: string, content: string) =>
  call<void>("create_template", { template_name: templateName, content });

/** Deletes a template (the last remaining template can not be deleted). */
export const deleteTemplate = (templateName: string) =>
  call<void>("delete_template", { template_name: templateName });

/** Opens the native folder picker and returns the selected folder. */
export const pickFolder = (defaultPath?: string) =>
  call<string | null>("pick_folder", { default_path: defaultPath ?? "" });

/** Opens the native file picker and returns the selected files. */
export const pickFiles = (defaultPath?: string) =>
  call<string[]>("pick_files", { default_path: defaultPath ?? "" });

/**
 * Expands dropped / picked paths into a flat list of photos.
 *
 * Folders are walked recursively, files are filtered by their suffix.
 */
export const expandImportPaths = (paths: string[], suffixes: string[]) =>
  call<PhotoEntry[]>("expand_import_paths", { paths, suffixes });

/** Reveals a file or a folder in the file manager of the operating system. */
export const revealInFileManager = (path: string) =>
  call<void>("reveal_in_file_manager", { path });

/** Resolves the path of an image that the webview is able to display. */
export const previewImage = (path: string) =>
  call<PreviewImageResponse>("preview_image", { path });

/** Renders the live watermarked preview of a photo. */
export const renderWatermarkPreview = (payload: RenderPreviewPayload) =>
  call<PreviewImageResponse>("render_watermark_preview", { payload });

export interface PostcardEmblem {
  id: string;
  name: string;
}

export const listPostcardEmblems = () => call<PostcardEmblem[]>("list_postcard_emblems");
export const pickPostcardEmblem = () => call<PostcardEmblem | null>("pick_postcard_emblem");

/** Returns the EXIF data of an image. */
export const getImageExif = (path: string) =>
  call<Record<string, string>>("get_image_exif", { path });

/** Extracts the deterministic 5-color OKLab palette of an image. */
export const analyzePhotoPalette = (path: string) =>
  call<PhotoPalette>("analyze_photo_palette", { path });

/** Returns a small thumbnail of an image for the filmstrip. */
export const getThumbnail = (path: string) =>
  call<PreviewImageResponse>("get_thumbnail", { path });

/* ------------------------------------------------------------------ */
/* Signatures                                                          */
/* ------------------------------------------------------------------ */

/** Lists every signature of the signature folder. */
export const listSignatures = () =>
  call<SignatureListResponse>("list_signatures");

/** Returns the spec of a signature. */
export const getSignature = (signatureId: string) =>
  call<SignatureSpec>("get_signature", { signature_id: signatureId });

/** Saves the spec of a signature. */
export const saveSignature = (signatureId: string, spec: SignatureSpec) =>
  call<SignatureSpec>("save_signature", { signature_id: signatureId, spec });

/** Deletes a signature (the sidecar and the PNG). */
export const deleteSignature = (signatureId: string) =>
  call<void>("delete_signature", { signature_id: signatureId });

/** Copies a PNG into the signature folder and creates the sidecar. */
export const importSignaturePng = (payload: ImportSignaturePayload) =>
  call<SignatureSpec>("import_signature_png", { payload });

/** Opens the native file picker for a signature PNG. */
export const pickSignatureImage = (defaultPath?: string) =>
  call<string | null>("pick_signature_image", {
    default_path: defaultPath ?? "",
  });

/** Returns the absolute path of the PNG of a signature. */
export const getSignaturePng = (signatureId: string) =>
  call<string>("get_signature_png", { signature_id: signatureId });

/** Checks that the PNG of a signature exists and can be decoded. */
export const verifySignature = (signatureId: string) =>
  call<SignatureVerifyResponse>("verify_signature", { signature_id: signatureId });

/** Restores the default placement of a signature. */
export const resetSignature = (signatureId: string) =>
  call<SignatureSpec>("reset_signature", { signature_id: signatureId });

/** Starts a batch export and returns its identifier. */
export const startProcess = (payload: StartProcessPayload) =>
  call<string>("start_process", { payload });

/** Cancels a running batch export. */
export const cancelProcess = (batchId: string) =>
  call<void>("cancel_process", { batch_id: batchId });

/* ------------------------------------------------------------------ */
/* Events                                                              */
/* ------------------------------------------------------------------ */

/** Subscribes to the progress events emitted by the Python worker. */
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
 *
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

/**
 * Same as {@link toAssetUrl} but for paths that live outside of the asset
 * protocol scope — the Tauri backend converts them first.
 */
export function toDisplayUrl(response: PreviewImageResponse): string {
  return toAssetUrl(response.resolved_path, response.is_converted ? Date.now() : undefined);
}

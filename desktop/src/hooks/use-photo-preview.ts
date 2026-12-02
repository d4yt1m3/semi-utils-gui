import * as React from "react";

import { summarizeExif, type ExifSummary } from "@/lib/exif";
import {
  getImageExif,
  previewImage,
  renderWatermarkPreview,
  toAssetUrl,
} from "@/lib/tauri";
import type { StyleOverrides } from "@/lib/types";

/** Debounce of the live watermark preview, in milliseconds. */
export const PREVIEW_DEBOUNCE = 250;

/** Longest edge of the rendered preview, in pixels. */
const PREVIEW_MAX_SIZE = 1800;

export interface PhotoPreviewState {
  /** URL of the currently rendered watermark preview. */
  watermarkSrc: string;
  /** URL of the untouched original photo. */
  originalSrc: string;
  /** `true` while a new watermark preview is being rendered. */
  rendering: boolean;
  /** `true` while the original photo is being resolved. */
  resolvingOriginal: boolean;
  /** Last error message, if anything went wrong. */
  error: string | null;
  /** EXIF summary of the active photo. */
  exif: ExifSummary;
}

export interface UsePhotoPreviewOptions {
  path: string | null;
  templateName: string;
  templateContent: string;
  styleOverrides: StyleOverrides;
}

const INITIAL: PhotoPreviewState = {
  watermarkSrc: "",
  originalSrc: "",
  rendering: false,
  resolvingOriginal: false,
  error: null,
  exif: { camera: "", lens: "", focalLength: "", aperture: "", shutter: "", iso: "", capturedAt: "", raw: {} },
};

function overridesKey(overrides: StyleOverrides): string {
  return JSON.stringify(overrides ?? {});
}

/**
 * Renders the live watermark preview of the active photo.
 *
 * The previous image stays visible while a new one is being rendered, so the
 * canvas never flashes to an empty state.
 */
export function usePhotoPreview({
  path,
  templateName,
  templateContent,
  styleOverrides,
}: UsePhotoPreviewOptions): PhotoPreviewState {
  const [state, setState] = React.useState<PhotoPreviewState>(INITIAL);

  // Race guard: only the newest request may write to the state.
  const renderToken = React.useRef(0);
  const originalToken = React.useRef(0);
  const mounted = React.useRef(true);

  React.useEffect(() => {
    mounted.current = true;
    return () => { mounted.current = false; };
  }, []);

  const key = overridesKey(styleOverrides);

  /* ---------------------------------------------------------------- */
  /* Original photo (used for the compare mode)                        */
  /* ---------------------------------------------------------------- */

  React.useEffect(() => {
    if (!path) {
      originalToken.current += 1;
      setState((prev) => ({ ...prev, originalSrc: "", exif: INITIAL.exif }));
      return;
    }

    const token = ++originalToken.current;
    setState((prev) => ({ ...prev, resolvingOriginal: true }));

    void (async () => {
      try {
        const [resolved, exifRaw] = await Promise.all([
          previewImage(path),
          getImageExif(path).catch(() => ({}) as Record<string, string>),
        ]);
        if (!mounted.current || originalToken.current !== token) return;
        const src = toAssetUrl(resolved.resolved_path, resolved.is_converted ? Date.now() : undefined);
        setState((prev) => ({
          ...prev,
          originalSrc: src,
          resolvingOriginal: false,
          exif: summarizeExif(exifRaw),
        }));
      } catch {
        if (!mounted.current || originalToken.current !== token) return;
        setState((prev) => ({ ...prev, resolvingOriginal: false }));
      }
    })();
  }, [path]);

  /* ---------------------------------------------------------------- */
  /* Live watermark preview                                            */
  /* ---------------------------------------------------------------- */

  React.useEffect(() => {
    if (!path) {
      renderToken.current += 1;
      setState((prev) => ({ ...prev, watermarkSrc: "", rendering: false }));
      return;
    }

    const token = ++renderToken.current;
    setState((prev) => ({ ...prev, rendering: true, error: null }));

    const timer = window.setTimeout(() => {
      void (async () => {
        try {
          const response = await renderWatermarkPreview({
            path,
            template_name: templateName || undefined,
            template_content: templateContent || undefined,
            style_overrides: styleOverrides,
            max_size: PREVIEW_MAX_SIZE,
          });
          if (!mounted.current || renderToken.current !== token) return;
          const src = toAssetUrl(
            response.resolved_path,
            response.is_converted ? Date.now() : Date.now(),
          );
          setState((prev) => ({
            ...prev,
            watermarkSrc: src,
            rendering: false,
            error: null,
          }));
        } catch (e) {
          if (!mounted.current || renderToken.current !== token) return;
          setState((prev) => ({
            ...prev,
            rendering: false,
            error: e instanceof Error ? e.message : String(e),
          }));
        }
      })();
    }, PREVIEW_DEBOUNCE);

    return () => window.clearTimeout(timer);
    // `key` is the stable representation of the style overrides.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path, templateName, templateContent, key]);

  return state;
}

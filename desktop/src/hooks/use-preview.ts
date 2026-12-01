import * as React from "react";

import { getImageExif, previewImage, toAssetUrl } from "@/lib/tauri";

export interface PreviewState {
  path: string | null;
  src: string;
  isConverted: boolean;
  loading: boolean;
  error: string | null;
  exif: Record<string, string>;
}

const INITIAL: PreviewState = {
  path: null,
  src: "",
  isConverted: false,
  loading: false,
  error: null,
  exif: {},
};

/**
 * Loads the preview of an image path (possibly HEIC, in which case the Rust
 * backend converts it to a temporary JPEG and reports `is_converted`).
 */
export function usePreview() {
  const [state, setState] = React.useState<PreviewState>(INITIAL);
  const requestId = React.useRef(0);

  const open = React.useCallback(async (path: string | null) => {
    if (!path) {
      setState(INITIAL);
      return;
    }

    const id = ++requestId.current;
    setState((prev) => ({
      ...prev,
      path,
      src: "",
      isConverted: false,
      loading: true,
      error: null,
      exif: {},
    }));

    try {
      const result = await previewImage(path);
      if (requestId.current !== id) return;

      // A cache-busting query is only required when the backend had to
      // convert the file (HEIC -> JPEG), because the resolved path changes.
      const bust = result.is_converted ? Date.now() : undefined;
      const src = toAssetUrl(result.resolved_path, bust);

      let exif: Record<string, string> = {};
      try {
        exif = await getImageExif(path);
      } catch {
        exif = {};
      }
      if (requestId.current !== id) return;

      setState({
        path,
        src,
        isConverted: result.is_converted,
        loading: false,
        error: null,
        exif: exif ?? {},
      });
    } catch (e) {
      if (requestId.current !== id) return;
      setState({
        path,
        src: "",
        isConverted: false,
        loading: false,
        error: e instanceof Error ? e.message : String(e),
        exif: {},
      });
    }
  }, []);

  const clear = React.useCallback(() => {
    requestId.current += 1;
    setState(INITIAL);
  }, []);

  return { preview: state, open, clear };
}

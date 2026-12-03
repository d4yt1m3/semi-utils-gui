import * as React from "react";

import {
  DEFAULT_STYLE_OVERRIDES,
  STYLE_OVERRIDES_STORAGE_KEY,
  STYLE_OVERRIDES_VERSION,
  createEmptyStore,
  parseStyleOverridesStore,
  serializeStyleOverridesStore,
  type StyleOverridesStore,
} from "@/lib/style-overrides-store";
import type { StyleOverrides } from "@/lib/types";

/**
 * The delay of the debounced write, in milliseconds.
 *
 * A slider that is dragged fires dozens of changes per second — they are
 * collected and written once the user stops moving.
 */
export const STYLE_OVERRIDES_SAVE_DELAY = 300;

export interface UseStyleOverridesResult {
  /** The tweaks that apply to every photo of the batch. */
  globalOverrides: StyleOverrides;
  /** Replaces the batch wide tweaks. */
  setGlobalOverrides: React.Dispatch<React.SetStateAction<StyleOverrides>>;
  /** The tweaks of a single photo, keyed by the absolute path of the photo. */
  perPhotoOverrides: Record<string, StyleOverrides>;
  /** Replaces the tweaks of the photos. */
  setPerPhotoOverrides: React.Dispatch<
    React.SetStateAction<Record<string, StyleOverrides>>
  >;
  /** Drops every batch wide tweak (and clears it on the disk). */
  resetGlobalOverrides: () => void;
  /** Drops the tweaks of a single photo (and clears it on the disk). */
  resetPhotoOverrides: (path: string) => void;
  /** Drops every tweak, batch wide and per photo (and clears the disk). */
  clearOverrides: () => void;
}

/** Reads the persisted document — never throws. */
function readStore(): StyleOverridesStore {
  try {
    if (typeof localStorage === "undefined") return createEmptyStore();
    return parseStyleOverridesStore(
      localStorage.getItem(STYLE_OVERRIDES_STORAGE_KEY),
    );
  } catch {
    // The storage can be unavailable (private mode, disabled cookies).
    return createEmptyStore();
  }
}

/** Writes the persisted document — never throws. */
function writeStore(store: StyleOverridesStore): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(
      STYLE_OVERRIDES_STORAGE_KEY,
      serializeStyleOverridesStore(store),
    );
  } catch {
    // A failing write (quota exceeded, storage disabled) must not break the
    // session — the tweaks simply stay in memory.
  }
}

/** Flattens the per-photo map of the document. */
function toPhotoMap(store: StyleOverridesStore): Record<string, StyleOverrides> {
  const map: Record<string, StyleOverrides> = {};
  for (const [path, entry] of Object.entries(store.photos)) {
    map[path] = entry.overrides;
  }
  return map;
}

/**
 * Holds the watermark tweaks ("样式微调") and persists them.
 *
 * The tweaks used to live in the React state of `App.tsx` only, therefore
 * every corner radius / shadow / blur / custom text was lost when the
 * application was closed. They are now written to `localStorage` (key
 * `semi-utils-style-overrides-v1`) and restored on the next start.
 *
 * Scoping: the tweaks are **template agnostic** — exactly like before. In
 * `App.tsx` the batch wide tweaks are a single flat object that is *not* keyed
 * by `draft.template_name`: they are previewed and exported with whatever
 * template is active, and switching the template neither clears nor swaps
 * them. The template specific part of the UI (the fine settings of the built-in
 * templates) lives in its own store, `use-template-settings`, which *is* keyed
 * by the template name. Persisting the tweaks unkeyed therefore keeps the
 * behaviour of today — the only difference is that they survive a restart.
 *
 * The per-photo map is bounded: at most {@link MAX_PHOTO_OVERRIDES} entries
 * are kept, the least recently updated ones are dropped first.
 */
export function useStyleOverrides(): UseStyleOverridesResult {
  // The document is the source of truth, the React state only mirrors it so
  // that the components re-render.
  const storeRef = React.useRef<StyleOverridesStore | null>(null);
  if (storeRef.current === null) storeRef.current = readStore();
  const initial = storeRef.current;

  const [globalOverrides, setGlobalOverridesState] = React.useState<StyleOverrides>(
    initial.global,
  );
  const [perPhotoOverrides, setPerPhotoOverridesState] = React.useState<
    Record<string, StyleOverrides>
  >(() => toPhotoMap(initial));

  const timerRef = React.useRef<number | null>(null);

  /** Writes the current document right away. */
  const flush = React.useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    const store = storeRef.current;
    if (store) writeStore(store);
  }, []);

  /** Writes the current document after {@link STYLE_OVERRIDES_SAVE_DELAY}. */
  const schedule = React.useCallback(() => {
    if (timerRef.current !== null) window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => {
      timerRef.current = null;
      const store = storeRef.current;
      if (store) writeStore(store);
    }, STYLE_OVERRIDES_SAVE_DELAY);
  }, []);

  // The window is closed while a write is still pending — the tweak would be
  // lost, therefore it is flushed right away.
  React.useEffect(() => {
    const onHide = () => flush();
    window.addEventListener("pagehide", onHide);
    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", onHide);
    }
    return () => {
      window.removeEventListener("pagehide", onHide);
      if (typeof document !== "undefined") {
        document.removeEventListener("visibilitychange", onHide);
      }
      flush();
    };
  }, [flush]);

  const setGlobalOverrides = React.useCallback<
    React.Dispatch<React.SetStateAction<StyleOverrides>>
  >(
    (action) => {
      const store = storeRef.current;
      if (!store) return;
      const next =
        typeof action === "function" ? action(store.global) : action;
      storeRef.current = { ...store, global: next };
      setGlobalOverridesState(next);
      schedule();
    },
    [schedule],
  );

  const setPerPhotoOverrides = React.useCallback<
    React.Dispatch<React.SetStateAction<Record<string, StyleOverrides>>>
  >(
    (action) => {
      const store = storeRef.current;
      if (!store) return;
      const current = toPhotoMap(store);
      const next = typeof action === "function" ? action(current) : action;

      // The entries that changed are the most recent ones — they are kept when
      // the map is pruned.
      const now = Date.now();
      const photos = { ...store.photos };
      for (const [path, overrides] of Object.entries(next)) {
        if (current[path] !== overrides) {
          photos[path] = { overrides, updated_at: now };
        }
      }
      for (const path of Object.keys(photos)) {
        if (!(path in next)) delete photos[path];
      }

      storeRef.current = { ...store, photos };
      setPerPhotoOverridesState(next);
      schedule();
    },
    [schedule],
  );

  const resetGlobalOverrides = React.useCallback(() => {
    const store = storeRef.current;
    if (!store) return;
    const next: StyleOverridesStore = {
      ...store,
      version: STYLE_OVERRIDES_VERSION,
      global: { ...DEFAULT_STYLE_OVERRIDES },
    };
    storeRef.current = next;
    setGlobalOverridesState(next.global);
    // A reset must clear the persisted state right away.
    flush();
  }, [flush]);

  const resetPhotoOverrides = React.useCallback(
    (path: string) => {
      const store = storeRef.current;
      if (!store) return;
      const photos = { ...store.photos };
      delete photos[path];
      const next: StyleOverridesStore = { ...store, photos };
      storeRef.current = next;
      setPerPhotoOverridesState(toPhotoMap(next));
      // A reset must clear the persisted state right away.
      flush();
    },
    [flush],
  );

  const clearOverrides = React.useCallback(() => {
    const store = storeRef.current;
    if (!store) return;
    const next: StyleOverridesStore = {
      version: STYLE_OVERRIDES_VERSION,
      global: { ...DEFAULT_STYLE_OVERRIDES },
      photos: {},
    };
    storeRef.current = next;
    setGlobalOverridesState(next.global);
    setPerPhotoOverridesState({});
    flush();
  }, [flush]);

  return {
    globalOverrides,
    setGlobalOverrides,
    perPhotoOverrides,
    setPerPhotoOverrides,
    resetGlobalOverrides,
    resetPhotoOverrides,
    clearOverrides,
  };
}

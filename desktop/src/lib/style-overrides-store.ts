/**
 * The pure storage layer of the watermark tweaks ("样式微调").
 *
 * The tweaks used to live in the React state of `App.tsx` only, therefore
 * every corner radius / shadow / blur / custom text was lost when the
 * application was closed. This module turns them into a small, versioned
 * document that is written to `localStorage`.
 *
 * Everything in here is a *pure* function (no React, no `localStorage`) so
 * that it can be unit tested on its own — the React part lives in
 * `hooks/use-style-overrides.ts`.
 */

import type {
  AspectRatioPreset,
  BackdropMode,
  ExifOverrides,
  StyleOverrides,
} from "@/lib/types";

/** The local-storage key that holds the persisted watermark tweaks. */
export const STYLE_OVERRIDES_STORAGE_KEY = "semi-utils-style-overrides-v1";

/**
 * The maximum number of per-photo entries that are kept on disk.
 *
 * The per-photo map grows with every photo the user tweaks, so it is bounded:
 * the least recently updated entries are dropped once the limit is reached.
 */
export const MAX_PHOTO_OVERRIDES = 500;

/** The version of the stored document — bump it when the shape changes. */
export const STYLE_OVERRIDES_VERSION = 1;

/** The tweaks of a fresh installation (no tweak at all). */
export const DEFAULT_STYLE_OVERRIDES: StyleOverrides = {};

/** One entry of the per-photo map. */
export interface StoredPhotoOverrides {
  /** The tweaks of that photo. */
  overrides: StyleOverrides;
  /** The epoch milliseconds of the last change — used to drop the oldest. */
  updated_at: number;
}

/** The document that is written to `localStorage`. */
export interface StyleOverridesStore {
  /** The version of the document. */
  version: number;
  /**
   * The tweaks that apply to every photo of the batch.
   *
   * Scoping: the tweaks are **template agnostic** — exactly like in the
   * previous (in-memory only) implementation.  `App.tsx` keeps a single flat
   * `globalOverrides` object that is *not* keyed by `draft.template_name`:
   * the very same tweaks are previewed and exported with whatever template
   * happens to be active, and switching the template neither clears nor swaps
   * them.  The template specific part of the UI (the fine settings of the
   * built-in templates) lives in a different store, `use-template-settings`,
   * which *is* keyed by template name.  Persisting the tweaks unkeyed keeps
   * the behaviour of today and only adds "it survives a restart".
   */
  global: StyleOverrides;
  /** The tweaks of a single photo, keyed by the absolute path of the photo. */
  photos: Record<string, StoredPhotoOverrides>;
}

const ASPECT_RATIOS: AspectRatioPreset[] = [
  "original",
  "3:4",
  "4:5",
  "1:1",
  "16:9",
];

const BACKDROP_MODES: BackdropMode[] = ["solid", "adaptive", "blur"];

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** A fresh, empty document. */
export function createEmptyStore(): StyleOverridesStore {
  return {
    version: STYLE_OVERRIDES_VERSION,
    global: { ...DEFAULT_STYLE_OVERRIDES },
    photos: {},
  };
}

/**
 * Keeps the known keys of a tweak and drops everything else.
 *
 * Unknown keys are dropped so that a corrupt or foreign document can never
 * break the renderer, and the transient keys (`template_settings`,
 * `signature`, `postcard_preview_side`) are dropped as well: they are owned
 * by another store respectively by the preview and must not be duplicated.
 */
export function sanitizeOverrides(value: unknown): StyleOverrides {
  if (!isPlainObject(value)) return {};

  const overrides: StyleOverrides = {};

  if (typeof value.enable_rounded_corner === "boolean") {
    overrides.enable_rounded_corner = value.enable_rounded_corner;
  }
  if (
    typeof value.rounded_radius_vh === "number" &&
    Number.isFinite(value.rounded_radius_vh)
  ) {
    overrides.rounded_radius_vh = value.rounded_radius_vh;
  }
  if (typeof value.enable_shadow === "boolean") {
    overrides.enable_shadow = value.enable_shadow;
  }
  if (typeof value.enable_blur_bg === "boolean") {
    overrides.enable_blur_bg = value.enable_blur_bg;
  }
  if (typeof value.custom_text === "string") {
    overrides.custom_text = value.custom_text;
  }
  if (
    ASPECT_RATIOS.includes(value.aspect_ratio as AspectRatioPreset)
  ) {
    overrides.aspect_ratio = value.aspect_ratio as AspectRatioPreset;
  }
  if (BACKDROP_MODES.includes(value.backdrop_mode as BackdropMode)) {
    overrides.backdrop_mode = value.backdrop_mode as BackdropMode;
  }
  if (Array.isArray(value.locked_palette)) {
    const palette = value.locked_palette.filter(
      (color): color is string => typeof color === "string",
    );
    if (palette.length > 0) overrides.locked_palette = palette;
  }
  if (isPlainObject(value.exif_overrides)) {
    const exif: ExifOverrides = {};
    for (const [key, field] of Object.entries(value.exif_overrides)) {
      if (typeof field === "string") Object.assign(exif, { [key]: field });
    }
    if (Object.keys(exif).length > 0) overrides.exif_overrides = exif;
  }

  return overrides;
}

/** `true` when the tweak does not change anything. */
export function isEmptyOverrides(overrides: StyleOverrides | undefined): boolean {
  if (!overrides) return true;
  return Object.keys(sanitizeOverrides(overrides)).length === 0;
}

/** `true` when the document does not hold a single tweak. */
export function isEmptyStore(store: StyleOverridesStore): boolean {
  if (!isEmptyOverrides(store.global)) return false;
  return Object.keys(store.photos).length === 0;
}

/**
 * Drops the empty entries and the least recently updated photos.
 *
 * The entries are ordered by `updated_at` (the most recent one wins), the
 * insertion order breaks the tie.
 */
export function prunePhotoOverrides(
  store: StyleOverridesStore,
  max: number = MAX_PHOTO_OVERRIDES,
): StyleOverridesStore {
  const limit = Math.max(0, Math.floor(max));
  const entries = Object.entries(store.photos).filter(([, entry]) =>
    !isEmptyOverrides(entry?.overrides),
  );
  if (entries.length <= limit) {
    if (entries.length === Object.keys(store.photos).length) return store;
    const photos: Record<string, StoredPhotoOverrides> = {};
    for (const [path, entry] of entries) photos[path] = entry;
    return { ...store, photos };
  }

  const sorted = entries
    .map(([path, entry], index) => ({
      path,
      entry,
      index,
      updated_at: entry.updated_at ?? 0,
    }))
    .sort((a, b) => b.updated_at - a.updated_at || b.index - a.index);

  const photos: Record<string, StoredPhotoOverrides> = {};
  for (const { path, entry } of sorted.slice(0, limit)) photos[path] = entry;

  return { ...store, photos };
}

/**
 * Reads a document from its serialised form.
 *
 * A missing, corrupt or foreign payload never throws — the defaults are used
 * instead, so a broken document can never keep the application from starting.
 */
export function parseStyleOverridesStore(
  raw: string | null | undefined,
): StyleOverridesStore {
  if (typeof raw !== "string" || raw.trim() === "") return createEmptyStore();

  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return createEmptyStore();
  }
  if (!isPlainObject(parsed)) return createEmptyStore();

  const global = sanitizeOverrides(parsed.global);
  const photos: Record<string, StoredPhotoOverrides> = {};

  if (isPlainObject(parsed.photos)) {
    for (const [path, entry] of Object.entries(parsed.photos)) {
      if (!path) continue;
      if (isPlainObject(entry) && isPlainObject(entry.overrides)) {
        photos[path] = {
          overrides: sanitizeOverrides(entry.overrides),
          updated_at:
            typeof entry.updated_at === "number" &&
            Number.isFinite(entry.updated_at)
              ? entry.updated_at
              : 0,
        };
        continue;
      }
      // A document written by another version of the app: keep the tweaks.
      photos[path] = { overrides: sanitizeOverrides(entry), updated_at: 0 };
    }
  }

  return prunePhotoOverrides({
    version: STYLE_OVERRIDES_VERSION,
    global,
    photos,
  });
}

/** Writes a document into its serialised form. */
export function serializeStyleOverridesStore(store: StyleOverridesStore): string {
  const pruned = prunePhotoOverrides(store);
  const photos: Record<string, StoredPhotoOverrides> = {};
  for (const [path, entry] of Object.entries(pruned.photos)) {
    photos[path] = {
      overrides: sanitizeOverrides(entry.overrides),
      updated_at: entry.updated_at ?? 0,
    };
  }
  return JSON.stringify({
    version: STYLE_OVERRIDES_VERSION,
    global: sanitizeOverrides(pruned.global),
    photos,
  });
}

/** Replaces the tweaks of a single photo. */
export function withPhotoOverride(
  store: StyleOverridesStore,
  path: string,
  overrides: StyleOverrides,
  updatedAt: number,
): StyleOverridesStore {
  const photos = { ...store.photos };
  photos[path] = { overrides, updated_at: updatedAt };
  return prunePhotoOverrides({ ...store, photos });
}

/** Removes the tweaks of a single photo. */
export function withoutPhotoOverride(
  store: StyleOverridesStore,
  path: string,
): StyleOverridesStore {
  if (!(path in store.photos)) return store;
  const photos = { ...store.photos };
  delete photos[path];
  return { ...store, photos };
}

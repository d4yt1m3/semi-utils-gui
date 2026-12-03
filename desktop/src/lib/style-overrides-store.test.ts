import { describe, expect, it } from "vitest";

import {
  MAX_PHOTO_OVERRIDES,
  STYLE_OVERRIDES_VERSION,
  createEmptyStore,
  isEmptyOverrides,
  isEmptyStore,
  parseStyleOverridesStore,
  prunePhotoOverrides,
  serializeStyleOverridesStore,
  withPhotoOverride,
  withoutPhotoOverride,
  type StyleOverridesStore,
} from "@/lib/style-overrides-store";

describe("parseStyleOverridesStore", () => {
  it("returns an empty document for a missing payload", () => {
    expect(parseStyleOverridesStore(null)).toEqual(createEmptyStore());
    expect(parseStyleOverridesStore(undefined)).toEqual(createEmptyStore());
    expect(parseStyleOverridesStore("")).toEqual(createEmptyStore());
  });

  it("never throws on a corrupt document", () => {
    expect(parseStyleOverridesStore("{not json")).toEqual(createEmptyStore());
    expect(parseStyleOverridesStore("42")).toEqual(createEmptyStore());
    expect(parseStyleOverridesStore("[]")).toEqual(createEmptyStore());
  });

  it("keeps the known tweak keys of the global scope", () => {
    const store = parseStyleOverridesStore(
      JSON.stringify({
        version: 1,
        global: {
          enable_rounded_corner: true,
          rounded_radius_vh: 4.5,
          custom_text: "Semi-Utils",
          aspect_ratio: "3:4",
          backdrop_mode: "blur",
          locked_palette: ["#112233", "#445566"],
          exif_overrides: { ISO: "400", CameraModelName: "X-T5" },
        },
        photos: {},
      }),
    );

    expect(store.global).toEqual({
      enable_rounded_corner: true,
      rounded_radius_vh: 4.5,
      custom_text: "Semi-Utils",
      aspect_ratio: "3:4",
      backdrop_mode: "blur",
      locked_palette: ["#112233", "#445566"],
      exif_overrides: { ISO: "400", CameraModelName: "X-T5" },
    });
  });

  it("drops unknown keys, invalid enum values and transient fields", () => {
    const store = parseStyleOverridesStore(
      JSON.stringify({
        global: {
          enable_shadow: true,
          unknown_key: "ignored",
          aspect_ratio: "7:3",
          backdrop_mode: "sparkles",
          rounded_radius_vh: Number.NaN,
          locked_palette: [1, "#ffffff", null],
          exif_overrides: { ISO: 400, FNumber: "f/2.8" },
          template_settings: { visual: { color: "#000000" } },
          signature: { id: "s1" },
          postcard_preview_side: "front",
        },
      }),
    );

    expect(store.global).toEqual({
      enable_shadow: true,
      locked_palette: ["#ffffff"],
      exif_overrides: { FNumber: "f/2.8" },
    });
  });

  it("reads the legacy flat shape of the per-photo map", () => {
    const store = parseStyleOverridesStore(
      JSON.stringify({
        global: {},
        photos: {
          "/photos/a.jpg": { enable_shadow: true },
          "/photos/b.jpg": { enable_shadow: true, custom_text: "b" },
        },
      }),
    );

    expect(store.photos).toEqual({
      "/photos/a.jpg": { overrides: { enable_shadow: true }, updated_at: 0 },
      "/photos/b.jpg": {
        overrides: { enable_shadow: true, custom_text: "b" },
        updated_at: 0,
      },
    });
  });

  it("restores the per-photo entries with their timestamps", () => {
    const store = parseStyleOverridesStore(
      JSON.stringify({
        version: 1,
        global: {},
        photos: {
          "/photos/a.jpg": {
            overrides: { rounded_radius_vh: 2 },
            updated_at: 1700000000000,
          },
        },
      }),
    );

    expect(store.version).toBe(STYLE_OVERRIDES_VERSION);
    expect(store.photos["/photos/a.jpg"]).toEqual({
      overrides: { rounded_radius_vh: 2 },
      updated_at: 1700000000000,
    });
  });
});

describe("serializeStyleOverridesStore", () => {
  it("round-trips the document", () => {
    const store: StyleOverridesStore = {
      version: STYLE_OVERRIDES_VERSION,
      global: { enable_blur_bg: true, custom_text: "hello" },
      photos: {
        "/photos/a.jpg": { overrides: { enable_shadow: true }, updated_at: 5 },
      },
    };

    expect(parseStyleOverridesStore(serializeStyleOverridesStore(store))).toEqual(
      store,
    );
  });

  it("removes the empty per-photo entries and the duplicates of template settings", () => {
    const serialized = serializeStyleOverridesStore({
      version: STYLE_OVERRIDES_VERSION,
      global: { template_settings: { visual: { color: "#fff" } } },
      photos: {
        "/photos/empty.jpg": { overrides: {}, updated_at: 3 },
      },
    });

    expect(JSON.parse(serialized)).toEqual({
      version: STYLE_OVERRIDES_VERSION,
      global: {},
      photos: {},
    });
  });
});

describe("prunePhotoOverrides", () => {
  it("drops the empty entries", () => {
    const pruned = prunePhotoOverrides(
      {
        version: STYLE_OVERRIDES_VERSION,
        global: {},
        photos: {
          "/photos/empty.jpg": { overrides: {}, updated_at: 9 },
          "/photos/kept.jpg": {
            overrides: { enable_shadow: true },
            updated_at: 1,
          },
        },
      },
      10,
    );

    expect(Object.keys(pruned.photos)).toEqual(["/photos/kept.jpg"]);
  });

  it("keeps the most recently updated entries when the map is full", () => {
    const photos: StyleOverridesStore["photos"] = {};
    for (let index = 0; index < 5; index += 1) {
      photos[`/photos/${index}.jpg`] = {
        overrides: { enable_shadow: true },
        updated_at: index,
      };
    }

    const pruned = prunePhotoOverrides(
      { version: STYLE_OVERRIDES_VERSION, global: {}, photos },
      2,
    );

    expect(Object.keys(pruned.photos).sort()).toEqual([
      "/photos/3.jpg",
      "/photos/4.jpg",
    ]);
  });

  it("never keeps more than the default limit", () => {
    const photos: StyleOverridesStore["photos"] = {};
    for (let index = 0; index < MAX_PHOTO_OVERRIDES + 20; index += 1) {
      photos[`/photos/${index}.jpg`] = {
        overrides: { enable_shadow: true },
        updated_at: index,
      };
    }

    const pruned = prunePhotoOverrides({
      version: STYLE_OVERRIDES_VERSION,
      global: {},
      photos,
    });

    expect(Object.keys(pruned.photos)).toHaveLength(MAX_PHOTO_OVERRIDES);
    expect(pruned.photos["/photos/0.jpg"]).toBeUndefined();
  });
});

describe("the helpers", () => {
  it("reports empty tweaks", () => {
    expect(isEmptyOverrides(undefined)).toBe(true);
    expect(isEmptyOverrides({})).toBe(true);
    expect(isEmptyOverrides({ template_settings: { visual: { color: "#fff" } } })).toBe(
      true,
    );
    expect(isEmptyOverrides({ enable_shadow: true })).toBe(false);
    expect(isEmptyStore(createEmptyStore())).toBe(true);
  });

  it("adds and removes a single photo override", () => {
    const added = withPhotoOverride(createEmptyStore(), "/photos/a.jpg", {
      enable_shadow: true,
    }, 10);
    expect(added.photos["/photos/a.jpg"]?.updated_at).toBe(10);

    const removed = withoutPhotoOverride(added, "/photos/a.jpg");
    expect(removed.photos).toEqual({});
    expect(withoutPhotoOverride(removed, "/photos/a.jpg")).toBe(removed);
  });
});
// @vitest-environment jsdom
/**
 * Runtime check of the persistence hook of the watermark tweaks.
 *
 * The hook owns the React state and writes it to `localStorage` (debounced).
 * The tests therefore drive it through jsdom: they change the state, advance
 * the fake timers and inspect the persisted document.
 */
import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  STYLE_OVERRIDES_SAVE_DELAY,
  useStyleOverrides,
} from "@/hooks/use-style-overrides";
import {
  STYLE_OVERRIDES_STORAGE_KEY,
  parseStyleOverridesStore,
  serializeStyleOverridesStore,
} from "@/lib/style-overrides-store";

/** The persisted document as it is written by the hook. */
function persisted() {
  const raw = window.localStorage.getItem(STYLE_OVERRIDES_STORAGE_KEY);
  return raw === null ? null : parseStyleOverridesStore(raw);
}

beforeEach(() => {
  window.localStorage.clear();
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("useStyleOverrides", () => {
  it("starts with empty tweaks when nothing is persisted", () => {
    const { result } = renderHook(() => useStyleOverrides());

    expect(result.current.globalOverrides).toEqual({});
    expect(result.current.perPhotoOverrides).toEqual({});
  });

  it("restores the persisted tweaks on mount", () => {
    window.localStorage.setItem(
      STYLE_OVERRIDES_STORAGE_KEY,
      serializeStyleOverridesStore({
        version: 1,
        global: { enable_shadow: true, custom_text: "restored" },
        photos: {
          "/photos/a.jpg": {
            overrides: { rounded_radius_vh: 3 },
            updated_at: 1700000000000,
          },
        },
      }),
    );

    const { result } = renderHook(() => useStyleOverrides());

    expect(result.current.globalOverrides).toEqual({
      enable_shadow: true,
      custom_text: "restored",
    });
    expect(result.current.perPhotoOverrides).toEqual({
      "/photos/a.jpg": { rounded_radius_vh: 3 },
    });
  });

  it("survives a corrupt document in the storage", () => {
    window.localStorage.setItem(STYLE_OVERRIDES_STORAGE_KEY, "{not json");

    const { result } = renderHook(() => useStyleOverrides());

    expect(result.current.globalOverrides).toEqual({});
    expect(result.current.perPhotoOverrides).toEqual({});
  });

  it("writes the global tweaks after the debounce delay", () => {
    const { result } = renderHook(() => useStyleOverrides());

    act(() => {
      result.current.setGlobalOverrides({ enable_shadow: true });
    });

    // The write is debounced — nothing is on the disk yet.
    expect(window.localStorage.getItem(STYLE_OVERRIDES_STORAGE_KEY)).toBeNull();

    act(() => {
      vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
    });

    expect(persisted()?.global).toEqual({ enable_shadow: true });
  });

  it("writes the per-photo tweaks after the debounce delay", () => {
    const { result } = renderHook(() => useStyleOverrides());

    act(() => {
      result.current.setPerPhotoOverrides({
        "/photos/a.jpg": { enable_shadow: true },
      });
    });

    act(() => {
      vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
    });

    const stored = persisted();
    expect(stored?.photos["/photos/a.jpg"]?.overrides).toEqual({
      enable_shadow: true,
    });
    expect(typeof stored?.photos["/photos/a.jpg"]?.updated_at).toBe("number");
  });

  it("collects the changes of a burst into a single write", () => {
    const setItem = vi.spyOn(Storage.prototype, "setItem");
    const { result } = renderHook(() => useStyleOverrides());

    act(() => {
      result.current.setGlobalOverrides({ enable_shadow: true });
      vi.advanceTimersByTime(100);
      result.current.setGlobalOverrides({ enable_shadow: false });
      vi.advanceTimersByTime(100);
      result.current.setGlobalOverrides({ enable_shadow: true });
      vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
    });

    expect(setItem).toHaveBeenCalledTimes(1);
    expect(persisted()?.global).toEqual({ enable_shadow: true });
  });

  it("restores the tweaks on the next mount", () => {
    const first = renderHook(() => useStyleOverrides());

    act(() => {
      first.result.current.setGlobalOverrides({ custom_text: "persisted" });
    });
    act(() => {
      vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
    });
    first.unmount();

    const second = renderHook(() => useStyleOverrides());
    expect(second.result.current.globalOverrides).toEqual({
      custom_text: "persisted",
    });
  });

  it("clears the persisted state right away when the global tweaks are reset", () => {
    const { result } = renderHook(() => useStyleOverrides());

    act(() => {
      result.current.setGlobalOverrides({ enable_shadow: true });
    });
    act(() => {
      vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
    });

    act(() => {
      result.current.resetGlobalOverrides();
    });

    // The reset is written immediately — no timer is advanced.
    expect(persisted()?.global).toEqual({});
    expect(result.current.globalOverrides).toEqual({});
  });

  it("clears the persisted state right away when a single photo is reset", () => {
    const { result } = renderHook(() => useStyleOverrides());

    act(() => {
      result.current.setPerPhotoOverrides({
        "/photos/a.jpg": { enable_shadow: true },
        "/photos/b.jpg": { enable_shadow: true },
      });
    });
    act(() => {
      vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
    });

    act(() => {
      result.current.resetPhotoOverrides("/photos/a.jpg");
    });

    const stored = persisted();
    expect(stored?.photos["/photos/a.jpg"]).toBeUndefined();
    expect(stored?.photos["/photos/b.jpg"]).toBeDefined();
    expect(result.current.perPhotoOverrides).toEqual({
      "/photos/b.jpg": { enable_shadow: true },
    });
  });

  it("clears every persisted tweak right away", () => {
    const { result } = renderHook(() => useStyleOverrides());

    act(() => {
      result.current.setGlobalOverrides({ enable_shadow: true });
      result.current.setPerPhotoOverrides({ "/photos/a.jpg": { enable_shadow: true } });
    });
    act(() => {
      vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
    });

    act(() => {
      result.current.clearOverrides();
    });

    const stored = persisted();
    expect(stored?.global).toEqual({});
    expect(stored?.photos).toEqual({});
    expect(result.current.globalOverrides).toEqual({});
    expect(result.current.perPhotoOverrides).toEqual({});
  });

  it("falls back to the defaults when the storage cannot be read", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("the storage is disabled");
    });

    const { result } = renderHook(() => useStyleOverrides());

    expect(result.current.globalOverrides).toEqual({});
    expect(result.current.perPhotoOverrides).toEqual({});
  });

  it("does not throw when the storage cannot be written", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("the quota is exceeded");
    });

    const { result } = renderHook(() => useStyleOverrides());

    expect(() => {
      act(() => {
        result.current.setGlobalOverrides({ enable_shadow: true });
      });
      act(() => {
        vi.advanceTimersByTime(STYLE_OVERRIDES_SAVE_DELAY);
      });
    }).not.toThrow();

    // The tweak stays in memory even though the write failed.
    expect(result.current.globalOverrides).toEqual({ enable_shadow: true });
  });
});

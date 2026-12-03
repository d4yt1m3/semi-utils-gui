/**
 * Unit tests of the pure signature helpers — the placement math has to stay in
 * sync with the Rust engine.
 */
import { describe, expect, it } from "vitest";

import {
  anchorFromPosition,
  anchorRatio,
  clampSignatureWidth,
  defaultSignatureSpec,
  dragToOffset,
  isSignatureKey,
  sameSignature,
  signatureIdFromKey,
  signatureLayout,
  signatureTemplateKey,
  signatureWidthPercent,
  SIGNATURE_ANCHORS,
  SIGNATURE_ANCHOR_LABELS,
  SIGNATURE_MAX_PERCENT,
  SIGNATURE_MAX_PIXELS,
  SIGNATURE_MIN_PERCENT,
  SIGNATURE_MIN_PIXELS,
} from "./signatures";
import type { SignatureSpec } from "./types";

function spec(overrides: Partial<SignatureSpec> = {}): SignatureSpec {
  return { ...defaultSignatureSpec("sig"), ...overrides };
}

describe("the gallery key of a signature", () => {
  it("round trips", () => {
    const key = signatureTemplateKey("abc");
    expect(isSignatureKey(key)).toBe(true);
    expect(signatureIdFromKey(key)).toBe("abc");
  });

  it("never collides with a template name", () => {
    expect(isSignatureKey("标准水印")).toBe(false);
    expect(signatureIdFromKey("标准水印")).toBeUndefined();
  });
});

describe("the anchors", () => {
  it("has a label for every anchor", () => {
    for (const anchor of SIGNATURE_ANCHORS) {
      expect(SIGNATURE_ANCHOR_LABELS[anchor]).toBeTruthy();
    }
    expect(Object.keys(SIGNATURE_ANCHOR_LABELS)).toHaveLength(
      SIGNATURE_ANCHORS.length,
    );
  });

  it("maps a position of the preview to an anchor", () => {
    expect(anchorFromPosition(0.1, 0.1)).toBe("top_left");
    expect(anchorFromPosition(0.9, 0.1)).toBe("top_right");
    expect(anchorFromPosition(0.1, 0.9)).toBe("bottom_left");
    expect(anchorFromPosition(0.9, 0.9)).toBe("bottom_right");
  });

  it("falls back to the center for the middle cell", () => {
    expect(anchorFromPosition(0.5, 0.5)).toBe("center");
  });

  it("maps an anchor to the ratio of the preview", () => {
    expect(anchorRatio("top_left")).toEqual({ x: 0, y: 0 });
    expect(anchorRatio("center")).toEqual({ x: 0.5, y: 0.5 });
    expect(anchorRatio("bottom_right")).toEqual({ x: 1, y: 1 });
  });
});

describe("dragToOffset", () => {
  it("mirrors the drag at the right and the bottom anchor", () => {
    expect(dragToOffset("top_left", 5, -3)).toEqual({
      offset_x: 5,
      offset_y: -3,
    });
    expect(dragToOffset("bottom_right", 5, -3)).toEqual({
      offset_x: -5,
      offset_y: 3,
    });
  });

  it("does not move the axis the anchor is centred on", () => {
    const middleLeft = dragToOffset("middle_left", 5, -3);
    expect(middleLeft.offset_x).toBe(5);
    expect(middleLeft.offset_y).toBeCloseTo(0);

    const topCenter = dragToOffset("top_center", 5, -3);
    expect(topCenter.offset_x).toBeCloseTo(0);
    expect(topCenter.offset_y).toBe(-3);
  });
});

describe("clampSignatureWidth", () => {
  it("clamps the percent mode", () => {
    expect(clampSignatureWidth(spec({ size_mode: "percent", width: 0 }))).toBe(
      SIGNATURE_MIN_PERCENT,
    );
    expect(clampSignatureWidth(spec({ size_mode: "percent", width: 500 }))).toBe(
      SIGNATURE_MAX_PERCENT,
    );
    expect(clampSignatureWidth(spec({ size_mode: "percent", width: 18.4 }))).toBe(
      18,
    );
  });

  it("clamps the absolute mode", () => {
    expect(clampSignatureWidth(spec({ size_mode: "absolute", width: 1 }))).toBe(
      SIGNATURE_MIN_PIXELS,
    );
    expect(clampSignatureWidth(spec({ size_mode: "absolute", width: 99999 }))).toBe(
      SIGNATURE_MAX_PIXELS,
    );
  });
});

describe("signatureWidthPercent", () => {
  it("uses the width of the photo for the absolute mode", () => {
    expect(
      signatureWidthPercent(spec({ size_mode: "absolute", width: 200 }), 1000),
    ).toBe(20);
  });

  it("never exceeds the photo width", () => {
    expect(
      signatureWidthPercent(spec({ size_mode: "absolute", width: 2000 }), 1000),
    ).toBe(100);
  });

  it("clamps the percent mode", () => {
    expect(signatureWidthPercent(spec({ size_mode: "percent", width: 120 }), 1000)).toBe(
      100,
    );
  });
});

describe("sameSignature", () => {
  it("compares every field but the PNG", () => {
    const left = spec();
    expect(sameSignature(left, { ...left })).toBe(true);
    expect(sameSignature(left, { ...left, width: 20 })).toBe(false);
    expect(sameSignature(left, { ...left, anchor: "center" })).toBe(false);
    expect(sameSignature(left, { ...left, png: "other.png" })).toBe(true);
  });

  it("handles a missing spec", () => {
    expect(sameSignature(undefined, undefined)).toBe(true);
    expect(sameSignature(spec(), undefined)).toBe(false);
    expect(sameSignature(undefined, spec())).toBe(false);
  });
});

describe("signatureLayout", () => {
  it("sizes the signature against the short edge of the photo", () => {
    const layout = signatureLayout(spec(), 1.5, 1);

    expect(layout.width).toBeCloseTo(12, 5);
    expect(layout.height).toBeCloseTo(18, 5);
  });

  it("places the signature at its anchor", () => {
    const layout = signatureLayout(spec(), 1.5, 1);

    // The default spec sits in the bottom right corner with a 3% margin.
    expect(layout.left).toBeCloseTo(85, 5);
    expect(layout.top).toBeCloseTo(79, 5);
  });

  it("follows the live drag offset", () => {
    const layout = signatureLayout(spec(), 1.5, 1, { x: 5, y: -2 });

    expect(layout.left).toBeCloseTo(88, 5);
    expect(layout.top).toBeCloseTo(77, 5);
  });

  it("uses the nominal width for the absolute mode", () => {
    const layout = signatureLayout(
      spec({ size_mode: "absolute", width: 200 }),
      1.5,
      1,
    );

    expect(layout.width).toBeCloseTo(20, 5);
    expect(layout.height).toBeCloseTo(30, 5);
  });

  it("never grows taller than the photo", () => {
    const layout = signatureLayout(
      spec({ size_mode: "absolute", width: 4096 }),
      1.5,
      0.2,
    );

    expect(layout.height).toBeCloseTo(100, 5);
    expect(layout.top).toBeGreaterThanOrEqual(0);
  });

  it("survives a broken aspect ratio", () => {
    const layout = signatureLayout(spec(), 0, 0);

    expect(Number.isFinite(layout.width)).toBe(true);
    expect(Number.isFinite(layout.height)).toBe(true);
    expect(Number.isFinite(layout.left)).toBe(true);
    expect(Number.isFinite(layout.top)).toBe(true);
  });
});

describe("defaultSignatureSpec", () => {
  it("creates a brand new signature", () => {
    const created = defaultSignatureSpec("sig-1");

    expect(created.id).toBe("sig-1");
    expect(created.name).toBe("sig-1");
    expect(created.png).toBe("sig-1.png");
    expect(created.anchor).toBe("bottom_right");
    expect(created.size_mode).toBe("percent");
    expect(created.width).toBe(18);
    expect(created.opacity).toBe(1);
    expect(created.builtin).toBe(false);
  });
});

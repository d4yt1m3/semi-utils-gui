/**
 * Helpers for the PNG signatures.
 *
 * A signature is a transparent PNG plus the placement options (anchor, size,
 * opacity, margin). The very same object is sent to the renderer and to the
 * batch exporter, therefore what the user sees in the canvas is what gets
 * exported.
 */

import type {
  SignatureAnchor,
  SignatureSizeMode,
  SignatureSpec,
} from "./types";

/** The nine anchors of a signature, in reading order. */
export const SIGNATURE_ANCHORS: SignatureAnchor[] = [
  "top_left",
  "top_center",
  "top_right",
  "middle_left",
  "center",
  "middle_right",
  "bottom_left",
  "bottom_center",
  "bottom_right",
];

/** The Chinese label of every anchor. */
export const SIGNATURE_ANCHOR_LABELS: Record<SignatureAnchor, string> = {
  top_left: "左上",
  top_center: "上中",
  top_right: "右上",
  middle_left: "左中",
  center: "居中",
  middle_right: "右中",
  bottom_left: "左下",
  bottom_center: "下中",
  bottom_right: "右下",
};

/** The Chinese label of every size mode. */
export const SIGNATURE_SIZE_MODE_LABELS: Record<SignatureSizeMode, string> = {
  percent: "百分比",
  absolute: "固定像素",
};

/** The prefix of the key of a signature inside the template gallery. */
const SIGNATURE_KEY_PREFIX = "\0signature:";

/**
 * The key of a signature inside the template gallery.
 *
 * The signatures live in their own category of the gallery; the key is
 * prefixed so that it can never collide with the name of a template.
 */
export function signatureTemplateKey(id: string): string {
  return `${SIGNATURE_KEY_PREFIX}${id}`;
}

/** `true` when the key belongs to a signature. */
export function isSignatureKey(key: string): boolean {
  return key.startsWith(SIGNATURE_KEY_PREFIX);
}

/** The identifier of the signature a gallery key belongs to. */
export function signatureIdFromKey(key: string): string | undefined {
  return isSignatureKey(key) ? key.slice(SIGNATURE_KEY_PREFIX.length) : undefined;
}

/** The smallest width a signature can have (in percent of the photo width). */
export const SIGNATURE_MIN_PERCENT = 1;
/** The largest width a signature can have (in percent of the photo width). */
export const SIGNATURE_MAX_PERCENT = 70;
/** The smallest width a signature can have (in pixels). */
export const SIGNATURE_MIN_PIXELS = 32;
/** The largest width a signature can have (in pixels). */
export const SIGNATURE_MAX_PIXELS = 4096;

/** The default spec of a brand new signature. */
export function defaultSignatureSpec(id: string): SignatureSpec {
  return {
    id,
    name: id,
    png: `${id}.png`,
    anchor: "bottom_right",
    size_mode: "percent",
    width: 18,
    opacity: 1,
    margin_x: 3,
    margin_y: 3,
    offset_x: 0,
    offset_y: 0,
    builtin: false,
  };
}

/**
 * Clamps the width of a signature to the range of its size mode.
 *
 * The percent mode is relative to the photo width, the absolute mode is a
 * plain number of pixels.
 */
export function clampSignatureWidth(spec: SignatureSpec): number {
  if (spec.size_mode === "absolute") {
    return Math.min(SIGNATURE_MAX_PIXELS, Math.max(SIGNATURE_MIN_PIXELS, Math.round(spec.width)));
  }
  return Math.min(SIGNATURE_MAX_PERCENT, Math.max(SIGNATURE_MIN_PERCENT, Math.round(spec.width)));
}

/**
 * The width of a signature as a percentage of the photo width.
 *
 * The absolute mode is converted with the width of the photo, therefore the
 * preview can always lay the signature out the way the engine does.
 */
export function signatureWidthPercent(
  spec: SignatureSpec,
  photoWidth: number,
): number {
  if (spec.size_mode === "absolute") {
    if (!photoWidth) return 0;
    return Math.min(100, (spec.width / photoWidth) * 100);
  }
  return Math.min(100, Math.max(0, spec.width));
}

/**
 * `true` when two specs describe the same placement.
 *
 * The identity of the PNG is not part of the comparison — two signatures that
 * carry the same PNG are interchangeable.
 */
export function sameSignature(
  left: SignatureSpec | undefined,
  right: SignatureSpec | undefined,
): boolean {
  if (!left || !right) return left === right;
  return (
    left.id === right.id &&
    left.anchor === right.anchor &&
    left.size_mode === right.size_mode &&
    left.width === right.width &&
    left.opacity === right.opacity &&
    left.margin_x === right.margin_x &&
    left.margin_y === right.margin_y &&
    left.offset_x === right.offset_x &&
    left.offset_y === right.offset_y
  );
}

/**
 * Converts a drag on the preview into the offsets of a signature.
 *
 * The offsets are relative to the anchor of the signature, therefore the
 * signature stays anchored while it is dragged around.
 *
 * @param dx The horizontal drag distance in percent of the photo width.
 * @param dy The vertical drag distance in percent of the photo height.
 */
export function dragToOffset(
  anchor: SignatureAnchor,
  dx: number,
  dy: number,
): { offset_x: number; offset_y: number } {
  const horizontal = anchor.endsWith("left") ? 1 : anchor.endsWith("right") ? -1 : 0;
  const vertical = anchor.startsWith("top") ? 1 : anchor.startsWith("bottom") ? -1 : 0;
  return {
    offset_x: Math.round(dx * horizontal * 10) / 10,
    offset_y: Math.round(dy * vertical * 10) / 10,
  };
}

/**
 * The anchor a drag position corresponds to.
 *
 * The preview is divided into a 3 x 3 grid; the cell the pointer is in
 * decides the anchor.
 */
export function anchorFromPosition(
  ratioX: number,
  ratioY: number,
): SignatureAnchor {
  const column = ratioX < 1 / 3 ? "left" : ratioX < 2 / 3 ? "center" : "right";
  const row = ratioY < 1 / 3 ? "top" : ratioY < 2 / 3 ? "middle" : "bottom";
  const key = `${row}_${column}` as SignatureAnchor;
  // The "center_center" combination does not exist — fall back to the center.
  return SIGNATURE_ANCHORS.includes(key) ? key : "center";
}

/** The ratio of the horizontal / vertical position of a signature. */
export function anchorRatio(anchor: SignatureAnchor): {
  x: number;
  y: number;
} {
  const x = anchor.endsWith("left") ? 0 : anchor.endsWith("right") ? 1 : 0.5;
  const y = anchor.startsWith("top") ? 0 : anchor.startsWith("bottom") ? 1 : 0.5;
  return { x, y };
}

/**
 * The layout of a signature on the photo — in percent of the photo size.
 *
 * The function mirrors `engine::signature::signature_rect` of the Rust
 * backend one to one, therefore the drag handle of the preview sits exactly
 * where the engine stamps the PNG.
 */
export interface SignatureLayout {
  /** The width of the signature in percent of the photo width. */
  width: number;
  /** The height of the signature in percent of the photo height. */
  height: number;
  /** The left edge of the signature in percent of the photo width. */
  left: number;
  /** The top edge of the signature in percent of the photo height. */
  top: number;
}

/**
 * Computes the layout of a signature.
 *
 * The width of the signature is a percentage of the *short edge* of the photo
 * (the engine sizes it the very same way), therefore the preview stays in
 * sync with the exported photo.
 *
 * @param spec The signature.
 * @param photoRatio The aspect ratio (width / height) of the photo.
 * @param pngRatio The aspect ratio (width / height) of the PNG.
 * @param offset The live drag offset (in percent), overrides the stored one.
 */
export function signatureLayout(
  spec: SignatureSpec,
  photoRatio: number,
  pngRatio: number,
  offset?: { x: number; y: number },
): SignatureLayout {
  const safePhotoRatio = photoRatio > 0 ? photoRatio : 1;
  const safePngRatio = pngRatio > 0 ? pngRatio : 1;

  // The photo is rendered with a width of 100 "units"; its height is
  // `100 / photoRatio`. The short edge is therefore `min(100, 100 / ratio)`.
  const shortEdge = Math.min(100, 100 / safePhotoRatio);

  // The width of the signature in percent of the photo width. The absolute
  // mode is expressed in pixels, therefore it needs the width of the photo —
  // the preview only knows the aspect ratio, so the pixels are converted
  // against a nominal width of 1000px.
  let width: number;
  if (spec.size_mode === "absolute") {
    width = (spec.width / 1000) * 100;
  } else {
    width = (shortEdge * Math.min(100, Math.max(0, spec.width))) / 100;
  }

  // The signature must not be taller than the photo.
  const maxWidth = (100 / safePhotoRatio) * safePngRatio;
  width = Math.min(width, maxWidth);
  const height = (width * safePhotoRatio) / safePngRatio;

  const anchor = anchorRatio(spec.anchor);
  // The margins are percentages of the photo size as well.
  const marginX = anchor.x === 0.5 ? 0 : (1 - 2 * anchor.x) * spec.margin_x;
  const marginY = anchor.y === 0.5 ? 0 : (1 - 2 * anchor.y) * spec.margin_y;

  const baseX = (100 - width) * anchor.x + marginX;
  const baseY = (100 - height) * anchor.y + marginY;

  const dx = offset ? offset.x : spec.offset_x;
  const dy = offset ? offset.y : spec.offset_y;

  const clamp = (value: number, max: number) => Math.max(0, Math.min(max, value));

  return {
    width,
    height,
    left: clamp(baseX + dx, 100 - width),
    top: clamp(baseY + dy, 100 - height),
  };
}

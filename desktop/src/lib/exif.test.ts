/**
 * Unit tests of the EXIF summary — the frontend only has to know how to read
 * the many spellings the backends use.
 */
import { describe, expect, it } from "vitest";

import { summarizeExif } from "./exif";

describe("summarizeExif", () => {
  it("returns an empty summary for a missing dictionary", () => {
    for (const raw of [null, undefined]) {
      const summary = summarizeExif(raw);
      expect(summary.camera).toBe("");
      expect(summary.lens).toBe("");
      expect(summary.focalLength).toBe("");
      expect(summary.aperture).toBe("");
      expect(summary.shutter).toBe("");
      expect(summary.iso).toBe("");
      expect(summary.capturedAt).toBe("");
      expect(summary.raw).toEqual({});
    }
  });

  it("joins make and model into the camera", () => {
    const summary = summarizeExif({ Make: "NIKON CORPORATION", Model: "NIKON D850" });
    expect(summary.camera).toBe("NIKON CORPORATION NIKON D850");
  });

  it("does not repeat an identical make and model", () => {
    const summary = summarizeExif({ Make: "Canon", Model: "Canon" });
    expect(summary.camera).toBe("Canon");
  });

  it("reads the keys case insensitively and ignores the separators", () => {
    const summary = summarizeExif({
      "camera make": "FUJIFILM",
      "Camera Model Name": "X-T5",
    });
    expect(summary.camera).toBe("FUJIFILM X-T5");
  });

  it("reads the lens and trims it", () => {
    const summary = summarizeExif({ LensModel: "  XF 35mm F1.4 R  " });
    expect(summary.lens).toBe("XF 35mm F1.4 R");
  });

  it("formats the focal length in millimetres", () => {
    expect(summarizeExif({ FocalLength: "35.5 mm" }).focalLength).toBe("35.5 mm");
    expect(summarizeExif({ FocalLength: "35" }).focalLength).toBe("35 mm");
  });

  it("formats the aperture", () => {
    expect(summarizeExif({ FNumber: "f/2.8" }).aperture).toBe("f/2.8");
    expect(summarizeExif({ FNumber: "4" }).aperture).toBe("f/4");
  });

  it("formats a short shutter speed as a fraction", () => {
    expect(summarizeExif({ ExposureTime: "0.005" }).shutter).toBe("1/200 s");
    expect(summarizeExif({ ExposureTime: "0.004" }).shutter).toBe("1/250 s");
  });

  it("formats a long shutter speed in seconds", () => {
    expect(summarizeExif({ ExposureTime: "2" }).shutter).toBe("2 s");
  });

  it("formats the ISO", () => {
    expect(summarizeExif({ ISOSpeedRatings: "400" }).iso).toBe("ISO 400");
    expect(summarizeExif({ ISO: "6400" }).iso).toBe("ISO 6400");
  });

  it("normalises the capture date", () => {
    expect(summarizeExif({ DateTimeOriginal: "2024:05:03 18:22:41" }).capturedAt).toBe(
      "2024-05-03 18:22:41",
    );
    expect(summarizeExif({ CreateDate: "2024-05-03 18:22:41" }).capturedAt).toBe(
      "2024-05-03 18:22:41",
    );
  });

  it("keeps the raw dictionary around", () => {
    const raw = { Make: "SONY", Model: "ILCE-7M4" };
    expect(summarizeExif(raw).raw).toBe(raw);
  });

  it("survives a dictionary without any known key", () => {
    const summary = summarizeExif({ SomethingElse: "value" });
    expect(summary.camera).toBe("");
    expect(summary.focalLength).toBe("");
  });
});

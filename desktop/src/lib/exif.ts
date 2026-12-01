/**
 * Best-effort extraction of the interesting EXIF fields.
 *
 * The backend returns the raw EXIF dictionary, whose keys depend on the
 * camera manufacturer. The helpers below look the values up case
 * insensitively and tolerate the many different spellings.
 */

export interface ExifSummary {
  camera: string;
  lens: string;
  focalLength: string;
  aperture: string;
  shutter: string;
  iso: string;
  capturedAt: string;
  raw: Record<string, string>;
}

const EMPTY_SUMMARY: ExifSummary = {
  camera: "",
  lens: "",
  focalLength: "",
  aperture: "",
  shutter: "",
  iso: "",
  capturedAt: "",
  raw: {},
};

function lookup(
  raw: Record<string, string>,
  candidates: string[],
): string | undefined {
  const normalized = new Map<string, string>();
  for (const [key, value] of Object.entries(raw)) {
    normalized.set(key.toLowerCase().replace(/[\s_-]/g, ""), value);
  }
  for (const candidate of candidates) {
    const value = normalized.get(candidate.toLowerCase().replace(/[\s_-]/g, ""));
    if (value !== undefined && value !== "") return value;
  }
  return undefined;
}

function firstNumber(value: string | undefined): number | undefined {
  if (!value) return undefined;
  const match = value.match(/-?\d+(?:\.\d+)?/);
  if (!match) return undefined;
  const parsed = Number(match[0]);
  return Number.isFinite(parsed) ? parsed : undefined;
}

function formatFocalLength(value: string | undefined): string {
  const parsed = firstNumber(value);
  if (parsed === undefined) return value?.trim() ?? "";
  return `${Number(parsed.toFixed(1))} mm`;
}

function formatAperture(value: string | undefined): string {
  const parsed = firstNumber(value);
  if (parsed === undefined) return value?.trim() ?? "";
  return `f/${Number(parsed.toFixed(1))}`;
}

function formatShutter(value: string | undefined): string {
  const parsed = firstNumber(value);
  if (parsed === undefined) return value?.trim() ?? "";
  if (parsed >= 1) return `${Number(parsed.toFixed(1))} s`;
  return `1/${Math.round(1 / parsed)} s`;
}

function formatIso(value: string | undefined): string {
  const parsed = firstNumber(value);
  if (parsed === undefined) return value?.trim() ?? "";
  return `ISO ${Math.round(parsed)}`;
}

function formatCapturedAt(value: string | undefined): string {
  if (!value) return "";
  // "2024:05:03 18:22:41" -> "2024-05-03 18:22:41"
  const iso = value.trim().replace(/^(\d{4}):(\d{2}):(\d{2})/, "$1-$2-$3");
  return iso;
}

/** Summarises the raw EXIF dictionary returned by the backend. */
export function summarizeExif(raw: Record<string, string> | null | undefined): ExifSummary {
  if (!raw || typeof raw !== "object") return EMPTY_SUMMARY;

  const make = lookup(raw, ["Make", "CameraMake"]);
  const model = lookup(raw, ["Model", "CameraModelName", "CameraModel"]);
  const camera = [make, model]
    .filter((part): part is string => Boolean(part))
    .filter((part, index, list) => list.indexOf(part) === index)
    .join(" ");

  return {
    camera,
    lens: (
      lookup(raw, [
        "LensModel",
        "Lens",
        "LensMake",
        "LensInfo",
        "LensSpecification",
      ]) ?? ""
    ).trim(),
    focalLength: formatFocalLength(
      lookup(raw, ["FocalLength", "FocalLengthIn35mmFilm", "FocalLength35efl"]),
    ),
    aperture: formatAperture(
      lookup(raw, ["FNumber", "ApertureValue", "Aperture", "MaxApertureValue"]),
    ),
    shutter: formatShutter(
      lookup(raw, [
        "ExposureTime",
        "ShutterSpeedValue",
        "ShutterSpeed",
        "ExposureProgram",
      ]),
    ),
    iso: formatIso(
      lookup(raw, ["ISOSpeedRatings", "PhotographicSensitivity", "ISO", "ISOSpeed"]),
    ),
    capturedAt: formatCapturedAt(
      lookup(raw, [
        "DateTimeOriginal",
        "CreateDate",
        "DateTime",
        "DateTimeDigitized",
      ]),
    ),
    raw,
  };
}

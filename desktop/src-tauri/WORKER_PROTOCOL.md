# The native image engine

The desktop shell (`desktop/src-tauri`) implements the complete image
processing pipeline in **Rust**. There is no Python sidecar and no external
worker process any more — the Tauri commands call the engine directly.

```
┌────────────────────────────┐        in process calls        ┌────────────────────┐
│  React frontend (webview)  │  ───────────────────────────▶  │  Rust engine       │
│                            │                                 │  (src/engine)      │
│                            │  ◀───────────────────────────  │                    │
└────────────────────────────┘        process:event          └────────────────────┘
```

## The modules

| Module               | Responsibility                                              |
| -------------------- | ----------------------------------------------------------- |
| `engine/mod.rs`      | The `Engine` facade: previews, thumbnails, batches           |
| `engine/color.rs`    | Colour parsing (`processor.core._parse_color`)               |
| `engine/image.rs`    | The drawing primitives (paste, crop, resize, blur)           |
| `engine/exif.rs`     | EXIF extraction (`exiftool` or the pure Rust fallback)       |
| `engine/fonts.rs`    | Font loading and text rendering                             |
| `engine/io.rs`       | Loading, saving and the on-disk caches                      |
| `engine/template.rs` | The Jinja2 environment and the style overrides               |
| `engine/pipeline.rs` | The processing pipeline (`processor.core.start_process`)     |
| `engine/filters.rs`  | The ten filters                                              |
| `engine/generators.rs` | The five generators                                         |
| `engine/mergers.rs`  | The two mergers                                              |

## Commands

Every command uses snake_case arguments (`#[tauri::command(rename_all =
"snake_case")]`), the IPC contract did not change.

| Command                   | Arguments                | Result                                   |
| ------------------------- | ------------------------ | ---------------------------------------- |
| `preview_image`           | `path`                   | `{ resolved_path, is_converted }`        |
| `get_image_exif`          | `path`                   | `{ "ISO": "100", … }`                    |
| `render_watermark_preview`| `payload`                | `{ resolved_path, is_converted }`        |
| `get_thumbnail`           | `path`                   | `{ resolved_path, is_converted }`        |
| `start_process`           | `payload`                | `"batch-…"`                              |
| `cancel_process`          | `batch_id` (optional)    | `null`                                   |

## Events

A running batch reports its progress with the `process:event` event:

```json
{ "id": "batch-1", "type": "start",    "total": 12 }
{ "id": "batch-1", "type": "progress", "total": 12, "processed": 1, "success": 1,
  "skipped": 0, "failure": 0, "percent": 8, "current": "a.jpg",
  "status": "success", "output_path": "/out/a.jpg", "error": null }
{ "id": "batch-1", "type": "complete", "total": 12, "processed": 12,
  "success": 11, "skipped": 1, "failure": 0, "percent": 100, "cancelled": false }
```

A failure of the whole batch is reported with `"type": "error"`.

## Cancellation

`cancel_process` flips the `AtomicBool` of the batch. Every file that is
still queued is skipped, the batch reports `cancelled: true` and the files
that were already processed stay untouched.

## EXIF

The engine uses `exiftool` when it can be found (the `SEMI_UTILS_EXIFTOOL_PATH`
environment variable, the bundled `exiftool` folder or the `PATH`). When the
tool is missing, a pure Rust implementation (`kamadak-exif`) takes over, so
the application also works without `exiftool`. Both variants return the same
keys (`CameraModelName`, `FocalLengthIn35mmFormat`, `AperatureValue`,
`FNumber`, `ShutterSpeed`, `ISO`, `LensModel`, `DateTimeOriginal`,
`ImageWidth`, `ImageHeight`, `Make`, …).

## HEIC

HEIC / HEIF images are converted with the `sips` tool of macOS. On every
other platform the engine returns a clear error message.

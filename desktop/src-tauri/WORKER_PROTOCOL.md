# Worker protocol (NDJSON over stdin/stdout)

The desktop shell (`desktop/src-tauri`) does not implement the image processing
itself — a long running Python process (*worker*) does the heavy lifting
(watermarking, EXIF extraction, HEIC conversion).

The worker is started by the Rust backend and speaks **NDJSON**: one JSON
object per line.

```
┌────────────────────────────┐        stdin (requests)        ┌──────────────┐
│  Rust backend (Tauri)      │  ───────────────────────────▶  │ Python worker │
│                            │                                 │              │
│                            │  ◀───────────────────────────  │              │
└────────────────────────────┘        stdout (responses/events)└──────────────┘
```

* **Development** (`cargo tauri dev`): the worker is started with the Python
  interpreter of the repository — `<repo>/.venv/bin/python`, `uv run python`
  or `python3` — and runs `<repo>/worker.py`.
* **Release**: the bundled sidecar `semi-utils-worker` is started. It is built
  by `node desktop/scripts/build-sidecar.mjs` and copied to
  `desktop/src-tauri/binaries/semi-utils-worker-<target-triple>`.

## Command line arguments

| Argument            | Development                        | Release                              |
| ------------------- | ---------------------------------- | ------------------------------------ |
| `--data-dir`        | `<repo>/config`                    | `<app data dir>/config`              |
| `--resource-dir`    | `<repo>/config`                    | `<resource dir>/config`              |
| `--log-dir`         | `<repo>/logs`                      | `<app log dir>`                      |
| `--exiftool-path`   | –                                  | `<resource dir>/exiftool/exiftool`   |

`--data-dir` and `--resource-dir` both point at a directory that contains
`config.ini` and a `templates/` folder:

* `--data-dir` — the *writable* configuration of the running application.
* `--resource-dir` — the read-only defaults that are shipped with the app
  (fonts, logos, default templates).

`--exiftool-path` is only passed when the bundled `exiftool` executable
exists (release builds only).

## Requests

Every request is a single JSON object with a unique numeric `id`:

```json
{"id": 1, "method": "process_batch", "params": {}}
```

| Method          | Params                                                                   | Result                                   |
| --------------- | ------------------------------------------------------------------------ | ---------------------------------------- |
| `process_batch` | `batch_id`, `files`, `input_folder`, `output_folder`, `template_name`, `override_existed`, `quality`, `subsampling` | `{ "batch_id": "batch-…", "total": 12 }` |
| `cancel`        | `batch_id` (may be `null`)                                              | `{ "cancelled": true }`                   |
| `preview_heic`  | `path`, `cache_dir`                                                      | `{ "path": "/abs/converted.jpg" }`       |
| `get_exif`      | `path`                                                                   | `{ "ISO": "100", … }`                    |

## Responses

A response always carries the `id` of the request:

```json
{"id": 1, "type": "result", "result": {"batch_id": "batch-1", "total": 12}}
{"id": 1, "type": "error", "error": "boom"}
```

`error` may be a string or an object with a `message` field.

## Events

Events do **not** carry an `id`; they are forwarded to the webview as the
Tauri event `process:event`:

```json
{"type": "start", "data": {"total": 12, "message": "开始处理 12 个文件…"}}
{"type": "progress", "data": {"processed": 3, "success": 3, "current": "a.jpg"}}
{"type": "complete", "data": {"processed": 12, "success": 11, "skipped": 1}}
{"type": "error", "data": {"message": "boom"}}
```

Supported event types: `start`, `progress`, `complete`, `error`.

The payload that reaches the webview contains the `type`, the original `data`
object **and** all fields of `data` inlined at the top level, so both

```js
payload.data.processed
payload.processed
```

work.

## Tauri commands (webview → backend)

All commands use **snake_case** arguments, e.g.
`invoke('scan_file_trees', { input_folder, output_folder, suffixes })`.

| Command                  | Arguments                                  | Result                     |
| ------------------------ | ------------------------------------------ | -------------------------- |
| `get_config`             | –                                          | `AppConfigResponse`        |
| `save_config`            | `payload`                                  | `null`                     |
| `list_templates`         | –                                          | `string[]`                 |
| `get_template`           | `template_name`                            | `string`                   |
| `create_template`        | `template_name`, `content`                 | `null`                     |
| `delete_template`        | `template_name`                            | `null`                     |
| `scan_file_trees`        | `input_folder`, `output_folder`, `suffixes`| `FileTreesResponse`        |
| `pick_folder`            | `default_path`                             | `string \| null`           |
| `reveal_in_file_manager` | `path`                                     | `null`                     |
| `preview_image`          | `path`                                     | `PreviewImageResponse`     |
| `get_image_exif`         | `path`                                     | `object`                   |
| `start_process`          | `payload`                                  | `string` (batch id)        |
| `cancel_process`         | `batch_id`                                 | `null`                     |

### `AppConfigResponse`

```json
{
  "input_folder": "./input",
  "output_folder": "./output",
  "override_existed": false,
  "quality": 90,
  "subsampling": 2,
  "supported_file_suffixes": ".jpeg,.jpg,.png,.heic",
  "template_name": "标准水印",
  "template": "…",
  "templates": ["标准水印", "背景模糊"],
  "app_version": "2.1.5"
}
```

### `SaveConfigPayload`

```json
{
  "input_folder": "./input",
  "output_folder": "./output",
  "override_existed": false,
  "quality": 90,
  "template_name": "标准水印",
  "template": "…"
}
```

### `StartProcessPayload`

```json
{
  "files": ["/abs/a.jpg"],
  "input_folder": "/abs/input",
  "output_folder": "/abs/output",
  "template_name": "标准水印",
  "override_existed": false,
  "quality": 90,
  "subsampling": 2
}
```

### `FileTreesResponse`

```json
{
  "input_files": [
    { "label": "subdir", "value": "/abs/path/subdir", "is_file": false, "children": [] }
  ],
  "output_files": []
}
```

Folders carry a `children` array, files do not.

### `PreviewImageResponse`

```json
{ "resolved_path": "/abs/path/to/image.jpg", "is_converted": false }
```

HEIC/HEIF images are converted by the worker (`preview_heic`) and the response
contains the path of the converted JPEG (`is_converted: true`).

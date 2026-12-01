# Semi-Utils Pro — Tauri v2 backend

Rust backend of the Semi-Utils Pro desktop application. It exposes the IPC
contract to the React frontend and manages the Python worker that does the
image processing.

## Layout

| Path                | Content                                                             |
| ------------------- | ------------------------------------------------------------------- |
| `src/lib.rs`        | Builder, plugin registration, command handler, shutdown handling     |
| `src/ini.rs`        | Minimal INI reader/writer (compatible with Python's `configparser`)  |
| `src/commands/`     | The Tauri commands (config, templates, files, paths, worker)         |
| `capabilities/`     | Permissions of the main window                                       |
| `icons/`            | Application icons (generated from `static/logo.ico`)                |
| `binaries/`         | The bundled sidecar (created by `desktop/scripts/build-sidecar.mjs`) |
| `resources/exiftool`| The `exiftool` executable (downloaded by the CI pipeline)           |

## Commands

| Command                  | Arguments                                   | Result                  |
| ------------------------ | ------------------------------------------- | ----------------------- |
| `get_config`             | –                                           | `AppConfigResponse`     |
| `save_config`            | `payload`                                   | `null`                  |
| `list_templates`         | –                                           | `string[]`              |
| `get_template`           | `template_name`                             | `string`                |
| `create_template`        | `template_name`, `content`                  | `null`                  |
| `delete_template`        | `template_name`                             | `null`                  |
| `scan_file_trees`        | `input_folder`, `output_folder`, `suffixes` | `FileTreesResponse`     |
| `pick_folder`            | `default_path`                              | `string \| null`        |
| `reveal_in_file_manager` | `path`                                      | `null`                  |
| `preview_image`          | `path`                                      | `PreviewImageResponse`  |
| `get_image_exif`         | `path`                                      | `object`                |
| `start_process`          | `payload`                                   | `string` (batch id)     |
| `cancel_process`         | `batch_id`                                  | `null`                  |

All arguments use **snake_case**. The full contract (including the payload
shapes and the NDJSON protocol of the Python worker) is documented in
[`WORKER_PROTOCOL.md`](./WORKER_PROTOCOL.md).

## Development

```bash
# 1. build the Python sidecar (only needed for release builds)
node ../scripts/build-sidecar.mjs

# 2. run the tests of the backend
cargo test

# 3. start the application (from the `desktop` folder)
pnpm tauri dev
```

In development mode the backend uses `<repo>/config` for the configuration and
the templates, so changes are picked up immediately. The Python worker is
started with the interpreter of the repository (`.venv/bin/python`,
`uv run python` or `python3`) and runs `<repo>/worker.py`.

## Release

```bash
cd desktop
pnpm tauri build
```

The bundles are written to `desktop/src-tauri/target/release/bundle/`.

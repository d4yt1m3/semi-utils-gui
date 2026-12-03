# Semi-Utils Pro — Tauri v2 backend

Rust backend of the Semi-Utils Pro desktop application. It exposes the IPC
contract to the React frontend and implements the complete image processing
pipeline in **native Rust** — there is no Python sidecar any more.

## Layout

| Path                 | Content                                                             |
| -------------------- | ------------------------------------------------------------------- |
| `src/lib.rs`         | Builder, plugin registration, command handler, shutdown handling     |
| `src/ini.rs`         | Minimal INI reader/writer (compatible with Python's `configparser`)  |
| `src/commands/`      | The Tauri commands (config, templates, files, paths)                 |
| `src/engine/`        | The image processing engine (see [`WORKER_PROTOCOL.md`](./WORKER_PROTOCOL.md)) |
| `capabilities/`      | Permissions of the main window                                       |
| `icons/`             | Application icons (generated from `static/logo.ico`)                |
| `resources/exiftool` | The `exiftool` executable (downloaded by the CI pipeline)           |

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
| `pick_files`             | `default_path`                              | `string[]`              |
| `expand_import_paths`    | `paths`, `suffixes`                         | `PhotoEntry[]`          |
| `reveal_in_file_manager` | `path`                                      | `null`                  |
| `preview_image`          | `path`                                      | `PreviewImageResponse`  |
| `get_image_exif`         | `path`                                      | `object`                |
| `render_watermark_preview` | `payload`                                 | `PreviewImageResponse`  |
| `get_thumbnail`          | `path`                                      | `PreviewImageResponse`  |
| `start_process`          | `payload`                                   | `string` (batch id)     |
| `cancel_process`         | `batch_id`                                  | `null`                  |

All arguments use **snake_case**. The full contract (including the payload
shapes and the events of the batch engine) is documented in
[`WORKER_PROTOCOL.md`](./WORKER_PROTOCOL.md).

## Development

```bash
# 1. run the tests of the backend
cargo test

# 2. start the application (from the `desktop` folder)
pnpm dlx @tauri-apps/cli@2 dev
```

In development mode the backend uses `<repo>/config` for the configuration and
the templates, so changes are picked up immediately.

## Release

```bash
cd desktop
pnpm tauri build
```

The bundles are written to `desktop/src-tauri/target/release/bundle/`.

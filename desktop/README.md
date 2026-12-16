# Semi-Utils Pro — Desktop Frontend

React 19 + Vite + TypeScript + Tailwind CSS v4 + shadcn/ui desktop frontend for
Semi-Utils Pro. It talks to the Rust backend in `desktop/src-tauri` over the
Tauri IPC bridge.

The UI is a **photo watermark studio workbench** in the spirit of Lightroom /
Pixelmator Pro: a live preview canvas in the center, a filmstrip of the
imported photos at the bottom and an inspector panel on the right.

## Development

```sh
pnpm install
pnpm dev         # Vite dev server on http://localhost:1420
pnpm typecheck   # tsc --noEmit
pnpm test        # Vitest + Testing Library (126 test cases)
pnpm test:watch  # Vitest in watch mode
pnpm build       # type-check (tsc --noEmit) + production build into dist/
pnpm preview     # serve the production build
```

The commands above only cover the frontend. To run the whole desktop app
(Tauri shell + Rust engine), use the Tauri CLI from the `desktop` folder:

```sh
pnpm dlx @tauri-apps/cli@2 dev
```

`pnpm-workspace.yaml` only carries pnpm settings (`allowBuilds` for esbuild);
it is required by pnpm v12 to run esbuild's postinstall script.

## Workbench layout

```
┌──────────────────────────────────────────────────────────────────────┐
│ Top toolbar (48px) — import · active photo · compare · export CTA    │
├───────────────────────────────────────────────┬──────────────────────┤
│                                               │  Inspector          │
│  Live watermark preview canvas                │  模板 调整 导出 信息 │
│  · 正在渲染预览... indicator                  │  template gallery    │
│  · 原图 / 水印效果 badge                      │  quick tweaks        │
│  · floating EXIF pill                        │  template source     │
│  · export progress banner                    │  output settings     │
├───────────────────────────────────────────────┤                      │
│  Filmstrip (144px) — thumbnails · selection   │                      │
└───────────────────────────────────────────────┴──────────────────────┘
```

* **Dark studio** is the default theme on the first launch (photos keep their
  colors); the choice is persisted in `localStorage` and can be toggled in the
  header.
* There is **no "edit / save" mode** — every parameter change is applied
  immediately and persisted automatically with a subtle `已自动保存` /
  `保存中...` indicator. The watermark tweaks ("样式微调") and the per-template
  fine settings live in two versioned `localStorage` documents, so they
  survive a restart; a reset clears the stored entry right away.
* Hold `Space` (or hold the **按住看原图** button) to compare the original
  photo with the rendered watermark. `←` / `→` step through the filmstrip.
* Photos, folders and files can be dropped anywhere on the window — the native
  drag & drop overlay appears while dragging.
* The gallery shows nine presets under 内置, with 收藏 and 自定义 alongside.
  Open 调整 to edit the selected template. The camera templates let you pick
  a body manually or use automatic EXIF matching.
* Selection actions and arrow navigation apply to the filtered filmstrip.
  Export includes every checked photo, including checked photos outside the filter.

## Architecture

```
src/
  App.tsx                     studio shell, shortcuts, drag & drop, export
  main.tsx                    React root + ThemeProvider + TooltipProvider
  index.css                   Tailwind v4 studio theme (zinc surfaces, sky accent)
  components/
    layout/top-toolbar.tsx    identity, import, active photo, compare, export CTA
    stage/preview-canvas.tsx  live preview, badges, EXIF pill, empty state
    stage/filmstrip.tsx       lazy thumbnails, selection, search, hover actions
    stage/export-banner.tsx   batch progress banner with the 4 counters
    stage/drop-overlay.tsx    full-window drag & drop overlay
    inspector/inspector-panel.tsx   模板 / 调整 / 导出 / 信息 tabs
    inspector/template-gallery.tsx  visual template cards (2 columns)
    inspector/template-settings.tsx per-template fine settings (text / visual)
    inspector/style-tweaks.tsx     圆角 / 阴影 / 背景模糊 / 自定义文案 / EXIF
    inspector/signature-settings.tsx PNG signature placement (anchor, size, opacity)
    inspector/postcard-settings.tsx 明信片标志素材、位置与文字位置
    inspector/export-settings.tsx   输出目录 / 质量 / 子采样 / 覆盖
    inspector/photo-info.tsx        EXIF / 色板信息
    template-editor.tsx       CodeMirror 6 JSON editor
    template-source-dialog.tsx spacious template source drawer
    settings.tsx              theme + app update (check / install / releases)
    dialogs.tsx               prompt + confirmation dialogs
    theme-provider.tsx        light / dark / system theme persisted in localStorage
    ui/                       shadcn/ui primitives (Radix based)
  hooks/
    use-config.ts             config + debounced auto-save + template CRUD
    use-library.ts            imported photos, selection, search, export marks
    use-photo-preview.ts      debounced, race-safe live watermark preview
    use-process.ts            batch export lifecycle & `process:event` stream
    use-style-overrides.ts    persisted global / per-photo watermark tweaks
    use-template-settings.ts  persisted per-template fine settings
    use-signatures.ts         PNG signatures and their placement sidecars
  lib/
    types.ts                  Rust payload types (snake_case, 1:1 with the backend)
    tauri.ts                  guarded IPC wrappers
    templates.ts              bundled template preview mapping + categories
    style-overrides-store.ts  pure parse / serialize / prune of the tweaks
    process-events.ts         pure reducer of the export progress events
    style-schema.ts           generated per-template tweak schema
    exif.ts                   EXIF summarisation for the floating pill
    signatures.ts             signature anchors, sizing and layout helpers
    utils.ts                  `cn` helper
  test/
    setup.ts                  Vitest setup (jsdom, testing-library cleanup)
  # Vitest test files
  components/inspector/template-gallery.test.tsx  gallery categorisation & cards
  components/stage/export-banner.test.tsx          export counters & failure details
  components/settings.test.tsx                    startup and manual update checks
  hooks/use-style-overrides.test.ts                debounced persistence & reset hook
  lib/exif.test.ts                                 EXIF summarisation
  lib/process-events.test.ts                       export event reducer & report
  lib/signatures.test.ts                           signature helpers
  lib/studio-filters.test.ts                        studio filters
  lib/studio-preferences.test.ts                    persisted studio preferences
  lib/style-overrides-store.test.ts                storage parse / serialize / prune
  lib/templates.test.ts                            template categories & previews
public/previews/              rendered previews of the 36 bundled templates (35 JPEG)
vitest.config.ts              Vitest configuration (node env, jsdom per file)
```

## Tauri IPC contract

All backend calls live in `src/lib/tauri.ts` and mirror the Rust commands
exactly. The Rust commands use `#[tauri::command(rename_all = "snake_case")]`,
so **the arguments are snake_case as well**. The table lists every command
registered in `desktop/src-tauri/src/lib.rs`.

### Configuration and templates

| Command | Arguments | Returns |
| --- | --- | --- |
| `get_config` | — | `AppConfigResponse` |
| `save_config` | `{ payload }` | — |
| `list_templates` | — | `string[]` |
| `get_template` | `{ template_name }` | `string` |
| `create_template` | `{ template_name, content }` | — |
| `delete_template` | `{ template_name }` | — |
| `list_system_fonts` | — | `SystemFont[]` (`{ id, label }`) |

`get_config` returns
`{ input_folder, output_folder, override_existed, quality, subsampling, supported_file_suffixes, template_name, template, templates, app_version }`
and `save_config` accepts
`{ input_folder, output_folder, override_existed, quality, subsampling?, template_name, template }`.

### Files, folders and previews

| Command | Arguments | Returns |
| --- | --- | --- |
| `scan_file_trees` | `{ input_folder, output_folder, suffixes? }` | `{ input_files, output_files }` (`FileTreeNode[]`) |
| `pick_folder` | `{ default_path? }` | `string \| null` |
| `pick_files` | `{ default_path? }` | `string[]` |
| `expand_import_paths` | `{ paths, suffixes? }` | `PhotoEntry[]` |
| `reveal_in_file_manager` | `{ path }` | — |
| `preview_image` | `{ path }` | `{ resolved_path, is_converted }` |
| `render_watermark_preview` | `{ payload }` | `{ resolved_path, is_converted }` |
| `get_thumbnail` | `{ path }` | `{ resolved_path, is_converted }` |
| `get_image_exif` | `{ path }` | `Record<string, string>` |
| `analyze_photo_palette` | `{ path }` | `PhotoPalette` (`{ colors, adaptive_bg, suggested_fg, suggested_muted }`) |

`render_watermark_preview` accepts
`{ path, template_name?, template_content?, style_overrides?, max_size? }`.
`scan_file_trees` is registered on the Rust side but is not called by the
frontend yet.

### Signatures and postcard emblems

| Command | Arguments | Returns |
| --- | --- | --- |
| `list_signatures` | — | `{ signatures, signatures_dir, builtin_ids }` |
| `get_signature` | `{ signature_id }` | `SignatureSpec` |
| `save_signature` | `{ signature_id, spec }` | `SignatureSpec` |
| `delete_signature` | `{ signature_id }` | — |
| `import_signature_png` | `{ payload }` | `SignatureSpec` |
| `pick_signature_image` | `{ default_path? }` | `string \| null` |
| `get_signature_png` | `{ signature_id }` | `string` (absolute path of the PNG) |
| `verify_signature` | `{ signature_id }` | `{ id, ok, width, height, error }` |
| `reset_signature` | `{ signature_id }` | `SignatureSpec` |
| `list_postcard_emblems` | — | `PostcardEmblem[]` (`{ id, name }`) |
| `pick_postcard_emblem` | — | `PostcardEmblem \| null` |

`import_signature_png` accepts `{ path, id?, name? }`.

### Batch export and updates

| Command | Arguments | Returns |
| --- | --- | --- |
| `start_process` | `{ payload }` | `string` (batch id) |
| `cancel_process` | `{ batch_id? }` | — |
| `check_app_update` | — | `AvailableUpdate \| null` (`{ version, notes, canInstall }`) |
| `open_app_releases` | `{ version? }` | — |
| `install_app_update` | `{ version, progress }` (`progress` is a Tauri `Channel`) | — |
| `process:event` | event listener | `ProcessEvent` |

`start_process` accepts
`{ files, input_folder, output_folder, template_name, override_existed, quality, subsampling, style_overrides?, per_photo_overrides? }`.
The three update commands are invoked directly from `src/components/settings.tsx`
with `invoke()` (they are not wrapped in `src/lib/tauri.ts`);
`install_app_update` only installs on Windows — every other platform is told to
download the update from GitHub.

The batch progress is streamed with the `process:event` event, whose payload is
`{ id, type, total?, processed?, success?, skipped?, failure?, percent?, current?, status?, output_path?, error?, cancelled? }`.

## Browser fallback

`isTauriRuntime()` detects the webview. Every command wrapper refuses to run
outside Tauri, so opening the built bundle in a normal browser shows an empty
but fully working shell instead of crashing.

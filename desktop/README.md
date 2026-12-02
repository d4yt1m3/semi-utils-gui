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
pnpm dev      # Vite dev server on http://localhost:1420
pnpm build    # type-check (tsc --noEmit) + production build into dist/
pnpm preview  # serve the production build
```

`pnpm-workspace.yaml` only carries pnpm settings (`allowBuilds` for esbuild);
it is required by pnpm v12 to run esbuild's postinstall script.

## Workbench layout

```
┌──────────────────────────────────────────────────────────────────────┐
│ Top toolbar (48px) — import · active photo · compare · export CTA    │
├───────────────────────────────────────────────┬──────────────────────┤
│                                               │  Inspector (340px)   │
│  Live watermark preview canvas                │  ┌ 样式 │ 导出 ┐     │
│  · 正在渲染预览... indicator                  │  template gallery    │
│  · 原图 / 水印效果 badge                      │  quick tweaks        │
│  · floating EXIF pill                        │  template source     │
│  · export progress banner                    │  output settings     │
├───────────────────────────────────────────────┤                      │
│  Filmstrip (128px) — thumbnails · selection   │                      │
└───────────────────────────────────────────────┴──────────────────────┘
```

* **Dark studio** is the default theme on the first launch (photos keep their
  colors); the choice is persisted in `localStorage` and can be toggled in the
  header.
* There is **no "edit / save" mode** — every parameter change is applied
  immediately and persisted automatically (debounced, 350 ms) with a subtle
  `已自动保存` / `保存中...` indicator.
* Hold `Space` (or hold the **按住对比原图** button) to compare the original
  photo with the rendered watermark. `←` / `→` step through the filmstrip.
* Photos, folders and files can be dropped anywhere on the window — the native
  drag & drop overlay appears while dragging.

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
    inspector/inspector-panel.tsx   segmented 样式 / 导出 tabs
    inspector/template-gallery.tsx  visual template cards (2 columns)
    inspector/style-tweaks.tsx     圆角 / 阴影 / 背景模糊 / 自定义文案
    inspector/export-settings.tsx   输出目录 / 质量 / 子采样 / 覆盖
    template-editor.tsx       CodeMirror 6 JSON editor
    template-source-dialog.tsx spacious template source drawer
    dialogs.tsx               prompt + confirmation dialogs
    theme-provider.tsx        light / dark / system theme persisted in localStorage
    ui/                       shadcn/ui primitives (Radix based)
  hooks/
    use-config.ts             config + debounced auto-save + template CRUD
    use-library.ts            imported photos, selection, search, export marks
    use-photo-preview.ts      debounced, race-safe live watermark preview
    use-process.ts            batch export lifecycle & `process:event` stream
  lib/
    types.ts                  Rust payload types (snake_case, 1:1 with the backend)
    tauri.ts                  guarded IPC wrappers
    templates.ts              bundled template preview mapping
    exif.ts                   EXIF summarisation for the floating pill
    utils.ts                  `cn` helper
public/previews/              rendered previews of the seven bundled templates
```

## Tauri IPC contract

All backend calls live in `src/lib/tauri.ts` and mirror the Rust commands
exactly. The Rust commands use `#[tauri::command(rename_all = "snake_case")]`,
so **the arguments are snake_case as well**:

| Command | Arguments | Returns |
| --- | --- | --- |
| `get_config` | — | `AppConfigResponse` |
| `save_config` | `{ payload }` | — |
| `get_gpu_info` | — | `GpuInfo` |
| `list_templates` | — | `string[]` |
| `get_template` | `{ template_name }` | `string` |
| `create_template` | `{ template_name, content }` | — |
| `delete_template` | `{ template_name }` | — |
| `pick_folder` | `{ default_path }` | `string \| null` |
| `pick_files` | `{ default_path }` | `string[]` |
| `expand_import_paths` | `{ paths, suffixes }` | `PhotoEntry[]` |
| `reveal_in_file_manager` | `{ path }` | — |
| `preview_image` | `{ path }` | `{ resolved_path, is_converted }` |
| `render_watermark_preview` | `{ payload }` | `{ resolved_path, is_converted }` |
| `get_thumbnail` | `{ path }` | `{ resolved_path, is_converted }` |
| `get_image_exif` | `{ path }` | `Record<string, string>` |
| `start_process` | `{ payload }` | `string` (batch id) |
| `cancel_process` | `{ batch_id }` | — |
| `process:event` | event listener | — |

`save_config` accepts
`{ input_folder, output_folder, override_existed, quality, subsampling?, template_name, template, use_gpu? }`,
`render_watermark_preview` accepts
`{ path, template_name?, template_content?, style_overrides?, max_size? }` and
`start_process` accepts
`{ files, input_folder, output_folder, template_name, override_existed, quality, subsampling, style_overrides? }`.

## GPU acceleration

The engine can delegate the heavy resizing to the GPU (`wgpu` + WGSL compute
shaders, Metal / DX12 / Vulkan).  The switch lives in the **导出** tab of the
inspector (「性能与硬件加速」) and is persisted in the `use_gpu` key of
`config.ini`.

* `engine/gpu/shaders.wgsl` — the compute shaders (`resize_pass`,
  `composite_over`, `shadow_apply_and_composite`, `blur_h`, `blur_v`).  Every
  image is a packed RGBA8 `array<u32>` storage buffer, because the 8192 pixel
  limit of the 2D textures is too small for a 92 megapixel render.
* `engine/gpu/mod.rs` — the lazy context (`OnceLock`), the runtime switch and
  the high level operations.  Every entry point returns `None` when the GPU
  cannot do the job, so the CPU engine (v4) takes over silently.
* The convolution kernel is a bit-exact port of `fast_image_resize` (16 bit
  fixed point coefficients, `i32` accumulation), therefore the GPU produces
  **the very same pixels** as the CPU (mean difference `0.0000 / 255`).

`cargo test --release --test engine benchmark_cpu_vs_gpu -- --nocapture`
renders all nine built-in templates with both engines and prints the
comparison table.

## Browser fallback

`isTauriRuntime()` detects the webview. Every command wrapper refuses to run
outside Tauri, so opening the built bundle in a normal browser shows an empty
but fully working shell instead of crashing.

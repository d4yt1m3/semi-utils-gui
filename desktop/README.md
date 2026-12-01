# Semi-Utils Pro — Desktop Frontend

React 19 + Vite + TypeScript + Tailwind CSS v4 + shadcn/ui desktop frontend for
Semi-Utils Pro. It talks to the Rust backend in `desktop/src-tauri` over the
Tauri IPC bridge.

## Development

```sh
pnpm install
pnpm dev      # Vite dev server on http://localhost:1420
pnpm build    # type-check (tsc --noEmit) + production build into dist/
pnpm preview  # serve the production build
```

`pnpm-workspace.yaml` only carries pnpm settings (`allowBuilds` for esbuild);
it is required by pnpm v12 to run esbuild's postinstall script.

## Architecture

```
src/
  App.tsx                     three-column workspace shell
  main.tsx                    React root + ThemeProvider + TooltipProvider
  index.css                   Tailwind v4 theme + shadcn design tokens
  components/
    layout/header-bar.tsx     app identity, version badge, output folder, theme toggle
    panels/config-panel.tsx   folders, override switch, quality, template management
    panels/file-tree-panel.tsx search + recursive input/output trees
    panels/preview-panel.tsx  image preview + EXIF strip
    panels/process-panel.tsx  batch progress, stats, cancel / open output
    file-tree.tsx             recursive tree with tri-state selection
    template-editor.tsx       CodeMirror 6 JSON editor
    theme-provider.tsx        light / dark / system theme persisted in localStorage
    ui/                       shadcn/ui primitives (Radix based)
  hooks/
    use-config.ts             config draft, dirty tracking, templates
    use-file-trees.ts         scanning + tree filtering helpers
    use-preview.ts            preview + EXIF loading
    use-process.ts            process lifecycle & `process:event` stream
  lib/
    types.ts                  Rust payload types (snake_case, 1:1 with the backend)
    tauri.ts                  guarded IPC wrappers
    utils.ts                  `cn` helper
```

## Tauri IPC contract

All backend calls live in `src/lib/tauri.ts` and mirror the Rust commands
exactly:

| Command | Arguments |
| --- | --- |
| `get_config` | — |
| `save_config` | `{ payload }` |
| `list_templates` | — |
| `get_template` | `{ templateName }` |
| `create_template` | `{ templateName, content }` |
| `delete_template` | `{ templateName }` |
| `scan_file_trees` | `{ inputFolder, outputFolder, suffixes }` |
| `pick_folder` | `{ defaultPath }` |
| `reveal_in_file_manager` | `{ path }` |
| `preview_image` | `{ path }` |
| `get_image_exif` | `{ path }` |
| `start_process` | `{ payload }` |
| `cancel_process` | `{ batchId }` |
| `process:event` | event listener |

Tauri v2 maps camelCase JavaScript argument names onto the snake_case Rust
arguments, which is why `templateName` becomes `template_name` on the Rust
side.

## Browser fallback

`isTauriRuntime()` detects the webview. Every command wrapper refuses to run
outside Tauri, so opening the built bundle in a normal browser shows an empty
but fully working shell instead of crashing.

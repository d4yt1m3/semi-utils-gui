import * as React from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { toast } from "sonner";

import { InspectorPanel } from "@/components/inspector/inspector-panel";
import { TopToolbar } from "@/components/layout/top-toolbar";
import { DropOverlay } from "@/components/stage/drop-overlay";
import { ExportBanner } from "@/components/stage/export-banner";
import { Filmstrip } from "@/components/stage/filmstrip";
import { PreviewCanvas } from "@/components/stage/preview-canvas";
import { Toaster } from "@/components/ui/sonner";
import { useConfig } from "@/hooks/use-config";
import { useLibrary } from "@/hooks/use-library";
import { usePhotoPreview } from "@/hooks/use-photo-preview";
import { useProcess } from "@/hooks/use-process";
import {
  getGpuInfo,
  isTauriRuntime,
  pickFolder,
  revealInFileManager,
} from "@/lib/tauri";
import type { GpuInfo, StyleOverrides } from "@/lib/types";

const DEFAULT_OVERRIDES: StyleOverrides = {};

export default function App() {
  const configApi = useConfig();
  const { config, draft, templates, status } = configApi;

  const library = useLibrary(config?.supported_file_suffixes);
  const processApi = useProcess();

  const [overrides, setOverrides] = React.useState<StyleOverrides>(
    DEFAULT_OVERRIDES,
  );
  const [comparing, setComparing] = React.useState(false);
  const [zoomActual, setZoomActual] = React.useState(false);
  const [dragging, setDragging] = React.useState(false);
  const [gpuInfo, setGpuInfo] = React.useState<GpuInfo | null>(null);

  const activePhoto = library.activePhoto;

  const preview = usePhotoPreview({
    path: activePhoto?.path ?? null,
    templateName: draft.template_name,
    templateContent: draft.template,
    styleOverrides: overrides,
  });

  /* ---------------------------------------------------------------- */
  /* Hardware                                                           */
  /* ---------------------------------------------------------------- */

  React.useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    void getGpuInfo()
      .then((info) => {
        if (!cancelled) setGpuInfo(info);
      })
      .catch(() => {
        // Outside the desktop runtime there simply is no GPU.
        if (!cancelled) setGpuInfo(null);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  /* ---------------------------------------------------------------- */
  /* Native drag & drop                                                */
  /* ---------------------------------------------------------------- */

  React.useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;

    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          setDragging(true);
          return;
        }
        if (payload.type === "leave") {
          setDragging(false);
          return;
        }
        // "drop"
        setDragging(false);
        const paths = payload.paths ?? [];
        if (paths.length > 0) void library.importPaths(paths);
      })
      .then((fn) => {
        if (cancelled) {
          fn();
          return;
        }
        unlisten = fn;
      });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [library.importPaths]);

  /* ---------------------------------------------------------------- */
  /* Keyboard shortcuts                                                */
  /* ---------------------------------------------------------------- */

  React.useEffect(() => {
    const isTyping = (target: EventTarget | null) => {
      if (!(target instanceof HTMLElement)) return false;
      const tag = target.tagName;
      return (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        target.isContentEditable
      );
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (isTyping(event.target)) return;

      if (event.code === "Space") {
        event.preventDefault();
        setComparing(true);
        return;
      }

      if (event.key === "ArrowLeft") {
        event.preventDefault();
        library.stepActive(-1);
        return;
      }

      if (event.key === "ArrowRight") {
        event.preventDefault();
        library.stepActive(1);
      }
    };

    const onKeyUp = (event: KeyboardEvent) => {
      if (event.code === "Space") {
        setComparing(false);
      }
    };

    const onBlur = () => setComparing(false);

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
      window.removeEventListener("blur", onBlur);
    };
  }, [library.stepActive]);

  /* ---------------------------------------------------------------- */
  /* Export                                                            */
  /* ---------------------------------------------------------------- */

  const selectedRef = React.useRef<Set<string>>(library.selected);
  selectedRef.current = library.selected;
  const markExportedRef = React.useRef(library.markExported);
  markExportedRef.current = library.markExported;
  const handledRef = React.useRef(false);

  React.useEffect(() => {
    const process = processApi.process;
    if (process.running) {
      handledRef.current = false;
      return;
    }
    if (!process.finished || handledRef.current) return;
    handledRef.current = true;

    if (!process.cancelled && !process.error && process.success > 0) {
      markExportedRef.current([...selectedRef.current]);
      toast.success(`导出完成`, {
        description: `成功 ${process.success} 张 · 跳过 ${process.skipped} 张 · 失败 ${process.failure} 张`,
      });
    } else if (process.cancelled) {
      toast.info("导出已取消");
    } else if (process.error) {
      toast.error("导出失败", { description: process.error });
    }
  }, [processApi.process]);

  const handleExport = React.useCallback(async () => {
    const files = [...library.selected];
    if (files.length === 0) {
      toast.error("请先选择要导出的照片");
      return;
    }
    if (!draft.output_folder.trim()) {
      toast.error("请先选择输出目录");
      return;
    }
    await processApi.start({
      files,
      input_folder: draft.input_folder,
      output_folder: draft.output_folder,
      template_name: draft.template_name,
      override_existed: draft.override_existed,
      quality: draft.quality,
      subsampling: draft.subsampling,
      style_overrides: overrides,
    });
  }, [
    library.selected,
    draft.output_folder,
    draft.input_folder,
    draft.template_name,
    draft.override_existed,
    draft.quality,
    draft.subsampling,
    overrides,
    processApi,
  ]);

  const handlePickOutputFolder = React.useCallback(async () => {
    try {
      const folder = await pickFolder(draft.output_folder || undefined);
      if (!folder) return;
      configApi.patch({ output_folder: folder });
    } catch (e) {
      toast.error("选择输出目录失败", {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  }, [configApi, draft.output_folder]);

  const handleRevealOutput = React.useCallback(async () => {
    if (!draft.output_folder.trim()) {
      toast.error("请先选择输出目录");
      return;
    }
    try {
      await revealInFileManager(draft.output_folder);
    } catch (e) {
      toast.error("打开输出目录失败", {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  }, [draft.output_folder]);

  const handleOverridesChange = React.useCallback((partial: StyleOverrides) => {
    setOverrides((prev) => ({ ...prev, ...partial }));
  }, []);

  const handleOverridesReset = React.useCallback(() => {
    setOverrides(DEFAULT_OVERRIDES);
  }, []);

  const handleActivate = React.useCallback(
    (path: string, index: number) => {
      const absolute = library.photos.findIndex((photo) => photo.path === path);
      library.setActiveIndex(absolute === -1 ? index : absolute);
    },
    [library],
  );

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-background">
      <TopToolbar
        appVersion={config?.app_version}
        activeName={activePhoto?.name ?? ""}
        activeIndex={library.activeIndex}
        activeTotal={library.photos.length}
        comparing={comparing}
        zoomActual={zoomActual}
        exportCount={library.selected.size}
        exporting={processApi.process.running}
        outputFolder={draft.output_folder}
        saveStatus={status}
        onImportFiles={() => void library.importFiles()}
        onImportFolder={() => void library.importFolder()}
        onCompareChange={setComparing}
        onToggleZoom={() => setZoomActual((prev) => !prev)}
        onRevealOutput={() => void handleRevealOutput()}
        onExport={() => void handleExport()}
      />

      <div className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
          {/* Stage — the live watermark preview */}
          <div className="relative flex min-h-0 flex-1 flex-col">
            <PreviewCanvas
              watermarkSrc={preview.watermarkSrc}
              originalSrc={preview.originalSrc}
              rendering={preview.rendering}
              comparing={comparing}
              zoomActual={zoomActual}
              error={preview.error}
              hasPhoto={Boolean(activePhoto)}
              onImportFiles={() => void library.importFiles()}
              onImportFolder={() => void library.importFolder()}
            />

            <ExportBanner
              running={processApi.process.running}
              finished={processApi.process.finished}
              cancelled={processApi.process.cancelled}
              total={processApi.process.total}
              processed={processApi.process.processed}
              success={processApi.process.success}
              skipped={processApi.process.skipped}
              failure={processApi.process.failure}
              percent={processApi.process.percent}
              current={processApi.process.current}
              error={processApi.process.error}
              onCancel={() => void processApi.cancel()}
              onRevealOutput={() => void handleRevealOutput()}
              onDismiss={processApi.reset}
            />
          </div>

          <Filmstrip
            photos={library.filteredPhotos}
            totalCount={library.photos.length}
            activePath={activePhoto?.path ?? null}
            selected={library.selected}
            exported={library.exported}
            query={library.query}
            onQueryChange={library.setQuery}
            onActivate={(photo, index) => handleActivate(photo.path, index)}
            onToggleSelect={library.toggleSelect}
            onReveal={(path) => void revealInFileManager(path)}
            onRemove={library.removePhoto}
            onSelectAll={library.selectAll}
            onInvert={library.invertSelection}
            onClear={library.clearSelection}
          />
        </div>

        <InspectorPanel
          templates={templates}
          activeTemplate={draft.template_name}
          onSelectTemplate={(name) => void configApi.selectTemplate(name)}
          onDeleteTemplate={async (name) => {
            await configApi.removeTemplate(name);
          }}
          overrides={overrides}
          onOverridesChange={handleOverridesChange}
          onOverridesReset={handleOverridesReset}
          templateContent={draft.template}
          onApplyTemplateContent={configApi.applyTemplateContent}
          onNewTemplate={async (name) => {
            const ok = await configApi.newTemplate(name);
            return ok;
          }}
          onSaveAsTemplate={async (name) => {
            const ok = await configApi.saveAsTemplate(name);
            return ok;
          }}
          outputFolder={draft.output_folder}
          quality={draft.quality}
          subsampling={draft.subsampling}
          overrideExisted={draft.override_existed}
          useGpu={draft.use_gpu}
          gpuInfo={gpuInfo}
          onOutputFolderChange={(folder) =>
            configApi.patch({ output_folder: folder })
          }
          onQualityChange={(quality) => configApi.patch({ quality })}
          onSubsamplingChange={(subsampling) =>
            configApi.patch({ subsampling })
          }
          onOverrideChange={(value) =>
            configApi.patch({ override_existed: value })
          }
          onUseGpuChange={(value) => configApi.patch({ use_gpu: value })}
          onPickFolder={() => void handlePickOutputFolder()}
          onRevealFolder={() => void handleRevealOutput()}
          activePhoto={activePhoto}
          exif={preview.exif}
          onRevealPhoto={(path) => void revealInFileManager(path)}
        />
      </div>

      <DropOverlay visible={dragging} />

      <Toaster />
    </div>
  );
}

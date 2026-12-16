import * as React from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { toast } from "sonner";

import { InspectorPanel } from "@/components/inspector/inspector-panel";
import type { EditScope } from "@/components/inspector/style-tweaks";
import { TopToolbar } from "@/components/layout/top-toolbar";
import { DropOverlay } from "@/components/stage/drop-overlay";
import { ExportBanner } from "@/components/stage/export-banner";
import { Filmstrip } from "@/components/stage/filmstrip";
import { PreviewCanvas } from "@/components/stage/preview-canvas";
import { Toaster } from "@/components/ui/sonner";
import { Button } from "@/components/ui/button";
import { filterPhotos, type PhotoFilter } from "@/lib/studio-filters";
import { POSTCARD_TEMPLATE } from "@/lib/templates";
import { useConfig } from "@/hooks/use-config";
import { useLibrary } from "@/hooks/use-library";
import { usePhotoPreview } from "@/hooks/use-photo-preview";
import { useProcess } from "@/hooks/use-process";
import { useSignatures } from "@/hooks/use-signatures";
import { SignatureSettings } from "@/components/inspector/signature-settings";
import { signatureTemplateKey } from "@/lib/signatures";
import { useTemplateSettings } from "@/hooks/use-template-settings";
import { useStyleOverrides } from "@/hooks/use-style-overrides";
import {
  analyzePhotoPalette,
  isTauriRuntime,
  pickFolder,
  revealInFileManager,
} from "@/lib/tauri";
import type { ExifOverrides, PhotoPalette, StyleOverrides } from "@/lib/types";

function mergeStyleOverrides(
  global: StyleOverrides,
  perPhoto?: StyleOverrides,
): StyleOverrides {
  if (!perPhoto) return global;
  const merged: StyleOverrides = { ...global, ...perPhoto };
  if (global.exif_overrides || perPhoto.exif_overrides) {
    merged.exif_overrides = {
      ...(global.exif_overrides ?? {}),
      ...(perPhoto.exif_overrides ?? {}),
    };
  }
  return merged;
}

export default function App() {
  const configApi = useConfig();
  const { config, draft, templates, status } = configApi;

  const library = useLibrary(config?.supported_file_suffixes);
  const processApi = useProcess(library.markExported);

  // The watermark tweaks ("样式微调") — the hook persists them, so they
  // survive a restart of the application.
  //
  // Scoping: the tweaks stay template agnostic, exactly like before — the
  // batch wide tweaks are a single flat object that is *not* keyed by
  // `draft.template_name` (they are previewed and exported with whatever
  // template is active, and switching the template neither clears nor swaps
  // them). The template specific fine settings live in their own store,
  // `use-template-settings`, which *is* keyed by the template name.
  const {
    globalOverrides,
    setGlobalOverrides,
    perPhotoOverrides,
    setPerPhotoOverrides,
    resetGlobalOverrides,
    resetPhotoOverrides,
  } = useStyleOverrides();
  const [editScope, setEditScope] = React.useState<EditScope>("global");
  const [activePalette, setActivePalette] = React.useState<PhotoPalette | null>(
    null,
  );
  const [comparing, setComparing] = React.useState(false);
  const [zoomActual, setZoomActual] = React.useState(false);
  const [dragging, setDragging] = React.useState(false);

  const activePhoto = library.activePhoto;
  const activePhotoOverride = activePhoto
    ? perPhotoOverrides[activePhoto.path]
    : undefined;

  const templateSettings = useTemplateSettings(
    draft.template_name,
    activePhoto?.path,
    editScope === "photo",
  );
  const signatures = useSignatures();
  const signature = signatures.active;
  const isPostcard = !signature && draft.template_name === POSTCARD_TEMPLATE;
  const [postcardSide, setPostcardSide] = React.useState<"front" | "back">("front");
  React.useEffect(() => { if (!isPostcard) setPostcardSide("front"); }, [isPostcard]);
  const effectiveOverrides = React.useMemo(
    () => signature ? { signature } : {
      ...mergeStyleOverrides(globalOverrides, activePhotoOverride),
      template_settings: templateSettings.effective,
    },
    [globalOverrides, activePhotoOverride, templateSettings.effective, signature],
  );

  const overriddenPaths = React.useMemo(
    () => new Set([...Object.keys(perPhotoOverrides), ...Object.keys(templateSettings.perPhoto)]),
    [perPhotoOverrides, templateSettings.perPhoto],
  );

  const [filter, setFilter] = React.useState<PhotoFilter>("all");
  React.useEffect(() => {
    if (!library.photos.length) {
      setFilter("all");
      library.setQuery("");
      setEditScope("global");
      setZoomActual(false);
    }
  }, [library.photos.length, library.setQuery]);
  const visiblePhotos = React.useMemo(() => filterPhotos(
    library.filteredPhotos, filter, library.selected, library.exported, overriddenPaths,
  ), [library.filteredPhotos, filter, library.selected, library.exported, overriddenPaths]);
  const visibleSelected = visiblePhotos.filter(({ path }) => library.selected.has(path)).length;

  // Extract deterministic 5-color OKLab palette whenever active photo changes.
  React.useEffect(() => {
    if (!activePhoto?.path || !isTauriRuntime()) {
      setActivePalette(null);
      return;
    }
    let cancelled = false;
    void analyzePhotoPalette(activePhoto.path)
      .then((result) => {
        if (!cancelled) setActivePalette(result);
      })
      .catch(() => {
        if (!cancelled) setActivePalette(null);
      });
    return () => {
      cancelled = true;
    };
  }, [activePhoto?.path]);

  // Warn the user when the PNG of the active signature cannot be read — the
  // signature would silently be skipped during the export.
  const signatureVerified = React.useRef(false);
  React.useEffect(() => {
    const id = signature?.id;
    if (!id || !isTauriRuntime()) {
      signatureVerified.current = false;
      return;
    }
    let cancelled = false;
    void signatures.verify(id).then((result) => {
      if (cancelled || !result || result.ok) return;
      if (signatureVerified.current) return;
      signatureVerified.current = true;
      toast.error("签名图片无法读取", {
        description: `${result.error || "导出时该签名会被跳过"}`,
      });
    });
    return () => {
      cancelled = true;
    };
  }, [signature?.id, signatures.verify]);

  const preview = usePhotoPreview({
    path: activePhoto?.path ?? null,
    templateName: draft.template_name,
    templateContent: signature ? "[]" : draft.template,
    styleOverrides: isPostcard
      ? { ...effectiveOverrides, postcard_preview_side: postcardSide }
      : effectiveOverrides,
  });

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
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.ctrlKey || event.metaKey || event.altKey) return;
      const target = event.target;
      const stripArrow = target instanceof HTMLElement && target.closest("[data-filmstrip]") &&
        (event.key === "ArrowLeft" || event.key === "ArrowRight");
      if (target instanceof HTMLElement && !stripArrow &&
        (target.isContentEditable || target.closest("input, textarea, select, button, summary, a[href]"))) {
        return;
      }

      if (event.code === "Space") {
        event.preventDefault();
        setComparing(true);
        return;
      }

      if (event.key === "ArrowLeft") {
        event.preventDefault();
        library.stepActive(-1, visiblePhotos);
        return;
      }

      if (event.key === "ArrowRight") {
        event.preventDefault();
        library.stepActive(1, visiblePhotos);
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
  }, [library.stepActive, visiblePhotos]);

  /* ---------------------------------------------------------------- */
  /* Export                                                            */
  /* ---------------------------------------------------------------- */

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
    let folder = draft.output_folder.trim();
    if (!folder) {
      try {
        const picked = await pickFolder();
        if (!picked) return;
        folder = picked;
        configApi.patch({ output_folder: folder });
      } catch (error) {
        toast.error("选择输出目录失败", { description: String(error) });
        return;
      }
    }
    const photoSettings = { ...perPhotoOverrides };
    for (const [path, settings] of Object.entries(templateSettings.perPhoto)) {
      photoSettings[path] = { ...photoSettings[path], template_settings: settings };
    }
    await processApi.start({
      files,
      input_folder: draft.input_folder,
      output_folder: folder,
      template_name: draft.template_name,
      override_existed: draft.override_existed,
      quality: draft.quality,
      subsampling: draft.subsampling,
      style_overrides: signature ? { signature } : { ...globalOverrides, template_settings: templateSettings.global },
      per_photo_overrides: !signature && Object.keys(photoSettings).length > 0 ? photoSettings : undefined,
    });
  }, [
    library.selected,
    configApi.patch,
    draft.output_folder,
    draft.input_folder,
    draft.template_name,
    draft.override_existed,
    draft.quality,
    draft.subsampling,
    globalOverrides,
    perPhotoOverrides,
    templateSettings.global,
    templateSettings.perPhoto,
    signature,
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

  const handleOverridesChange = React.useCallback(
    (partial: StyleOverrides) => {
      if (editScope === "photo" && activePhoto) {
        const path = activePhoto.path;
        setPerPhotoOverrides((prev) => ({
          ...prev,
          [path]: { ...(prev[path] ?? {}), ...partial },
        }));
      } else {
        setGlobalOverrides((prev) => ({ ...prev, ...partial }));
      }
    },
    [editScope, activePhoto],
  );

  const handleOverridesReset = React.useCallback(() => {
    // The hook clears the persisted state as well.
    if (editScope === "photo" && activePhoto) {
      const path = activePhoto.path;
      const exif = perPhotoOverrides[path]?.exif_overrides;
      if (exif) {
        setPerPhotoOverrides((prev) => ({ ...prev, [path]: { exif_overrides: exif } }));
      } else {
        resetPhotoOverrides(path);
      }
    } else {
      resetGlobalOverrides();
    }
  }, [editScope, activePhoto, resetGlobalOverrides, resetPhotoOverrides, perPhotoOverrides, setPerPhotoOverrides]);

  const handleToggleLockPalette = React.useCallback(() => {
    setGlobalOverrides((prev) => {
      if (prev.locked_palette && prev.locked_palette.length > 0) {
        const { locked_palette: _, ...rest } = prev;
        toast.info("已解除整组锁色，恢复按单图自动取色");
        return rest;
      }
      if (!activePalette?.colors?.length) return prev;
      toast.success("已锁定当前照片五色色卡给整组使用");
      return { ...prev, locked_palette: activePalette.colors };
    });
  }, [activePalette]);

  const handleExifOverridesChange = React.useCallback(
    (partial: ExifOverrides) => {
      if (!activePhoto) return;
      const path = activePhoto.path;
      setPerPhotoOverrides((prev) => ({
        ...prev,
        [path]: {
          ...(prev[path] ?? {}),
          exif_overrides: partial,
        },
      }));
    },
    [activePhoto],
  );

  const handleExifOverridesReset = React.useCallback(() => {
    if (!activePhoto) return;
    const path = activePhoto.path;
    setPerPhotoOverrides((prev) => {
      const current = prev[path];
      if (!current) return prev;
      const { exif_overrides: _, ...rest } = current;
      const next = { ...prev };
      if (Object.keys(rest).length === 0) {
        delete next[path];
      } else {
        next[path] = rest;
      }
      return next;
    });
  }, [activePhoto]);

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
        compareDisabled={isPostcard && postcardSide === "back"}
        zoomActual={zoomActual}
        exportCount={library.selected.size}
        exporting={processApi.process.running}
        outputFolder={draft.output_folder}
        saveStatus={status}
        onImportFiles={() => void library.importFiles()}
        onImportFolder={() => void library.importFolder()}
        onCompareChange={setComparing}
        onToggleZoom={() => setZoomActual((prev) => !prev)}
        onRevealOutput={() => void (draft.output_folder.trim() ? handleRevealOutput() : handlePickOutputFolder())}
        onExport={() => void handleExport()}
      />

      <div className="flex min-h-0 flex-1">
        <div className="flex min-w-0 flex-1 flex-col">
          {/* Stage — the live watermark preview */}
          <div className="relative flex min-h-0 flex-1 flex-col">
            {isPostcard && activePhoto && (
              <div className="absolute top-3 right-3 z-20 flex gap-1 rounded-md border bg-background p-0.5"
                role="group" aria-label="明信片预览">
                {(["front", "back"] as const).map((side) => (
                  <Button key={side} type="button" size="sm"
                    variant={postcardSide === side ? "secondary" : "ghost"}
                    aria-pressed={postcardSide === side} onClick={() => setPostcardSide(side)}>
                    {side === "front" ? "正面" : "背面"}
                  </Button>
                ))}
              </div>
            )}
            <PreviewCanvas
              watermarkSrc={preview.watermarkSrc}
              originalSrc={preview.originalSrc}
              rendering={preview.rendering}
              comparing={comparing && !(isPostcard && postcardSide === "back")}
              zoomActual={zoomActual}
              onToggleZoom={() => setZoomActual((prev) => !prev)}
              error={preview.error}
              hasPhoto={Boolean(activePhoto)}
              signature={signature && signatures.activePngUrl ? {
                spec: signature,
                png: signatures.activePngUrl,
                onPosition: (offset_x, offset_y) => void signatures.persist({ offset_x, offset_y }),
              } : undefined}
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
              issues={processApi.process.issues}
              issuesTruncated={processApi.process.issuesTruncated}
              cancelledUnprocessed={processApi.process.cancelledUnprocessed}
              onCancel={() => void processApi.cancel()}
              onRevealOutput={() => void handleRevealOutput()}
              onDismiss={processApi.reset}
            />
          </div>

          {library.photos.length > 0 && <Filmstrip
            photos={visiblePhotos}
            filter={filter}
            onFilterChange={setFilter}
            visibleSelected={visibleSelected}
            totalCount={library.photos.length}
            activePath={activePhoto?.path ?? null}
            selected={library.selected}
            exported={library.exported}
            overridden={overriddenPaths}
            query={library.query}
            onQueryChange={library.setQuery}
            onActivate={(photo, index) => handleActivate(photo.path, index)}
            onToggleSelect={library.toggleSelect}
            onReveal={(path) => void revealInFileManager(path)}
            onRemove={library.removePhoto}
            onRemoveSelected={() => library.removeSelected(visiblePhotos)}
            onSelectAll={() => library.selectVisible("all", visiblePhotos)}
            onInvert={() => library.selectVisible("invert", visiblePhotos)}
            onClear={() => library.selectVisible("clear", visiblePhotos)}
          />}
        </div>

        <InspectorPanel
          templates={templates}
          activeTemplate={signature ? signatureTemplateKey(signature.id) : draft.template_name}
          signatureCards={signatures.signatures.map(({ id, name }) => ({ key: signatureTemplateKey(id), name }))}
          signaturePreviews={Object.fromEntries(
            Object.entries(signatures.pngUrls).map(([id, url]) => [
              signatureTemplateKey(id),
              url,
            ]),
          )}
          onAddSignature={async () => { await signatures.importPng(); }}
          signatureSettings={signature && <SignatureSettings key={signature.id} spec={signature}
            onChange={(patch) => void signatures.persist(patch)}
            onReset={() => void signatures.reset(signature.id)}
            onDelete={() => void signatures.remove(signature.id)} />}
          onSelectTemplate={(name) => {
            const selected = signatures.signatures.find(({ id }) => signatureTemplateKey(id) === name);
            if (selected) signatures.select(selected.id);
            else {
              signatures.clear();
              void configApi.selectTemplate(name);
            }
          }}
          onDeleteTemplate={async (name) => {
            const selected = signatures.signatures.find(({ id }) => signatureTemplateKey(id) === name);
            if (selected) await signatures.remove(selected.id);
            else await configApi.removeTemplate(name);
          }}
          overrides={editScope === "photo" ? effectiveOverrides : globalOverrides}
          templateSettings={templateSettings.displayed}
          canResetTemplateSettings={Boolean(editScope === "photo" && activePhoto
            ? templateSettings.perPhoto[activePhoto.path] : templateSettings.global)}
          onResetTemplateSettings={templateSettings.reset}
          onTemplateSettingsChange={templateSettings.update}
          editScope={editScope}
          hasPhotoOverride={Boolean(activePhoto && (activePhotoOverride || templateSettings.perPhoto[activePhoto.path]))}
          onEditScopeChange={setEditScope}
          onOverridesChange={handleOverridesChange}
          onOverridesReset={handleOverridesReset}
          activePalette={activePalette}
          lockedPalette={globalOverrides.locked_palette}
          onToggleLockPalette={handleToggleLockPalette}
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
          onPickFolder={() => void handlePickOutputFolder()}
          onRevealFolder={() => void handleRevealOutput()}
          activePhoto={activePhoto}
          exif={preview.exif}
          exifOverrides={activePhotoOverride?.exif_overrides}
          onExifOverridesChange={handleExifOverridesChange}
          onExifOverridesReset={handleExifOverridesReset}
          onRevealPhoto={(path) => void revealInFileManager(path)}
        />
      </div>

      <DropOverlay visible={dragging} />

      <Toaster />
    </div>
  );
}

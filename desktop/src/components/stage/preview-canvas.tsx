import * as React from "react";
import { readPreference, writePreference } from "@/lib/studio-preferences";

import { Camera, FolderPlus, ImagePlus, Loader2, TriangleAlert } from "lucide-react";

import { Button } from "@/components/ui/button";
import { signatureLayout } from "@/lib/signatures";
import type { SignatureSpec } from "@/lib/types";
import { cn } from "@/lib/utils";

export interface PreviewCanvasProps {
  watermarkSrc: string;
  originalSrc: string;
  rendering: boolean;
  comparing: boolean;
  zoomActual: boolean;
  onToggleZoom: () => void;
  error: string | null;
  hasPhoto: boolean;
  /**
   * The signature that is stamped onto the photo.
   *
   * The handle is dragged directly on the canvas; `onPosition` receives the
   * new offsets in percent of the photo size.
   */
  signature?: {
    spec: SignatureSpec;
    png: string;
    onPosition: (x: number, y: number) => void;
  };
  onImportFiles: () => void;
  onImportFolder: () => void;
}

export function PreviewCanvas({
  watermarkSrc,
  originalSrc,
  rendering,
  comparing,
  zoomActual,
  onToggleZoom,
  error,
  hasPhoto,
  signature,
  onImportFiles,
  onImportFolder,
}: PreviewCanvasProps) {
  // The live drag position (in percent of the photo size). It is `null` when
  // the signature is not being dragged.
  const [drag, setDrag] = React.useState<{ x: number; y: number } | null>(null);
  const [photoRatio, setPhotoRatio] = React.useState(1);
  const [pngRatio, setPngRatio] = React.useState(1);
  const origin = React.useRef<{ x: number; y: number } | null>(null);
  const src = comparing || drag ? originalSrc || watermarkSrc : watermarkSrc;
  const spec = signature?.spec;

  // The layout of the signature — it mirrors the engine one to one.
  const layout = React.useMemo(
    () =>
      spec
        ? signatureLayout(spec, photoRatio, pngRatio, drag ?? undefined)
        : { width: 0, height: 0, left: 0, top: 0 },
    [spec, photoRatio, pngRatio, drag],
  );

  /**
   * Converts the pointer position into the offset of the signature.
   *
   * The offset is relative to the *anchor* of the signature, therefore the
   * signature stays in its corner while it is dragged around. The engine
   * clamps the final position to the photo — the preview does the very same,
   * therefore the handle never leaves the frame.
   */
  const move = (event: React.PointerEvent<HTMLButtonElement>) => {
    const start = origin.current;
    const bounds = event.currentTarget.parentElement?.getBoundingClientRect();
    if (!start || !bounds?.width || !bounds.height || !spec) return null;

    // The pointer position in percent of the photo.
    const pointerX = ((event.clientX - bounds.left) / bounds.width) * 100;
    const pointerY = ((event.clientY - bounds.top) / bounds.height) * 100;

    // The signature is centered on the pointer.
    const centerX = pointerX - layout.width / 2;
    const centerY = pointerY - layout.height / 2;

    // The anchor position of the signature (without the free-form offset).
    const base = signatureLayout(
      { ...spec, offset_x: 0, offset_y: 0 },
      photoRatio,
      pngRatio,
    );

    return {
      x: Math.round((centerX - base.left) * 10) / 10,
      y: Math.round((centerY - base.top) * 10) / 10,
    };
  };

  const [showShortcuts, setShowShortcuts] = React.useState(
    () => !readPreference("semi-utils-studio-onboarding").includes("shortcuts"),
  );

  return (
    <section className="relative flex min-h-0 flex-1 flex-col overflow-hidden bg-studio-canvas">
      {hasPhoto ? (
        <>
          <div className="relative min-h-0 flex-1 overflow-auto [container-type:size]">
            <div className={cn("flex items-center justify-center p-4",
              zoomActual ? "size-max min-h-full min-w-full" : "size-full")}>
              {src ? (
                <div className={cn("relative grid place-items-center", zoomActual ? "shrink-0" : "max-h-full max-w-full")}
                  style={zoomActual ? undefined : { width: `min(100%, calc((100cqh - 32px) * ${photoRatio}))`, aspectRatio: photoRatio }}>
                  <img
                    key={src}
                    src={src}
                    alt="预览"
                    title="双击切换缩放"
                    onDoubleClick={onToggleZoom}
                    draggable={false}
                    onLoad={(event) => {
                      const { naturalWidth, naturalHeight } = event.currentTarget;
                      if (naturalHeight) setPhotoRatio(naturalWidth / naturalHeight);
                    }}
                    className={cn(
                      "block select-none rounded-sm shadow-2xl shadow-black/30 ring-1 ring-black/10",
                      zoomActual ? "max-w-none cursor-zoom-out" : "size-full cursor-zoom-in object-contain",
                    )}
                  />
                  {signature && spec && !comparing && (
                    <button
                      type="button"
                      aria-label="拖动调整签名位置"
                      title="拖动调整签名位置"
                      className="absolute touch-none cursor-move rounded focus-visible:ring-2 hover:ring-1 hover:ring-primary/70"
                      style={{
                        width: `${layout.width}%`,
                        height: `${layout.height}%`,
                        left: `${layout.left}%`,
                        top: `${layout.top}%`,
                      }}
                      onPointerDown={(event) => {
                        if (event.button !== 0) return;
                        event.currentTarget.setPointerCapture(event.pointerId);
                        origin.current = { x: event.clientX, y: event.clientY };
                      }}
                      onPointerMove={(event) => {
                        const next = move(event);
                        if (next) setDrag(next);
                      }}
                      onPointerUp={(event) => {
                        const next = move(event);
                        origin.current = null;
                        setDrag(null);
                        if (next) signature.onPosition(next.x, next.y);
                      }}
                      onPointerCancel={() => { origin.current = null; setDrag(null); }}
                      onKeyDown={(event) => {
                        const delta = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
                        if (!delta) return;
                        event.preventDefault();
                        event.stopPropagation();
                        // The arrow keys nudge the signature by 1% of the photo.
                        signature.onPosition(
                          Math.round((spec.offset_x + delta[0]) * 10) / 10,
                          Math.round((spec.offset_y + delta[1]) * 10) / 10,
                        );
                      }}
                    >
                      <img alt="" src={signature.png} draggable={false}
                        onLoad={(event) => {
                          const { naturalWidth, naturalHeight } = event.currentTarget;
                          if (naturalHeight) setPngRatio(naturalWidth / naturalHeight);
                        }}
                        className="pointer-events-none size-full object-fill"
                        style={{ opacity: drag ? spec.opacity : 0 }} />
                    </button>
                  )}
                </div>
              ) : (
                <div className="flex flex-col items-center gap-3 text-muted-foreground">
                  <Loader2 className="size-6 animate-spin" />
                  <span className="text-xs">正在准备预览…</span>
                </div>
              )}
            </div>
          </div>

          {/* Top-left badge — which image is currently shown */}
          <div className="pointer-events-none absolute top-3 left-3">
            <span
              className={cn(
                "rounded-md px-2 py-1 text-[11px] font-semibold tracking-wide shadow-lg backdrop-blur",
                comparing
                  ? "bg-amber-500/90 text-black"
                  : "bg-black/55 text-white",
              )}
            >
              {comparing ? "原图" : "水印效果"}
            </span>
          </div>

          {/* Top-right — rendering indicator */}
          {rendering ? (
            <div className="pointer-events-none absolute top-3 right-3">
              <span className="flex items-center gap-1.5 rounded-full bg-black/55 px-2.5 py-1 text-[11px] font-medium text-white shadow-lg backdrop-blur">
                <Loader2 className="size-3 animate-spin" />
                正在渲染预览...
              </span>
            </div>
          ) : null}

          {/* Bottom-left — errors */}
          {error ? (
            <div className="pointer-events-none absolute bottom-3 left-3">
              <span className="flex items-center gap-1.5 rounded-md bg-destructive/90 px-2.5 py-1 text-[11px] font-medium text-destructive-foreground shadow-lg">
                <TriangleAlert className="size-3.5" />
                {error}
              </span>
            </div>
          ) : null}
        </>
      ) : (
        <div className="flex min-h-0 flex-1 items-center justify-center p-8">
          <div className="flex w-full max-w-lg flex-col items-center gap-5 rounded-2xl border border-dashed border-studio-hairline bg-studio-panel/60 px-8 py-14 text-center">
            <div className="flex size-14 items-center justify-center rounded-2xl bg-primary/10 text-primary ring-1 ring-inset ring-primary/20">
              <ImagePlus className="size-6" />
            </div>
            <div className="space-y-1.5">
              <h2 className="text-base font-semibold">将照片或文件夹拖到这里</h2>
              <p className="text-balance text-xs leading-relaxed text-muted-foreground">
                JPEG · PNG · HEIC
              </p>
            </div>
            <div className="flex items-center gap-2">
              <Button size="sm" onClick={onImportFiles} className="gap-1.5">
                <Camera className="size-3.5" />
                导入照片
              </Button>
              <Button
                size="sm"
                variant="outline"
                onClick={onImportFolder}
                className="gap-1.5"
              >
                <FolderPlus className="size-3.5" />
                导入文件夹
              </Button>
            </div>
            {showShortcuts && (
              <div role="group" aria-label="首次使用快捷键"
                className="flex flex-wrap items-center justify-center gap-x-3 gap-y-1 border-t border-studio-hairline pt-3 text-xs text-muted-foreground">
                <span>按住 <kbd>Space</kbd> 对比原图</span>
                <span><kbd>←</kbd> <kbd>→</kbd> 切换照片</span>
                <Button size="sm" variant="ghost" aria-label="关闭首次使用快捷键提示"
                  onClick={() => {
                    setShowShortcuts(false);
                    writePreference("semi-utils-studio-onboarding", ["shortcuts"]);
                  }}>知道了</Button>
              </div>
            )}
          </div>
        </div>
      )}
    </section>
  );
}

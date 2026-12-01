import { Camera, FolderPlus, ImagePlus, Loader2, TriangleAlert } from "lucide-react";

import { Button } from "@/components/ui/button";
import type { ExifSummary } from "@/lib/exif";
import { cn } from "@/lib/utils";

export interface PreviewCanvasProps {
  watermarkSrc: string;
  originalSrc: string;
  rendering: boolean;
  comparing: boolean;
  zoomActual: boolean;
  error: string | null;
  exif: ExifSummary;
  hasPhoto: boolean;
  onImportFiles: () => void;
  onImportFolder: () => void;
}

function ExifItem({ label, value }: { label: string; value: string }) {
  if (!value) return null;
  return (
    <span className="flex items-baseline gap-1 whitespace-nowrap">
      <span className="text-[10px] uppercase tracking-wide text-muted-foreground">
        {label}
      </span>
      <span className="text-[11px] font-medium text-foreground/90">{value}</span>
    </span>
  );
}

export function PreviewCanvas({
  watermarkSrc,
  originalSrc,
  rendering,
  comparing,
  zoomActual,
  error,
  exif,
  hasPhoto,
  onImportFiles,
  onImportFolder,
}: PreviewCanvasProps) {
  const src = comparing ? originalSrc || watermarkSrc : watermarkSrc;

  return (
    <section className="relative flex min-h-0 flex-1 flex-col overflow-hidden bg-studio-canvas">
      {hasPhoto ? (
        <>
          <div className="relative min-h-0 flex-1 overflow-auto">
            <div className="flex h-full w-full items-center justify-center p-6">
              {src ? (
                <img
                  key={src}
                  src={src}
                  alt="预览"
                  draggable={false}
                  className={cn(
                    "select-none rounded-sm shadow-2xl shadow-black/30 ring-1 ring-black/10 transition-opacity duration-150",
                    zoomActual ? "max-w-none" : "max-h-full max-w-full object-contain",
                  )}
                />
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

          {/* Bottom — the floating EXIF pill */}
          {exif.camera || exif.focalLength || exif.capturedAt ? (
            <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center px-4">
              <div className="glass-panel flex max-w-full flex-wrap items-center justify-center gap-x-3 gap-y-1 rounded-full border border-studio-hairline px-4 py-1.5 shadow-xl shadow-black/20">
                <ExifItem label="相机" value={exif.camera} />
                <ExifItem label="镜头" value={exif.lens} />
                <ExifItem label="焦距" value={exif.focalLength} />
                <ExifItem label="光圈" value={exif.aperture} />
                <ExifItem label="快门" value={exif.shutter} />
                <ExifItem label="感光度" value={exif.iso} />
                <ExifItem label="拍摄" value={exif.capturedAt} />
              </div>
            </div>
          ) : null}
        </>
      ) : (
        <div className="flex min-h-0 flex-1 items-center justify-center p-8">
          <div className="flex w-full max-w-md flex-col items-center gap-5 rounded-2xl border border-dashed border-studio-hairline bg-studio-panel/60 px-8 py-14 text-center">
            <div className="flex size-14 items-center justify-center rounded-2xl bg-primary/10 text-primary ring-1 ring-inset ring-primary/20">
              <ImagePlus className="size-6" />
            </div>
            <div className="space-y-1.5">
              <h2 className="text-base font-semibold">拖拽照片或文件夹到此处开始</h2>
              <p className="text-xs text-muted-foreground">
                支持 JPEG / PNG / HEIC，导入后即可实时预览水印效果并批量导出。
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
          </div>
        </div>
      )}
    </section>
  );
}

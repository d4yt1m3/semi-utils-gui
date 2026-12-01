import * as React from "react";
import { Camera, ChevronDown, ChevronRight, FolderOpen, Image as ImageIcon } from "lucide-react";

import { Button } from "@/components/ui/button";
import type { ExifSummary } from "@/lib/exif";
import type { PhotoEntry } from "@/lib/types";

export interface PhotoInfoProps {
  photo: PhotoEntry | null;
  exif: ExifSummary;
  onRevealPhoto?: (path: string) => void;
}

function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "-";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  return `${value >= 10 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
}

function InfoRow({
  label,
  value,
  mono = false,
}: {
  label: string;
  value: string;
  mono?: boolean;
}) {
  if (!value) return null;
  return (
    <div className="flex items-start justify-between gap-3 py-1.5 text-xs">
      <span className="shrink-0 text-muted-foreground">{label}</span>
      <span
        className={`text-right text-foreground break-words min-w-0 ${
          mono ? "font-mono text-[11px]" : "font-medium"
        }`}
      >
        {value}
      </span>
    </div>
  );
}

export function PhotoInfo({ photo, exif, onRevealPhoto }: PhotoInfoProps) {
  const [showRaw, setShowRaw] = React.useState(false);

  if (!photo) {
    return (
      <div className="flex flex-col items-center justify-center gap-2 py-14 text-center text-muted-foreground">
        <ImageIcon className="size-7 opacity-40" />
        <p className="text-xs">选择一张照片后查看拍摄参数与文件信息</p>
      </div>
    );
  }

  const hasExif = Boolean(
    exif.camera ||
      exif.lens ||
      exif.focalLength ||
      exif.aperture ||
      exif.shutter ||
      exif.iso ||
      exif.capturedAt,
  );

  const rawEntries = Object.entries(exif.raw ?? {})
    .filter(([, val]) => val !== undefined && val !== null && String(val).trim() !== "")
    .sort(([a], [b]) => a.localeCompare(b));

  const dimensions =
    exif.raw?.ImageWidth && exif.raw?.ImageHeight
      ? `${exif.raw.ImageWidth} × ${exif.raw.ImageHeight}`
      : "";

  return (
    <div className="space-y-5">
      {/* File metadata */}
      <section className="space-y-2">
        <div className="flex items-center justify-between">
          <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
            文件信息
          </h3>
          {onRevealPhoto ? (
            <Button
              variant="ghost"
              size="sm"
              className="h-6 gap-1 px-2 text-[11px] text-muted-foreground hover:text-foreground"
              onClick={() => onRevealPhoto(photo.path)}
            >
              <FolderOpen className="size-3" />
              定位文件
            </Button>
          ) : null}
        </div>
        <div className="divide-y divide-studio-hairline rounded-lg border border-studio-hairline bg-background/40 px-3 py-1">
          <InfoRow label="文件名" value={photo.name} />
          <InfoRow label="分辨率" value={dimensions} mono />
          <InfoRow label="文件大小" value={formatBytes(photo.size)} mono />
          <InfoRow label="所在目录" value={photo.dir} mono />
        </div>
      </section>

      {/* Key EXIF parameters */}
      <section className="space-y-2 border-t border-studio-hairline pt-4">
        <div className="flex items-center gap-1.5">
          <Camera className="size-3.5 text-muted-foreground" />
          <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
            拍摄参数 (EXIF)
          </h3>
        </div>

        {hasExif ? (
          <div className="divide-y divide-studio-hairline rounded-lg border border-studio-hairline bg-background/40 px-3 py-1">
            <InfoRow label="相机" value={exif.camera} />
            <InfoRow label="镜头" value={exif.lens} />
            <InfoRow label="焦距" value={exif.focalLength} mono />
            <InfoRow label="光圈" value={exif.aperture} mono />
            <InfoRow label="快门" value={exif.shutter} mono />
            <InfoRow label="感光度" value={exif.iso} mono />
            <InfoRow label="拍摄时间" value={exif.capturedAt} mono />
          </div>
        ) : (
          <div className="rounded-lg border border-dashed border-studio-hairline px-3 py-5 text-center text-xs text-muted-foreground">
            该照片未检测到常见 EXIF 拍摄信息
          </div>
        )}
      </section>

      {/* Collapsible raw EXIF fields (useful when writing custom Jinja2 templates) */}
      {rawEntries.length > 0 ? (
        <section className="space-y-2 border-t border-studio-hairline pt-4">
          <button
            type="button"
            onClick={() => setShowRaw((prev) => !prev)}
            className="flex w-full items-center justify-between text-[11px] font-semibold uppercase tracking-wider text-muted-foreground hover:text-foreground"
          >
            <span>全部原始 EXIF 字段 ({rawEntries.length})</span>
            {showRaw ? (
              <ChevronDown className="size-3.5" />
            ) : (
              <ChevronRight className="size-3.5" />
            )}
          </button>

          {showRaw ? (
            <div className="max-h-72 overflow-y-auto divide-y divide-studio-hairline rounded-lg border border-studio-hairline bg-background/40 px-2.5 py-1 scrollbar-thin">
              {rawEntries.map(([key, val]) => (
                <div
                  key={key}
                  className="flex items-start justify-between gap-2 py-1 text-[11px]"
                >
                  <span className="shrink-0 font-mono text-muted-foreground">
                    {key}
                  </span>
                  <span className="min-w-0 break-all text-right font-mono text-foreground/90">
                    {String(val)}
                  </span>
                </div>
              ))}
            </div>
          ) : null}
        </section>
      ) : null}
    </div>
  );
}

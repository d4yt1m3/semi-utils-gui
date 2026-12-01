import * as React from "react";
import { Camera, FolderOpen, ImageOff, Loader2 } from "lucide-react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { revealInFileManager } from "@/lib/tauri";
import type { PreviewState } from "@/hooks/use-preview";
import { cn } from "@/lib/utils";

export interface PreviewPanelProps {
  preview: PreviewState;
  className?: string;
}

const EXIF_FIELDS: { key: string; label: string; fallbacks?: string[] }[] = [
  { key: "Model", label: "机型", fallbacks: ["CameraModelName"] },
  { key: "LensModel", label: "镜头", fallbacks: ["LensID", "Lens"] },
  { key: "FocalLength", label: "焦距" },
  { key: "FNumber", label: "光圈", fallbacks: ["ApertureValue", "FNumber"] },
  { key: "ExposureTime", label: "快门", fallbacks: ["ShutterSpeedValue"] },
  { key: "ISO", label: "ISO", fallbacks: ["ISOSpeed"] },
  { key: "DateTimeOriginal", label: "拍摄时间", fallbacks: ["CreateDate"] },
];

function basename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

export function PreviewPanel({ preview, className }: PreviewPanelProps) {
  const { path, src, loading, error, exif, isConverted } = preview;

  const rows = React.useMemo(
    () =>
      EXIF_FIELDS.map((field) => {
        const candidates = [field.key, ...(field.fallbacks ?? [])];
        for (const key of candidates) {
          const value = exif?.[key];
          if (value !== undefined && value !== null && String(value).trim() !== "") {
            return { label: field.label, value: String(value) };
          }
        }
        return null;
      }).filter((row): row is { label: string; value: string } => row !== null),
    [exif],
  );

  const handleReveal = async () => {
    if (!path) return;
    try {
      await revealInFileManager(path);
    } catch (e) {
      toast.error("无法在文件管理器中显示", {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  };

  return (
    <section
      className={cn(
        "flex min-h-0 flex-col rounded-lg border bg-card shadow-sm",
        className,
      )}
    >
      <div className="flex h-11 shrink-0 items-center justify-between gap-2 border-b px-3">
        <div className="flex min-w-0 items-center gap-2">
          <Camera className="size-4 shrink-0 text-muted-foreground" />
          <span className="truncate text-sm font-medium">
            {path ? basename(path) : "图片预览"}
          </span>
          {isConverted ? (
            <Badge variant="muted" className="shrink-0">
              已转换
            </Badge>
          ) : null}
        </div>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={() => void handleReveal()}
          disabled={!path}
          aria-label="在文件管理器中显示"
        >
          <FolderOpen />
        </Button>
      </div>

      <div className="relative flex min-h-[220px] flex-1 items-center justify-center overflow-hidden rounded-b-lg bg-muted/40 p-3">
        {!path ? (
          <div className="flex flex-col items-center gap-2 text-sm text-muted-foreground">
            <ImageOff className="size-8 opacity-50" />
            <span>点击左侧文件以预览</span>
          </div>
        ) : loading ? (
          <div className="flex flex-col items-center gap-3 text-sm text-muted-foreground">
            <Loader2 className="size-6 animate-spin text-primary" />
            <span>正在加载图片…</span>
            <span className="text-xs opacity-70">HEIC 等格式需要转换，可能稍慢</span>
          </div>
        ) : error ? (
          <div className="flex flex-col items-center gap-2 text-sm text-destructive">
            <ImageOff className="size-8 opacity-70" />
            <span>无法加载预览</span>
            <span className="max-w-64 text-center text-xs opacity-80">{error}</span>
          </div>
        ) : src ? (
          <img
            src={src}
            alt={basename(path)}
            className="max-h-full max-w-full rounded-md object-contain shadow-md"
          />
        ) : null}
      </div>

      <div className="shrink-0 border-t px-3 py-2">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">
            EXIF 信息
          </span>
          <span className="text-[11px] text-muted-foreground tabular-nums">
            {rows.length > 0 ? `${rows.length} 项` : "暂无"}
          </span>
        </div>
        <Separator className="my-2" />
        {rows.length > 0 ? (
          <dl className="grid grid-cols-2 gap-x-3 gap-y-1.5 sm:grid-cols-3">
            {rows.map((row) => (
              <div key={row.label} className="min-w-0">
                <dt className="truncate text-[11px] text-muted-foreground">
                  {row.label}
                </dt>
                <dd
                  className={cn(
                    "truncate text-xs font-medium text-foreground/90",
                  )}
                  title={row.value}
                >
                  {row.value}
                </dd>
              </div>
            ))}
          </dl>
        ) : (
          <p className="text-xs text-muted-foreground">
            {path ? "该图片未包含可读取的 EXIF 信息" : "选择图片后显示拍摄参数"}
          </p>
        )}
      </div>
    </section>
  );
}

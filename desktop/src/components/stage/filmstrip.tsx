import * as React from "react";
import {
  Check,
  FolderOpen,
  ImageOff,
  Loader2,
  Search,
  Trash2,
  X,
} from "lucide-react";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { getThumbnail, toAssetUrl } from "@/lib/tauri";
import type { PhotoEntry } from "@/lib/types";
import { filterPhotos, type PhotoFilter } from "@/lib/studio-filters";
import { cn } from "@/lib/utils";

/** Lazily loads the thumbnail of a photo when it scrolls into view. */
function useThumbnail(path: string) {
  const holder = React.useRef<HTMLDivElement | null>(null);
  const [visible, setVisible] = React.useState(false);
  const [src, setSrc] = React.useState("");
  const [failed, setFailed] = React.useState(false);

  React.useEffect(() => {
    const element = holder.current;
    if (!element) return;
    if (typeof IntersectionObserver === "undefined") {
      setVisible(true);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          setVisible(true);
          observer.disconnect();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  React.useEffect(() => {
    if (!visible || !path) return;
    let cancelled = false;
    setSrc("");
    setFailed(false);
    void getThumbnail(path)
      .then((response) => {
        if (cancelled) return;
        setSrc(
          toAssetUrl(
            response.resolved_path,
            response.is_converted ? Date.now() : undefined,
          ),
        );
      })
      .catch(() => {
        if (!cancelled) setFailed(true);
      });
    return () => {
      cancelled = true;
    };
  }, [visible, path]);

  return { holder, src: failed ? "" : src, failed, onImageError: () => setFailed(true) };
}

export interface FilmstripProps {
  photos: PhotoEntry[];
  totalCount: number;
  activePath: string | null;
  selected: Set<string>;
  exported: Set<string>;
  overridden?: Set<string>;
  query: string;
  onQueryChange: (query: string) => void;
  onActivate: (photo: PhotoEntry, index: number) => void;
  onToggleSelect: (path: string) => void;
  onReveal: (path: string) => void;
  onRemove: (path: string) => void;
  onRemoveSelected: () => void;
  onSelectAll: () => void;
  onInvert: () => void;
  onClear: () => void;
}

export function Filmstrip({
  photos,
  totalCount,
  activePath,
  selected,
  exported,
  overridden,
  query,
  onQueryChange,
  onActivate,
  onToggleSelect,
  onReveal,
  onRemove,
  onRemoveSelected,
  onSelectAll,
  onInvert,
  onClear,
}: FilmstripProps) {
  const [filter, setFilter] = React.useState<PhotoFilter>("all");
  const visiblePhotos = filterPhotos(photos, filter, selected, exported, overridden);
  const selectedCount = selected.size;

  return (
    <section className="flex h-36 shrink-0 flex-col border-t border-studio-hairline bg-studio-panel">
      {/* Compact toolbar */}
      <div className="flex min-h-9 shrink-0 flex-wrap items-center gap-2 border-b border-studio-hairline px-3">
        <span className="shrink-0 text-[11px] text-muted-foreground">
          已导入 <span className="font-medium text-foreground">{totalCount}</span> 张
          <span className="mx-1.5 text-studio-hairline">·</span>
          已选中{" "}
          <span className="font-medium text-foreground">{selectedCount}</span> 张
        </span>

        <div className="relative ml-2 w-52">
          <Search className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground" />
          <Input
            aria-label="搜索照片文件名"
            value={query}
            onChange={(event) => onQueryChange(event.target.value)}
            placeholder="搜索文件名…"
            className="h-7 border-studio-hairline bg-studio-raised pl-7 text-xs"
          />
        </div>

        <select aria-label="照片筛选" value={filter}
          onChange={(event) => setFilter(event.target.value as PhotoFilter)}
          className="h-7 rounded-md border border-studio-hairline bg-studio-raised px-1 text-xs">
          <option value="all">全部照片</option>
          <option value="selected">已选中</option>
          <option value="unselected">未选中</option>
          <option value="exported">已导出</option>
          <option value="overridden">有单图覆写</option>
        </select>
        <span role="status" className="text-[11px] text-muted-foreground">显示 {visiblePhotos.length} 张</span>

        <div className="ml-auto flex items-center gap-1">
          <Button
            variant="ghost"
            size="sm"
            onClick={onSelectAll}
            className="h-7 px-2 text-[11px]"
          >
            全选
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={onInvert}
            className="h-7 px-2 text-[11px]"
          >
            反选
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={onClear}
            disabled={selectedCount === 0}
            className="h-7 px-2 text-[11px]"
          >
            清空
          </Button>
        </div>
      </div>

      {/* The strip itself */}
      <div role="group" aria-label="照片缩略图" tabIndex={0}
        aria-keyshortcuts="Control+A Meta+A Delete"
        onKeyDown={(event) => {
          if (event.defaultPrevented || event.altKey || event.shiftKey) return;
          if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "a") {
            event.preventDefault();
            onSelectAll();
          } else if (!event.ctrlKey && !event.metaKey && event.key === "Delete") {
            event.preventDefault();
            event.currentTarget.focus();
            onRemoveSelected();
          }
        }}
        className="scrollbar-thin min-h-0 flex-1 overflow-x-auto overflow-y-hidden px-3 py-1.5 focus-visible:outline-ring">
        {visiblePhotos.length === 0 ? (
          <div className="flex h-full items-center justify-center text-[11px] text-muted-foreground">
            {totalCount === 0 ? "还没有导入照片" : "没有匹配的照片"}
          </div>
        ) : (
          <div className="flex h-full items-stretch gap-2">
            {visiblePhotos.map((photo, index) => (
              <FilmstripCard
                key={photo.path}
                photo={photo}
                active={photo.path === activePath}
                checked={selected.has(photo.path)}
                exported={exported.has(photo.path)}
                overridden={overridden?.has(photo.path) ?? false}
                onActivate={() => onActivate(photo, index)}
                onToggleSelect={() => onToggleSelect(photo.path)}
                onReveal={() => onReveal(photo.path)}
                onRemove={() => onRemove(photo.path)}
              />
            ))}
          </div>
        )}
      </div>
    </section>
  );
}

interface FilmstripCardProps {
  photo: PhotoEntry;
  active: boolean;
  checked: boolean;
  exported: boolean;
  overridden: boolean;
  onActivate: () => void;
  onToggleSelect: () => void;
  onReveal: () => void;
  onRemove: () => void;
}

function FilmstripCard({
  photo,
  active,
  checked,
  exported,
  overridden,
  onActivate,
  onToggleSelect,
  onReveal,
  onRemove,
}: FilmstripCardProps) {
  const { holder, src, failed, onImageError } = useThumbnail(photo.path);
  const [dimensions, setDimensions] = React.useState<{ src: string; ratio: number }>();
  const ratio = dimensions?.src === src ? dimensions.ratio : undefined;
  const imageHeight = 64;
  const cardWidth = ratio ? Math.max(44, imageHeight * ratio + 2) : 112;
  const narrow = cardWidth < 66;

  return (
    <div
      ref={holder}
      className={cn(
        "group flex shrink-0 self-start cursor-pointer flex-col overflow-hidden rounded-md border bg-studio-raised transition-colors",
        active
          ? "border-primary/70 ring-2 ring-primary shadow-lg shadow-primary/10"
          : "border-studio-hairline hover:border-muted-foreground/40",
      )}
      style={{ width: cardWidth }}
      onClick={onActivate}
      title={photo.name}
    >
      {/* Thumbnail image area */}
      <div className="relative flex shrink-0 justify-center overflow-hidden bg-studio-canvas" style={{ height: imageHeight }}>
        {src ? (
          <img
            src={src}
            alt={photo.name}
            draggable={false}
            className="h-full w-auto max-w-full object-contain"
            onLoad={({ currentTarget }) => {
              if (currentTarget.naturalHeight > 0) {
                setDimensions({ src, ratio: currentTarget.naturalWidth / currentTarget.naturalHeight });
              }
            }}
            onError={onImageError}
          />
        ) : (
          <div className="studio-checkerboard flex size-full items-center justify-center">
            {failed ? (
              <ImageOff className="size-4 text-muted-foreground/70" />
            ) : (
              <Loader2 className="size-4 animate-spin text-muted-foreground/50" />
            )}
          </div>
        )}

        {/* Selection checkbox */}
        <div
          className="absolute top-1 left-1"
          onClick={(event) => event.stopPropagation()}
        >
          <Checkbox
            checked={checked}
            onCheckedChange={onToggleSelect}
            aria-label={`选择 ${photo.name}`}
            className="size-3.5 border-white/50 bg-black/40 shadow-sm backdrop-blur data-[state=checked]:border-primary data-[state=checked]:bg-primary"
          />
        </div>

        {/* Exported / Per-photo override badges */}
        <div className={cn("absolute top-1 right-1 flex items-center gap-1", narrow && "flex-col")}>
          {overridden ? (
            <span
              title="已应用单图独立覆写"
              className="size-2.5 rounded-full bg-amber-400 ring-1 ring-black/40 shadow"
            />
          ) : null}
          {exported ? (
            <span className="flex size-4 items-center justify-center rounded-full bg-success text-success-foreground shadow">
              <Check className="size-2.5" strokeWidth={3} />
            </span>
          ) : null}
        </div>

        {/* Hover actions */}
        <div className={cn(
          "absolute inset-x-0 bottom-0 flex items-center justify-center gap-1.5 bg-gradient-to-t from-black/75 via-black/35 to-transparent p-1.5 opacity-0 transition-opacity group-hover:opacity-100 group-focus-within:opacity-100",
          narrow && "gap-1 px-0.5",
        )}>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="icon-sm"
                variant="secondary"
                className={cn("size-6 border-0 bg-white/90 text-black shadow hover:bg-white", narrow && "size-4 p-0")}
                onClick={(event) => {
                  event.stopPropagation();
                  onReveal();
                }}
              >
                <FolderOpen className="size-3" />
              </Button>
            </TooltipTrigger>
            <TooltipContent>在文件管理器中显示</TooltipContent>
          </Tooltip>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="icon-sm"
                variant="secondary"
                className={cn("size-6 border-0 bg-white/90 text-black shadow hover:bg-white", narrow && "size-4 p-0")}
                onClick={(event) => {
                  event.stopPropagation();
                  onRemove();
                }}
              >
                <Trash2 className="size-3" />
              </Button>
            </TooltipTrigger>
            <TooltipContent>移除</TooltipContent>
          </Tooltip>
        </div>
      </div>

      {/* File name below thumbnail */}
      <div
        className={cn(
          "shrink-0 truncate border-t border-studio-hairline/60 px-1.5 py-1 text-center text-[10px] leading-tight",
          active ? "font-medium text-foreground" : "text-muted-foreground",
        )}
      >
        {photo.name}
      </div>
    </div>
  );
}

/** Small helper used by the empty state of the strip. */
export function FilmstripEmptyHint({ onClear }: { onClear: () => void }) {
  return (
    <Button variant="ghost" size="sm" onClick={onClear} className="gap-1.5 text-xs">
      <X className="size-3.5" />
      清空
    </Button>
  );
}

import * as React from "react";
import {
  Aperture,
  Check,
  CloudDownload,
  FolderOpen,
  FolderPlus,
  Images,
  Loader2,
  Moon,
  ScanEye,
  Sun,
} from "lucide-react";

import { useTheme } from "@/components/theme-provider";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import type { AutoSaveStatus } from "@/hooks/use-config";
import { cn } from "@/lib/utils";

export interface TopToolbarProps {
  appVersion?: string;
  activeName: string;
  activeIndex: number;
  activeTotal: number;
  comparing: boolean;
  zoomActual: boolean;
  exportCount: number;
  exporting: boolean;
  outputFolder: string;
  saveStatus: AutoSaveStatus;
  onImportFiles: () => void;
  onImportFolder: () => void;
  onCompareChange: (comparing: boolean) => void;
  onToggleZoom: () => void;
  onRevealOutput: () => void;
  onExport: () => void;
}

/** Subtle indicator that tells the user whether the config has been persisted. */
function AutoSaveIndicator({ status }: { status: AutoSaveStatus }) {
  if (status === "idle") return null;

  if (status === "saving") {
    return (
      <span className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
        <Loader2 className="size-3 animate-spin" />
        保存中...
      </span>
    );
  }

  if (status === "error") {
    return (
      <span className="flex items-center gap-1.5 text-[11px] text-destructive">
        保存失败
      </span>
    );
  }

  return (
    <span className="flex items-center gap-1.5 text-[11px] text-muted-foreground">
      <Check className="size-3 text-success" />
      已自动保存
    </span>
  );
}

export function TopToolbar({
  appVersion,
  activeName,
  activeIndex,
  activeTotal,
  comparing,
  zoomActual,
  exportCount,
  exporting,
  outputFolder,
  saveStatus,
  onImportFiles,
  onImportFolder,
  onCompareChange,
  onToggleZoom,
  onRevealOutput,
  onExport,
}: TopToolbarProps) {
  const { resolvedTheme, toggleTheme } = useTheme();
  const comparePointerDown = React.useRef(false);
  const compareRef = React.useRef(onCompareChange);
  compareRef.current = onCompareChange;

  const pressCompare = React.useCallback(() => {
    if (comparePointerDown.current) return;
    comparePointerDown.current = true;
    compareRef.current(true);
  }, []);

  const releaseCompare = React.useCallback(() => {
    if (!comparePointerDown.current) return;
    comparePointerDown.current = false;
    compareRef.current(false);
  }, []);

  // Never leave the canvas stuck in compare mode when the pointer leaves.
  React.useEffect(() => {
    const stop = () => releaseCompare();
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
    return () => {
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
    };
  }, [releaseCompare]);

  return (
    <header className="flex h-12 shrink-0 items-center gap-3 border-b border-studio-hairline bg-studio-panel px-3">
      {/* Left — identity and import actions */}
      <div className="flex shrink-0 items-center gap-2">
        <div className="flex size-7 items-center justify-center rounded-md bg-primary/15 text-primary ring-1 ring-inset ring-primary/30">
          <Aperture className="size-4" />
        </div>
        <div className="flex items-center gap-1.5">
          <span className="text-[13px] font-semibold tracking-tight">
            Semi-Utils Pro
          </span>
          {appVersion ? (
            <Badge
              variant="muted"
              className="h-5 border border-studio-hairline px-1.5 text-[10px] font-normal text-muted-foreground"
            >
              v{appVersion}
            </Badge>
          ) : null}
        </div>
        <div className="mx-1 h-5 w-px bg-studio-hairline" />
        <Button
          variant="ghost"
          size="sm"
          onClick={onImportFiles}
          className="h-8 gap-1.5 px-2.5 text-xs"
        >
          <Images className="size-3.5" />
          导入照片
        </Button>
        <Button
          variant="ghost"
          size="sm"
          onClick={onImportFolder}
          className="h-8 gap-1.5 px-2.5 text-xs"
        >
          <FolderPlus className="size-3.5" />
          导入文件夹
        </Button>
      </div>

      {/* Center — the active photo */}
      <div className="flex min-w-0 flex-1 items-center justify-center gap-2">
        {activeTotal > 0 ? (
          <>
            <span className="truncate text-xs font-medium" title={activeName}>
              {activeName}
            </span>
            <span className="shrink-0 text-[11px] tabular-nums text-muted-foreground">
              {activeIndex + 1} / {activeTotal}
            </span>
            <div className="mx-1 h-4 w-px bg-studio-hairline" />
            <Tooltip>
              <TooltipTrigger asChild>
                <Button
                  variant={comparing ? "secondary" : "ghost"}
                  size="sm"
                  className={cn(
                    "h-8 gap-1.5 px-2.5 text-xs",
                    comparing && "bg-primary/15 text-primary",
                  )}
                  onPointerDown={pressCompare}
                  onPointerUp={releaseCompare}
                  onPointerLeave={releaseCompare}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      pressCompare();
                    }
                  }}
                  onKeyUp={(event) => {
                    if (event.key === "Enter" || event.key === " ") {
                      event.preventDefault();
                      releaseCompare();
                    }
                  }}
                >
                  <ScanEye className="size-3.5" />
                  按住对比原图
                </Button>
              </TooltipTrigger>
              <TooltipContent side="bottom">
                按住空格键也可对比原图
              </TooltipContent>
            </Tooltip>
            <Button
              variant="ghost"
              size="sm"
              className="h-8 px-2.5 text-xs tabular-nums"
              onClick={onToggleZoom}
            >
              {zoomActual ? "100%" : "适配"}
            </Button>
          </>
        ) : (
          <span className="truncate text-[11px] text-muted-foreground">
            导入照片后即可实时预览水印效果
          </span>
        )}
      </div>

      {/* Right — output, theme and the primary action */}
      <div className="flex shrink-0 items-center gap-2">
        <AutoSaveIndicator status={saveStatus} />
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="sm"
              onClick={onRevealOutput}
              className="h-8 max-w-[220px] gap-1.5 px-2.5 text-xs"
            >
              <FolderOpen className="size-3.5" />
              <span className="max-w-[160px] truncate">
                {outputFolder || "输出目录"}
              </span>
            </Button>
          </TooltipTrigger>
          <TooltipContent side="bottom">在文件管理器中打开输出目录</TooltipContent>
        </Tooltip>
        <Button
          variant="ghost"
          size="icon-sm"
          onClick={toggleTheme}
          aria-label="切换主题"
          className="size-8"
        >
          {resolvedTheme === "dark" ? (
            <Sun className="size-4" />
          ) : (
            <Moon className="size-4" />
          )}
        </Button>
        <Button
          size="sm"
          onClick={onExport}
          disabled={exportCount === 0 || exporting}
          className="h-8 gap-1.5 px-3 text-xs font-semibold"
        >
          {exporting ? (
            <Loader2 className="size-3.5 animate-spin" />
          ) : (
            <CloudDownload className="size-3.5" />
          )}
          批量导出 ({exportCount})
        </Button>
      </div>
    </header>
  );
}

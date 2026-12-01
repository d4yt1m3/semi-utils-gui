import * as React from "react";
import {
  Ban,
  CheckCircle2,
  FolderOpen,
  Loader2,
  MinusCircle,
  XCircle,
} from "lucide-react";

import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { cn } from "@/lib/utils";

export interface ExportBannerProps {
  running: boolean;
  finished: boolean;
  cancelled: boolean;
  total: number;
  processed: number;
  success: number;
  skipped: number;
  failure: number;
  percent: number;
  current: string;
  error: string | null;
  onCancel: () => void;
  onRevealOutput: () => void;
  onDismiss: () => void;
}

function Stat({
  icon,
  label,
  value,
  tone,
}: {
  icon: React.ReactNode;
  label: string;
  value: number;
  tone: string;
}) {
  return (
    <div className="flex items-center gap-1.5">
      <span className={cn("text-muted-foreground", tone)}>{icon}</span>
      <span className="text-[11px] text-muted-foreground">{label}</span>
      <span className="text-[12px] font-semibold tabular-nums">{value}</span>
    </div>
  );
}

export function ExportBanner({
  running,
  finished,
  cancelled,
  total,
  processed,
  success,
  skipped,
  failure,
  percent,
  current,
  error,
  onCancel,
  onRevealOutput,
  onDismiss,
}: ExportBannerProps) {
  if (!running && !finished) return null;

  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-4 z-30 flex justify-center px-6">
      <div className="glass-panel pointer-events-auto w-full max-w-2xl rounded-xl border border-studio-hairline px-4 py-3 shadow-2xl shadow-black/30">
        <div className="flex items-center gap-3">
          {running ? (
            <Loader2 className="size-4 shrink-0 animate-spin text-primary" />
          ) : cancelled ? (
            <Ban className="size-4 shrink-0 text-warning" />
          ) : error ? (
            <XCircle className="size-4 shrink-0 text-destructive" />
          ) : (
            <CheckCircle2 className="size-4 shrink-0 text-success" />
          )}

          <div className="min-w-0 flex-1">
            <div className="flex items-baseline justify-between gap-3">
              <span className="truncate text-xs font-medium">
                {running
                  ? current
                    ? `正在处理 ${current}`
                    : "正在准备批量导出…"
                  : error
                    ? `导出失败: ${error}`
                    : cancelled
                      ? "导出已取消"
                      : "导出完成"}
              </span>
              <span className="shrink-0 text-[11px] tabular-nums text-muted-foreground">
                {processed} / {total} · {Math.round(percent)}%
              </span>
            </div>
            <Progress value={percent} className="mt-2 h-1.5" />
          </div>

          <div className="flex shrink-0 items-center gap-3 border-l border-studio-hairline pl-3">
            <Stat
              icon={<MinusCircle className="size-3.5" />}
              label="总数"
              value={total}
              tone=""
            />
            <Stat
              icon={<CheckCircle2 className="size-3.5 text-success" />}
              label="成功"
              value={success}
              tone=""
            />
            <Stat
              icon={<MinusCircle className="size-3.5 text-warning" />}
              label="跳过"
              value={skipped}
              tone=""
            />
            <Stat
              icon={<XCircle className="size-3.5 text-destructive" />}
              label="失败"
              value={failure}
              tone=""
            />
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            {running ? (
              <Button
                variant="outline"
                size="sm"
                onClick={onCancel}
                className="h-7 gap-1.5 text-[11px]"
              >
                <Ban className="size-3.5" />
                取消任务
              </Button>
            ) : (
              <>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={onRevealOutput}
                  className="h-7 gap-1.5 text-[11px]"
                >
                  <FolderOpen className="size-3.5" />
                  打开输出目录
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={onDismiss}
                  className="h-7 text-[11px]"
                >
                  关闭
                </Button>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

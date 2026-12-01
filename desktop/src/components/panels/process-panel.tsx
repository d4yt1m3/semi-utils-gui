import * as React from "react";
import {
  CircleCheck,
  CircleSlash,
  CircleX,
  FolderOpen,
  Loader2,
  Play,
  Square,
} from "lucide-react";
import { toast } from "sonner";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import type { ProcessState } from "@/hooks/use-process";
import { revealInFileManager } from "@/lib/tauri";
import { cn } from "@/lib/utils";

export interface ProcessPanelProps {
  process: ProcessState;
  selectedCount: number;
  /** Whether the configuration is ready to run (saved, folders set, template picked). */
  configReady: boolean;
  configIssue?: string | null;
  editing: boolean;
  dirty: boolean;
  outputFolder: string;
  onStart: () => void;
  onCancel: () => void;
}

function Stat({
  label,
  value,
  tone,
  icon: Icon,
}: {
  label: string;
  value: number;
  tone: string;
  icon: React.ComponentType<{ className?: string }>;
}) {
  return (
    <div className="flex flex-col items-center gap-1 rounded-md border border-dashed px-2 py-2">
      <div className={cn("flex items-center gap-1", tone)}>
        <Icon className="size-3.5" />
        <span className="text-sm font-semibold tabular-nums">{value}</span>
      </div>
      <span className="text-[11px] text-muted-foreground">{label}</span>
    </div>
  );
}

export function ProcessPanel({
  process,
  selectedCount,
  configReady,
  configIssue,
  editing,
  dirty,
  outputFolder,
  onStart,
  onCancel,
}: ProcessPanelProps) {
  const {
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
  } = process;

  const disabledReason = React.useMemo(() => {
    if (editing) return "配置处于编辑状态，请先保存或退出编辑";
    if (dirty) return "配置有未保存的修改";
    if (!configReady) return configIssue ?? "配置不完整";
    if (selectedCount === 0) return "尚未选择任何文件";
    return null;
  }, [editing, dirty, configReady, configIssue, selectedCount]);

  const handleOpenOutput = async () => {
    if (!outputFolder) {
      toast.error("尚未设置输出目录");
      return;
    }
    try {
      await revealInFileManager(outputFolder);
    } catch (e) {
      toast.error("打开输出目录失败", {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  };

  const statusVariant = running
    ? "default"
    : finished && cancelled
      ? "warning"
      : finished
        ? failure > 0
          ? "warning"
          : "success"
        : configReady
          ? "success"
          : "destructive";

  const statusLabel = running
    ? "执行中"
    : finished && cancelled
      ? "已取消"
      : finished
        ? "已完成"
        : configReady
          ? "就绪"
          : "待配置";

  return (
    <section className="flex shrink-0 flex-col rounded-lg border bg-card shadow-sm">
      <div className="flex h-11 shrink-0 items-center justify-between gap-2 border-b px-3">
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium">批处理执行</span>
          <Badge variant="muted" className="tabular-nums">
            已选 {selectedCount} 个
          </Badge>
        </div>
        <Badge variant={statusVariant}>{statusLabel}</Badge>
      </div>

      <div className="space-y-3 p-3">
        {running ? (
          <div className="space-y-3">
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-xs">
                <span className="truncate text-muted-foreground">
                  {current ? `正在处理：${current}` : "正在处理…"}
                </span>
                <span className="shrink-0 font-medium tabular-nums">
                  {percent.toFixed(0)}%
                </span>
              </div>
              <Progress value={percent} />
              <div className="flex items-center justify-between text-[11px] text-muted-foreground tabular-nums">
                <span>
                  {processed} / {total || selectedCount}
                </span>
                <span>{current}</span>
              </div>
            </div>

            <div className="grid grid-cols-4 gap-1.5">
              <Stat
                label="总数"
                value={total || selectedCount}
                tone="text-muted-foreground"
                icon={Loader2}
              />
              <Stat
                label="成功"
                value={success}
                tone="text-success"
                icon={CircleCheck}
              />
              <Stat
                label="跳过"
                value={skipped}
                tone="text-muted-foreground"
                icon={CircleSlash}
              />
              <Stat
                label="失败"
                value={failure}
                tone="text-destructive"
                icon={CircleX}
              />
            </div>

            <Button
              variant="outline"
              size="sm"
              onClick={onCancel}
              className="w-full text-destructive hover:text-destructive"
            >
              <Square />
              取消任务
            </Button>
          </div>
        ) : finished ? (
          <div className="space-y-3">
            <div className="grid grid-cols-4 gap-1.5">
              <Stat
                label="总数"
                value={total}
                tone="text-muted-foreground"
                icon={CircleCheck}
              />
              <Stat
                label="成功"
                value={success}
                tone="text-success"
                icon={CircleCheck}
              />
              <Stat
                label="跳过"
                value={skipped}
                tone="text-muted-foreground"
                icon={CircleSlash}
              />
              <Stat
                label="失败"
                value={failure}
                tone="text-destructive"
                icon={CircleX}
              />
            </div>
            {error ? (
              <p className="rounded-md border border-destructive/40 bg-destructive/10 px-3 py-2 text-xs text-destructive">
                {error}
              </p>
            ) : null}
            <Button variant="outline" size="sm" onClick={() => void handleOpenOutput()} className="w-full">
              <FolderOpen />
              打开输出目录
            </Button>
          </div>
        ) : (
          <div className="space-y-2.5">
            <Button
              size="sm"
              className="w-full"
              onClick={onStart}
              disabled={disabledReason !== null}
            >
              <Play />
              开始执行
            </Button>
            {disabledReason ? (
              <p className="text-[11px] text-muted-foreground">{disabledReason}</p>
            ) : (
              <p className="text-[11px] text-muted-foreground">
                将处理已选择的 {selectedCount} 个文件
              </p>
            )}
          </div>
        )}
      </div>
    </section>
  );
}

import * as React from "react";
import {
  Ban,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Copy,
  FolderOpen,
  Loader2,
  MinusCircle,
  XCircle,
} from "lucide-react";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { buildProcessReport, type ProcessIssue } from "@/lib/process-events";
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
  /** The failed and skipped files of the finished batch. */
  issues: ProcessIssue[];
  /** How many issues were dropped because the per-file list is bounded. */
  issuesTruncated: number;
  /** Files the backend never processed because the batch was cancelled. */
  cancelledUnprocessed: number;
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
  issues,
  issuesTruncated,
  cancelledUnprocessed,
  onCancel,
  onRevealOutput,
  onDismiss,
}: ExportBannerProps) {
  const [detailsOpen, setDetailsOpen] = React.useState(false);

  // A new batch starts collapsed again.
  React.useEffect(() => {
    if (!finished) setDetailsOpen(false);
  }, [finished]);

  const copyReport = React.useCallback(async () => {
    const report = buildProcessReport({
      total,
      success,
      skipped,
      failure,
      cancelled,
      error,
      issues,
      issuesTruncated,
      cancelledUnprocessed,
    });
    try {
      await navigator.clipboard.writeText(report);
      toast.success("导出报告已复制");
    } catch (err) {
      toast.error("复制报告失败", {
        description: err instanceof Error ? err.message : String(err),
      });
    }
  }, [
    total,
    success,
    skipped,
    failure,
    cancelled,
    error,
    issues,
    issuesTruncated,
    cancelledUnprocessed,
  ]);

  if (!running && !finished) return null;

  const visibleIssues = issues.length + cancelledUnprocessed;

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

        {finished && visibleIssues + issuesTruncated > 0 ? (
          <div className="mt-2 border-t border-studio-hairline pt-2">
            <div className="flex items-center justify-between gap-2">
              <button
                type="button"
                aria-expanded={detailsOpen}
                onClick={() => setDetailsOpen((open) => !open)}
                className="flex items-center gap-1 text-[11px] font-medium text-muted-foreground transition-colors hover:text-foreground"
              >
                {detailsOpen ? (
                  <ChevronUp className="size-3.5" />
                ) : (
                  <ChevronDown className="size-3.5" />
                )}
                查看明细（{visibleIssues}）
              </button>
              <Button
                variant="ghost"
                size="sm"
                className="h-6 gap-1.5 text-[11px]"
                onClick={() => void copyReport()}
              >
                <Copy className="size-3.5" />
                复制报告
              </Button>
            </div>

            {detailsOpen ? (
              <div className="scrollbar-thin mt-1.5 max-h-40 space-y-1 overflow-y-auto rounded-md bg-black/10 p-2">
                {cancelledUnprocessed > 0 ? (
                  <p className="text-[11px] text-muted-foreground">
                    已取消，{cancelledUnprocessed} 个文件未处理。
                  </p>
                ) : null}

                {issues.map((issue, index) => (
                  <div
                    key={`${issue.name}-${index}`}
                    className="flex items-start gap-2 text-[11px]"
                  >
                    <span
                      className={cn(
                        "mt-0.5 shrink-0 rounded px-1 py-0.5 text-[10px]",
                        issue.status === "skipped"
                          ? "bg-warning/15 text-warning"
                          : "bg-destructive/15 text-destructive",
                      )}
                    >
                      {issue.status === "skipped" ? "跳过" : "失败"}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span
                        className="block truncate font-medium"
                        title={issue.outputPath ?? issue.name}
                      >
                        {issue.name}
                      </span>
                      <span
                        className="block truncate text-muted-foreground"
                        title={issue.error ?? undefined}
                      >
                        {issue.error ??
                          (issue.status === "skipped"
                            ? "输出已存在"
                            : "未知错误")}
                      </span>
                    </span>
                  </div>
                ))}

                {issuesTruncated > 0 ? (
                  <p className="text-[11px] text-muted-foreground">
                    另有 {issuesTruncated} 条未在界面中显示。
                  </p>
                ) : null}
              </div>
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}

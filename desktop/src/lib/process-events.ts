/**
 * The pure state machine of the batch export.
 *
 * The `process:event` channel already reports the outcome of every single
 * file (`status`, `output_path`, `error`), but the UI used to keep only the
 * counters. This module turns the events into a `ProcessState` that also
 * remembers *which* files failed or were skipped, so that the export banner
 * can show a report once the batch has finished.
 *
 * Everything in here is pure: no React, no Tauri, no timers.
 */

import type { ProcessEvent, ProcessEventStatus } from "@/lib/types";

/**
 * The maximum number of individual issues that are kept in memory.
 *
 * A batch can hold thousands of files and a failing run can fail all of them.
 * The counters stay exact; only the per-file list is bounded.
 */
export const MAX_PROCESS_ISSUES = 200;

/** One file that did not end up as a successful export. */
export interface ProcessIssue {
  /** The name of the file (the last path segment). */
  name: string;
  /** `failure` or `skipped`. */
  status: Exclude<ProcessEventStatus, "success">;
  /** The reason reported by the backend (`null` when it gave none). */
  error: string | null;
  /** The path the backend wrote to, when it reported one. */
  outputPath: string | null;
}

export interface ProcessStats {
  total: number;
  processed: number;
  success: number;
  skipped: number;
  failure: number;
  percent: number;
  current: string;
}

export interface ProcessState extends ProcessStats {
  running: boolean;
  finished: boolean;
  cancelled: boolean;
  error: string | null;
  batchId: string | null;
  /** The failed and skipped files, in the order they were reported. */
  issues: ProcessIssue[];
  /** How many issues did not fit into {@link issues}. */
  issuesTruncated: number;
  /**
   * Files the backend marked as failed because the batch was cancelled before
   * they were processed. They are aggregated instead of listed one by one.
   */
  cancelledUnprocessed: number;
}

export const INITIAL_PROCESS_STATE: ProcessState = {
  total: 0,
  processed: 0,
  success: 0,
  skipped: 0,
  failure: 0,
  percent: 0,
  current: "",
  running: false,
  finished: false,
  cancelled: false,
  error: null,
  batchId: null,
  issues: [],
  issuesTruncated: 0,
  cancelledUnprocessed: 0,
};

/** The error the backend uses for files it never got to because of a cancel. */
const CANCELLED_ERROR = "已取消";

function appendIssue(state: ProcessState, event: ProcessEvent): ProcessState {
  const status = event.status;
  if (status !== "failure" && status !== "skipped") return state;

  const error = event.error ?? null;
  const name = event.current ?? "";

  // A cancelled batch marks every remaining file as failed. Listing all of
  // them individually would flood the report, so they are aggregated.
  if (error === CANCELLED_ERROR) {
    return { ...state, cancelledUnprocessed: state.cancelledUnprocessed + 1 };
  }

  if (state.issues.length >= MAX_PROCESS_ISSUES) {
    return { ...state, issuesTruncated: state.issuesTruncated + 1 };
  }

  return {
    ...state,
    issues: [
      ...state.issues,
      {
        name,
        status,
        error,
        outputPath: event.output_path ?? null,
      },
    ],
  };
}

/** Applies one `process:event` to the current state. */
export function reduceProcessEvent(
  state: ProcessState,
  event: ProcessEvent,
): ProcessState {
  switch (event.type) {
    case "start":
      return {
        ...INITIAL_PROCESS_STATE,
        batchId: state.batchId,
        running: true,
        total: event.total ?? state.total,
        current: event.current ?? "",
      };
    case "progress": {
      const next: ProcessState = {
        ...state,
        running: true,
        total: event.total ?? state.total,
        processed: event.processed ?? state.processed,
        success: event.success ?? state.success,
        skipped: event.skipped ?? state.skipped,
        failure: event.failure ?? state.failure,
        percent: event.percent ?? state.percent,
        current: event.current ?? state.current,
      };
      return appendIssue(next, event);
    }
    case "complete":
      return {
        ...state,
        running: false,
        finished: true,
        cancelled: event.cancelled ?? state.cancelled,
        total: event.total ?? state.total,
        processed: event.processed ?? state.processed,
        success: event.success ?? state.success,
        skipped: event.skipped ?? state.skipped,
        failure: event.failure ?? state.failure,
        percent: event.percent ?? 100,
        current: "",
        error: event.error ?? null,
      };
    case "error":
      return {
        ...state,
        running: false,
        finished: true,
        error: event.error ?? "批处理执行失败",
        current: "",
      };
    default:
      return state;
  }
}

/** The fields the report needs — `ProcessState` satisfies it as well. */
export type ProcessReportSource = Pick<
  ProcessState,
  | "total"
  | "success"
  | "skipped"
  | "failure"
  | "cancelled"
  | "error"
  | "issues"
  | "issuesTruncated"
  | "cancelledUnprocessed"
>;

/** Builds the plain-text report that the "复制报告" button puts on the clipboard. */
export function buildProcessReport(state: ProcessReportSource): string {
  const lines = [
    `导出${state.cancelled ? "已取消" : "完成"}：共 ${state.total} 个文件，成功 ${state.success}，跳过 ${state.skipped}，失败 ${state.failure}。`,
  ];
  if (state.error) lines.push(`错误：${state.error}`);
  if (state.cancelledUnprocessed > 0) {
    lines.push(`因取消而未处理：${state.cancelledUnprocessed} 个。`);
  }
  if (state.issues.length > 0) {
    lines.push("");
    lines.push(`明细（${state.issues.length} 条）：`);
    for (const issue of state.issues) {
      const label = issue.status === "skipped" ? "跳过" : "失败";
      const reason = issue.error ?? (issue.status === "skipped" ? "输出已存在" : "未知错误");
      lines.push(`[${label}] ${issue.name} — ${reason}`);
    }
  }
  if (state.issuesTruncated > 0) {
    lines.push(`另有 ${state.issuesTruncated} 条未在界面中显示。`);
  }
  return lines.join("\n");
}
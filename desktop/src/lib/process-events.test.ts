import { describe, expect, it } from "vitest";

import {
  INITIAL_PROCESS_STATE,
  MAX_PROCESS_ISSUES,
  buildProcessReport,
  reduceProcessEvent,
  type ProcessState,
} from "@/lib/process-events";
import type { ProcessEvent } from "@/lib/types";

function event(overrides: Partial<ProcessEvent>): ProcessEvent {
  return {
    id: "batch-1",
    type: "progress",
    total: 10,
    processed: 1,
    success: 1,
    skipped: 0,
    failure: 0,
    percent: 10,
    current: "photo.jpg",
    ...overrides,
  } as ProcessEvent;
}

describe("reduceProcessEvent", () => {
  it("starts a new batch with clean counters and keeps the batch id", () => {
    const previous: ProcessState = {
      ...INITIAL_PROCESS_STATE,
      batchId: "old",
      issues: [
        {
          name: "broken.jpg",
          status: "failure",
          error: "boom",
          outputPath: null,
        },
      ],
      issuesTruncated: 3,
      cancelledUnprocessed: 2,
      total: 99,
    };

    const next = reduceProcessEvent(previous, event({ type: "start", total: 7 }));

    expect(next.batchId).toBe("old");
    expect(next.running).toBe(true);
    expect(next.finished).toBe(false);
    expect(next.total).toBe(7);
    expect(next.processed).toBe(0);
    expect(next.issues).toEqual([]);
    expect(next.issuesTruncated).toBe(0);
    expect(next.cancelledUnprocessed).toBe(0);
  });

  it("keeps successful files out of the issue list", () => {
    const state = reduceProcessEvent(
      { ...INITIAL_PROCESS_STATE, running: true },
      event({ status: "success", current: "good.jpg" }),
    );

    expect(state.issues).toEqual([]);
    expect(state.success).toBe(1);
  });

  it("collects failures and skips with their reason and output path", () => {
    let state = reduceProcessEvent(
      { ...INITIAL_PROCESS_STATE, running: true },
      event({
        status: "failure",
        current: "broken.jpg",
        error: "无法解码图片",
        output_path: "/out/broken.jpg",
        processed: 1,
        success: 0,
        failure: 1,
      }),
    );
    state = reduceProcessEvent(
      state,
      event({
        status: "skipped",
        current: "existing.jpg",
        error: null,
        output_path: null,
        processed: 2,
        skipped: 1,
      }),
    );

    expect(state.issues).toEqual([
      {
        name: "broken.jpg",
        status: "failure",
        error: "无法解码图片",
        outputPath: "/out/broken.jpg",
      },
      {
        name: "existing.jpg",
        status: "skipped",
        error: null,
        outputPath: null,
      },
    ]);
  });

  it("bounds the per-file list and counts the dropped entries", () => {
    let state: ProcessState = { ...INITIAL_PROCESS_STATE, running: true };

    for (let index = 0; index < MAX_PROCESS_ISSUES + 5; index += 1) {
      state = reduceProcessEvent(
        state,
        event({
          status: "failure",
          current: `photo-${index}.jpg`,
          error: "boom",
          failure: index + 1,
        }),
      );
    }

    expect(state.issues).toHaveLength(MAX_PROCESS_ISSUES);
    expect(state.issuesTruncated).toBe(5);
    expect(state.failure).toBe(MAX_PROCESS_ISSUES + 5);
  });

  it("aggregates the files that were never processed after a cancel", () => {
    let state: ProcessState = { ...INITIAL_PROCESS_STATE, running: true };

    for (let index = 0; index < 3; index += 1) {
      state = reduceProcessEvent(
        state,
        event({
          status: "failure",
          current: `photo-${index}.jpg`,
          error: "已取消",
          failure: index + 1,
        }),
      );
    }
    state = reduceProcessEvent(
      state,
      event({ status: "failure", current: "real.jpg", error: "磁盘已满" }),
    );

    expect(state.cancelledUnprocessed).toBe(3);
    expect(state.issues).toEqual([
      {
        name: "real.jpg",
        status: "failure",
        error: "磁盘已满",
        outputPath: null,
      },
    ]);
  });

  it("finishes with the final counters of the complete event", () => {
    const state = reduceProcessEvent(
      { ...INITIAL_PROCESS_STATE, running: true, processed: 9 },
      event({
        type: "complete",
        processed: 10,
        success: 7,
        skipped: 1,
        failure: 2,
        percent: 100,
        cancelled: true,
        current: undefined,
      }),
    );

    expect(state.running).toBe(false);
    expect(state.finished).toBe(true);
    expect(state.cancelled).toBe(true);
    expect(state.percent).toBe(100);
    expect(state.success).toBe(7);
    expect(state.failure).toBe(2);
    expect(state.current).toBe("");
  });

  it("records a fatal error", () => {
    const state = reduceProcessEvent(
      { ...INITIAL_PROCESS_STATE, running: true },
      event({ type: "error", error: "模板加载失败" }),
    );

    expect(state.running).toBe(false);
    expect(state.finished).toBe(true);
    expect(state.error).toBe("模板加载失败");
  });
});

describe("buildProcessReport", () => {
  it("summarises the counters, the issues and the truncation", () => {
    const report = buildProcessReport({
      total: 12,
      success: 8,
      skipped: 1,
      failure: 3,
      cancelled: false,
      error: null,
      issues: [
        {
          name: "broken.jpg",
          status: "failure",
          error: "无法解码图片",
          outputPath: null,
        },
        {
          name: "existing.jpg",
          status: "skipped",
          error: null,
          outputPath: null,
        },
      ],
      issuesTruncated: 2,
      cancelledUnprocessed: 1,
    });

    expect(report).toContain("共 12 个文件");
    expect(report).toContain("成功 8");
    expect(report).toContain("因取消而未处理：1 个");
    expect(report).toContain("[失败] broken.jpg — 无法解码图片");
    expect(report).toContain("[跳过] existing.jpg — 输出已存在");
    expect(report).toContain("另有 2 条未在界面中显示");
  });
});
// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ExportBanner } from "@/components/stage/export-banner";
import type { ProcessIssue } from "@/lib/process-events";

const BASE_PROPS = {
  running: false,
  finished: true,
  cancelled: false,
  total: 3,
  processed: 3,
  success: 2,
  skipped: 0,
  failure: 1,
  percent: 100,
  current: "",
  error: null,
  onCancel: () => {},
  onRevealOutput: () => {},
  onDismiss: () => {},
};

const BROKEN: ProcessIssue = {
  name: "broken.jpg",
  status: "failure",
  error: "无法解码图片",
  outputPath: "/out/broken.jpg",
};

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

describe("ExportBanner", () => {
  it("does not render when no batch has run", () => {
    render(
      <ExportBanner
        {...BASE_PROPS}
        running={false}
        finished={false}
        issues={[]}
        issuesTruncated={0}
        cancelledUnprocessed={0}
      />,
    );

    expect(screen.queryByText(/导出完成/)).toBeNull();
  });

  it("shows the counters of a finished batch", () => {
    render(
      <ExportBanner
        {...BASE_PROPS}
        issues={[]}
        issuesTruncated={0}
        cancelledUnprocessed={0}
      />,
    );

    expect(screen.getByText("导出完成")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
    expect(screen.getByText("1")).toBeTruthy();
  });

  it("reveals the failed file and its reason on demand", () => {
    render(
      <ExportBanner
        {...BASE_PROPS}
        issues={[BROKEN]}
        issuesTruncated={0}
        cancelledUnprocessed={0}
      />,
    );

    expect(screen.queryByText("broken.jpg")).toBeNull();
    fireEvent.click(screen.getByText(/查看明细（1）/));

    expect(screen.getByText("broken.jpg")).toBeTruthy();
    expect(screen.getByText("无法解码图片")).toBeTruthy();
    expect(screen.getAllByText("失败").length).toBeGreaterThan(1);
  });

  it("summarises skipped files and cancellations", () => {
    render(
      <ExportBanner
        {...BASE_PROPS}
        issues={[
          {
            name: "existing.jpg",
            status: "skipped",
            error: null,
            outputPath: null,
          },
        ]}
        issuesTruncated={2}
        cancelledUnprocessed={4}
      />,
    );

    expect(screen.getByText(/查看明细（5）/)).toBeTruthy();
    fireEvent.click(screen.getByText(/查看明细/));

    expect(screen.getByText(/4 个文件未处理/)).toBeTruthy();
    expect(screen.getByText("输出已存在")).toBeTruthy();
    expect(screen.getByText(/另有 2 条未在界面中显示/)).toBeTruthy();
  });

  it("copies the report to the clipboard", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(window.navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    render(
      <ExportBanner
        {...BASE_PROPS}
        issues={[BROKEN]}
        issuesTruncated={0}
        cancelledUnprocessed={0}
      />,
    );

    fireEvent.click(screen.getByText("复制报告"));

    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    expect(writeText.mock.calls[0][0]).toContain("broken.jpg");
    expect(writeText.mock.calls[0][0]).toContain("无法解码图片");
  });
});
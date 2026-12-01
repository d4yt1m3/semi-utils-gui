import * as React from "react";
import { toast } from "sonner";

import { cancelProcess, onProcessEvent, startProcess } from "@/lib/tauri";
import type { ProcessEvent, StartProcessPayload } from "@/lib/types";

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
}

const INITIAL: ProcessState = {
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
};

/**
 * Drives a batch export.
 *
 * The hook listens to the `process:event` channel of the Python worker and
 * keeps the counters that are displayed in the export banner.
 */
export function useProcess(onFinished?: () => void) {
  const [state, setState] = React.useState<ProcessState>(INITIAL);
  const finishedRef = React.useRef<(() => void) | undefined>(onFinished);
  finishedRef.current = onFinished;

  React.useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    void onProcessEvent((event: ProcessEvent) => {
      if (cancelled) return;

      setState((prev) => {
        switch (event.type) {
          case "start":
            return {
              ...prev,
              running: true,
              finished: false,
              cancelled: false,
              error: null,
              total: event.total ?? prev.total,
              processed: 0,
              success: 0,
              skipped: 0,
              failure: 0,
              percent: 0,
              current: event.current ?? "",
            };
          case "progress":
            return {
              ...prev,
              running: true,
              total: event.total ?? prev.total,
              processed: event.processed ?? prev.processed,
              success: event.success ?? prev.success,
              skipped: event.skipped ?? prev.skipped,
              failure: event.failure ?? prev.failure,
              percent: event.percent ?? prev.percent,
              current: event.current ?? prev.current,
            };
          case "complete":
            return {
              ...prev,
              running: false,
              finished: true,
              cancelled: event.cancelled ?? prev.cancelled,
              total: event.total ?? prev.total,
              processed: event.processed ?? prev.processed,
              success: event.success ?? prev.success,
              skipped: event.skipped ?? prev.skipped,
              failure: event.failure ?? prev.failure,
              percent: event.percent ?? 100,
              current: "",
              error: event.error ?? null,
            };
          case "error":
            return {
              ...prev,
              running: false,
              finished: true,
              error: event.error ?? "批处理执行失败",
              current: "",
            };
          default:
            return prev;
        }
      });

      if (event.type === "complete" || event.type === "error") {
        finishedRef.current?.();
      }
    }).then((fn) => {
      if (cancelled) {
        fn();
        return;
      }
      unlisten = fn;
    });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const start = React.useCallback(async (payload: StartProcessPayload) => {
    try {
      const batchId = await startProcess(payload);
      setState({
        ...INITIAL,
        running: true,
        batchId,
        total: payload.files.length,
      });
      return batchId;
    } catch (e) {
      const message = e instanceof Error ? e.message : String(e);
      setState((prev) => ({ ...prev, running: false, finished: true, error: message }));
      toast.error("启动批量导出失败", { description: message });
      return null;
    }
  }, []);

  const cancel = React.useCallback(async () => {
    const id = state.batchId;
    if (id) {
      try {
        await cancelProcess(id);
      } catch (e) {
        toast.error("取消任务失败", {
          description: e instanceof Error ? e.message : String(e),
        });
      }
    }
    setState((prev) => ({ ...prev, running: false, cancelled: true }));
  }, [state.batchId]);

  const reset = React.useCallback(() => setState(INITIAL), []);

  return { process: state, start, cancel, reset };
}

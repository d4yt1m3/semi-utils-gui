import * as React from "react";
import { toast } from "sonner";

import {
  INITIAL_PROCESS_STATE,
  reduceProcessEvent,
  type ProcessState,
} from "@/lib/process-events";
import { cancelProcess, onProcessEvent, startProcess } from "@/lib/tauri";
import type { ProcessEvent, StartProcessPayload } from "@/lib/types";

/**
 * Drives a batch export.
 *
 * The hook listens to the `process:event` channel of the Rust engine and
 * keeps both the counters and the per-file failures that are displayed in
 * the export banner. The state itself lives in `lib/process-events.ts` so
 * that the event handling can be unit tested without React or Tauri.
 */
export function useProcess(onFinished?: () => void) {
  const [state, setState] = React.useState<ProcessState>(INITIAL_PROCESS_STATE);
  const finishedRef = React.useRef<(() => void) | undefined>(onFinished);
  finishedRef.current = onFinished;

  React.useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    void onProcessEvent((event: ProcessEvent) => {
      if (cancelled) return;

      setState((prev) => reduceProcessEvent(prev, event));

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
    setState({ ...INITIAL_PROCESS_STATE, running: true, total: payload.files.length });
    try {
      const batchId = await startProcess(payload);
      setState((prev) => ({ ...prev, batchId }));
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
  }, [state.batchId]);

  const reset = React.useCallback(() => setState(INITIAL_PROCESS_STATE), []);

  return { process: state, start, cancel, reset };
}

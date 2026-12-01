import * as React from "react";
import { toast } from "sonner";

import { HeaderBar } from "@/components/layout/header-bar";
import { ConfigPanel } from "@/components/panels/config-panel";
import { FileTreePanel } from "@/components/panels/file-tree-panel";
import { PreviewPanel } from "@/components/panels/preview-panel";
import { ProcessPanel } from "@/components/panels/process-panel";
import { Toaster } from "@/components/ui/sonner";
import { useConfig } from "@/hooks/use-config";
import { useDebouncedValue } from "@/hooks/use-debounced-value";
import {
  collectAllFilePaths,
  useFileTrees,
} from "@/hooks/use-file-trees";
import { usePreview } from "@/hooks/use-preview";
import { useProcess } from "@/hooks/use-process";
import { isTauriRuntime } from "@/lib/tauri";

export default function App() {
  const configApi = useConfig();
  const { config, draft, dirty } = configApi;

  const [editing, setEditing] = React.useState(false);
  const [selected, setSelected] = React.useState<Set<string>>(() => new Set());

  const suffixes = config?.supported_file_suffixes ?? "";
  const debouncedInput = useDebouncedValue(draft.input_folder, 500);
  const debouncedOutput = useDebouncedValue(draft.output_folder, 500);

  const fileTrees = useFileTrees(debouncedInput, debouncedOutput, suffixes);
  const previewApi = usePreview();

  const processApi = useProcess(() => {
    // Refresh the tree so freshly generated output files show up.
    fileTrees.refresh();
  });

  React.useEffect(() => {
    if (!isTauriRuntime()) {
      toast.info("当前为浏览器预览模式", {
        description: "桌面后端不可用，文件与配置操作将被禁用。",
        duration: 6000,
      });
    }
  }, []);

  // Drop selected paths that no longer exist in the tree.
  React.useEffect(() => {
    setSelected((prev) => {
      if (prev.size === 0) return prev;
      const available = new Set(
        collectAllFilePaths(fileTrees.trees.input_files),
      );
      const next = new Set([...prev].filter((path) => available.has(path)));
      return next.size === prev.size ? prev : next;
    });
  }, [fileTrees.trees.input_files]);

  const handleToggle = React.useCallback(
    (paths: string[], checked: boolean) => {
      setSelected((prev) => {
        const next = new Set(prev);
        for (const path of paths) {
          if (checked) next.add(path);
          else next.delete(path);
        }
        return next;
      });
    },
    [],
  );

  const handleSelectAll = React.useCallback(() => {
    setSelected(
      new Set(collectAllFilePaths(fileTrees.trees.input_files)),
    );
  }, [fileTrees.trees.input_files]);

  const handleClear = React.useCallback(() => setSelected(new Set()), []);

  const templateValid = React.useMemo(() => {
    const content = draft.template.trim();
    if (!content) return false;
    try {
      JSON.parse(content);
      return true;
    } catch {
      return false;
    }
  }, [draft.template]);

  const configReady = Boolean(
    draft.input_folder.trim() &&
      draft.output_folder.trim() &&
      draft.template_name.trim() &&
      templateValid,
  );

  const configIssue = React.useMemo(() => {
    if (!draft.input_folder.trim()) return "请先设置输入文件夹";
    if (!draft.output_folder.trim()) return "请先设置输出文件夹";
    if (!draft.template_name.trim()) return "请先选择一个模板";
    if (!templateValid) return "模板内容不是合法的 JSON";
    return null;
  }, [
    draft.input_folder,
    draft.output_folder,
    draft.template_name,
    templateValid,
  ]);

  const handleStart = async () => {
    if (!configReady) {
      toast.error(configIssue ?? "配置不完整");
      return;
    }
    if (selected.size === 0) {
      toast.error("请先选择要处理的文件");
      return;
    }
    await processApi.start({
      files: [...selected],
      input_folder: draft.input_folder,
      output_folder: draft.output_folder,
      template_name: draft.template_name,
      override_existed: draft.override_existed,
      quality: draft.quality,
      subsampling: config?.subsampling ?? 2,
    });
  };

  const handleCancel = () => {
    void processApi.cancel();
  };

  return (
    <div className="flex h-screen flex-col overflow-hidden bg-background">
      <HeaderBar
        appVersion={config?.app_version}
        outputFolder={draft.output_folder}
      />

      <main className="grid min-h-0 flex-1 grid-cols-1 grid-rows-[minmax(0,1fr)] gap-3 overflow-hidden p-3 lg:grid-cols-[minmax(300px,340px)_minmax(320px,1fr)_minmax(320px,400px)]">
        <div className="min-h-0 overflow-hidden rounded-lg border shadow-sm">
          <ConfigPanel
            configApi={configApi}
            editing={editing}
            onEditingChange={setEditing}
          />
        </div>

        <div className="min-h-0 overflow-hidden rounded-lg border shadow-sm">
          <FileTreePanel
            inputFiles={fileTrees.trees.input_files}
            outputFiles={fileTrees.trees.output_files}
            selected={selected}
            loading={fileTrees.loading}
            onToggle={handleToggle}
            onOpenInput={(path) => void previewApi.open(path)}
            onOpenOutput={(path) => void previewApi.open(path)}
            onSelectAll={handleSelectAll}
            onClear={handleClear}
            onRefresh={() => void fileTrees.refresh()}
          />
        </div>

        <div className="grid min-h-0 grid-rows-[minmax(0,1fr)_auto] gap-3 overflow-y-auto">
          <PreviewPanel preview={previewApi.preview} className="min-h-0" />
          <ProcessPanel
            process={processApi.process}
            selectedCount={selected.size}
            configReady={configReady}
            configIssue={configIssue}
            editing={editing}
            dirty={dirty}
            outputFolder={draft.output_folder}
            onStart={() => void handleStart()}
            onCancel={handleCancel}
          />
        </div>
      </main>

      <Toaster />
    </div>
  );
}

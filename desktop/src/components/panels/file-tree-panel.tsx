import * as React from "react";
import { FileOutput, FolderSearch, RefreshCw, Search, X } from "lucide-react";

import { FileTree } from "@/components/file-tree";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { filterTree } from "@/hooks/use-file-trees";
import type { FileTreeNode } from "@/lib/types";
import { cn } from "@/lib/utils";

export interface FileTreePanelProps {
  inputFiles: FileTreeNode[];
  outputFiles: FileTreeNode[];
  selected: Set<string>;
  loading: boolean;
  onToggle: (paths: string[], checked: boolean) => void;
  onOpenInput: (path: string) => void;
  onOpenOutput: (path: string) => void;
  onSelectAll: () => void;
  onClear: () => void;
  onRefresh: () => void;
}

export function FileTreePanel({
  inputFiles,
  outputFiles,
  selected,
  loading,
  onToggle,
  onOpenInput,
  onOpenOutput,
  onSelectAll,
  onClear,
  onRefresh,
}: FileTreePanelProps) {
  const [query, setQuery] = React.useState("");

  const filteredInput = React.useMemo(
    () => filterTree(inputFiles, query),
    [inputFiles, query],
  );
  const filteredOutput = React.useMemo(
    () => filterTree(outputFiles, query),
    [outputFiles, query],
  );

  return (
    <section className="flex h-full min-h-0 flex-col bg-card">
      <div className="flex h-11 shrink-0 items-center justify-between gap-2 border-b px-4">
        <h2 className="text-sm font-semibold">文件列表</h2>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={onRefresh}
              aria-label="刷新文件列表"
              className={cn(loading && "animate-spin")}
            >
              <RefreshCw />
            </Button>
          </TooltipTrigger>
          <TooltipContent>刷新</TooltipContent>
        </Tooltip>
      </div>

      <div className="shrink-0 px-4 pt-3 pb-2">
        <div className="relative">
          <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索文件或文件夹…"
            className="pr-8 pl-8"
          />
          {query ? (
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={() => setQuery("")}
              aria-label="清除搜索"
              className="absolute top-1/2 right-0.5 -translate-y-1/2"
            >
              <X />
            </Button>
          ) : null}
        </div>
      </div>

      {/* Input files */}
      <div className="flex min-h-0 flex-1 flex-col border-t">
        <div className="flex h-10 shrink-0 items-center justify-between gap-2 bg-muted/30 px-4">
          <div className="flex items-center gap-2">
            <span className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
              输入文件
            </span>
            <Badge variant="muted" className="tabular-nums">
              {selected.size} / {countFiles(inputFiles)}
            </Badge>
          </div>
          <div className="flex items-center gap-1">
            <Button
              variant="ghost"
              size="sm"
              className="h-7 px-2 text-xs"
              onClick={onSelectAll}
              disabled={inputFiles.length === 0}
            >
              全选
            </Button>
            <Button
              variant="ghost"
              size="sm"
              className="h-7 px-2 text-xs"
              onClick={onClear}
              disabled={selected.size === 0}
            >
              清空
            </Button>
          </div>
        </div>
        <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto px-2 py-2">
          {loading && inputFiles.length === 0 ? (
            <div className="flex h-full min-h-24 items-center justify-center gap-2 text-sm text-muted-foreground">
              <FolderSearch className="size-4 animate-pulse" />
              正在扫描文件…
            </div>
          ) : (
            <FileTree
              nodes={filteredInput}
              selected={selected}
              onToggle={onToggle}
              onOpen={onOpenInput}
              emptyMessage={
                query ? "没有匹配的文件" : "输入目录中没有可处理的文件"
              }
            />
          )}
        </div>
      </div>

      {/* Output files */}
      <div className="flex min-h-0 flex-1 flex-col border-t">
        <div className="flex h-10 shrink-0 items-center justify-between gap-2 bg-muted/30 px-4">
          <span className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
            输出文件
          </span>
          <Badge variant="muted" className="tabular-nums">
            {countFiles(outputFiles)}
          </Badge>
        </div>
        <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto px-2 py-2">
          <FileTree
            nodes={filteredOutput}
            onOpen={onOpenOutput}
            emptyMessage={query ? "没有匹配的文件" : "尚未生成输出文件"}
            leafIcon={FileOutput}
          />
        </div>
      </div>
    </section>
  );
}

function countFiles(nodes: FileTreeNode[]): number {
  let total = 0;
  const walk = (node: FileTreeNode) => {
    if (node.is_file) {
      total += 1;
      return;
    }
    (node.children ?? []).forEach(walk);
  };
  nodes.forEach(walk);
  return total;
}

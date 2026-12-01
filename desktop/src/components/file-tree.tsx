import * as React from "react";
import {
  ChevronRight,
  FileImage,
  Folder,
  FolderOpen,
  FileOutput,
} from "lucide-react";

import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { revealInFileManager } from "@/lib/tauri";
import type { FileTreeNode } from "@/lib/types";
import { cn } from "@/lib/utils";

export interface FileTreeProps {
  nodes: FileTreeNode[];
  /** Set of selected file paths (absolute). */
  selected?: Set<string>;
  /** Called when a checkbox is toggled; `checked` is the target state. */
  onToggle?: (paths: string[], checked: boolean) => void;
  /** Called when a file node is activated (double click / click on the label). */
  onOpen?: (path: string) => void;
  /** Rendered when there is nothing to show. */
  emptyMessage?: string;
  /** Icon used for leaf nodes. */
  leafIcon?: React.ComponentType<{ className?: string }>;
  /** Whether to show per-folder selection counters (defaults to true when `selected` is provided). */
  showCounts?: boolean;
  /** Whether leaf nodes expose a selection checkbox (defaults to true when `selected` is provided). */
  selectable?: boolean;
  className?: string;
}

/** Collects every file path inside the subtree of `node`. */
function subtreeFiles(node: FileTreeNode): string[] {
  if (node.is_file) return [node.value];
  return (node.children ?? []).flatMap(subtreeFiles);
}

interface TreeNodeProps {
  node: FileTreeNode;
  depth: number;
  selected: Set<string>;
  expanded: Set<string>;
  showCounts: boolean;
  selectable: boolean;
  onToggleExpand: (path: string) => void;
  onToggle: (paths: string[], checked: boolean) => void;
  onOpen?: (path: string) => void;
  leafIcon: React.ComponentType<{ className?: string }>;
}

function TreeNode({
  node,
  depth,
  selected,
  expanded,
  showCounts,
  selectable,
  onToggleExpand,
  onToggle,
  onOpen,
  leafIcon: LeafIcon,
}: TreeNodeProps) {
  const isFolder = !node.is_file;
  const isExpanded = expanded.has(node.value);
  const children = node.children ?? [];

  const files = React.useMemo(() => subtreeFiles(node), [node]);
  const selectedCount = React.useMemo(
    () => files.reduce((acc, file) => (selected.has(file) ? acc + 1 : acc), 0),
    [files, selected],
  );

  const allSelected = files.length > 0 && selectedCount === files.length;
  const partiallySelected = selectedCount > 0 && selectedCount < files.length;

  const handleCheck = (checked: boolean) => {
    onToggle(files, checked);
  };

  const handleReveal = async (event: React.MouseEvent) => {
    event.stopPropagation();
    try {
      await revealInFileManager(node.value);
    } catch {
      /* the backend may not support revealing folders — ignore silently */
    }
  };

  return (
    <div className="select-none">
      <div
        className={cn(
          "group flex items-center gap-1.5 rounded-md py-1 pr-1 transition-colors hover:bg-accent/60",
          "has-[button:focus-visible]:ring-2 has-[button:focus-visible]:ring-ring/40",
        )}
        style={{ paddingLeft: `${depth * 14 + 4}px` }}
      >
        {isFolder ? (
          <span className="flex size-5 shrink-0 items-center justify-center">
            {selectable ? (
              <Checkbox
                checked={allSelected}
                indeterminate={partiallySelected}
                onCheckedChange={(value) =>
                  handleCheck(value === true || value === "indeterminate")
                }
                aria-label={`选择文件夹 ${node.label}`}
                className="size-[15px]"
              />
            ) : null}
          </span>
        ) : (
          <span className="size-5 shrink-0" />
        )}

        {isFolder ? (
          <button
            type="button"
            onClick={() => onToggleExpand(node.value)}
            className="flex size-5 shrink-0 items-center justify-center rounded text-muted-foreground transition-transform hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
            aria-label={isExpanded ? "收起文件夹" : "展开文件夹"}
          >
            <ChevronRight
              className={cn(
                "size-4 transition-transform duration-200",
                isExpanded && "rotate-90",
              )}
            />
          </button>
        ) : (
          <span className="flex size-5 shrink-0 items-center justify-center">
            {selectable ? (
              <Checkbox
                checked={allSelected}
                indeterminate={partiallySelected}
                onCheckedChange={(value) =>
                  handleCheck(value === true || value === "indeterminate")
                }
                aria-label={`选择 ${node.label}`}
                className="size-[15px]"
              />
            ) : null}
          </span>
        )}

        {isFolder ? (
          <button
            type="button"
            onClick={() => onToggleExpand(node.value)}
            className="flex min-w-0 flex-1 items-center gap-2 text-left"
          >
            {isExpanded ? (
              <FolderOpen className="size-4 shrink-0 text-primary/80" />
            ) : (
              <Folder className="size-4 shrink-0 text-muted-foreground" />
            )}
            <span
              className={cn(
                "truncate text-sm",
                isFolder ? "font-medium" : "text-foreground/90",
              )}
            >
              {node.label}
            </span>
            {isFolder && showCounts ? (
              <span className="shrink-0 text-[11px] text-muted-foreground tabular-nums">
                {selectedCount}/{files.length}
              </span>
            ) : null}
          </button>
        ) : (
          <button
            type="button"
            onClick={() => onOpen?.(node.value)}
            onDoubleClick={() => onOpen?.(node.value)}
            className="flex min-w-0 flex-1 items-center gap-2 text-left focus-visible:outline-none"
          >
            <LeafIcon className="size-4 shrink-0 text-muted-foreground" />
            <span
              className={cn(
                "truncate text-sm",
                selected.has(node.value)
                  ? "font-medium text-primary"
                  : "text-foreground/90",
              )}
            >
              {node.label}
            </span>
          </button>
        )}

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={handleReveal}
              className="shrink-0 opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100"
              aria-label="在文件管理器中显示"
            >
              <FolderOpen />
            </Button>
          </TooltipTrigger>
          <TooltipContent>在文件管理器中显示</TooltipContent>
        </Tooltip>
      </div>

      {isFolder && isExpanded && children.length > 0 ? (
        <div className="mt-0.5 space-y-px">
          {children.map((child) => (
            <TreeNode
              key={child.value}
              node={child}
              depth={depth + 1}
              selected={selected}
              expanded={expanded}
              showCounts={showCounts}
              selectable={selectable}
              onToggleExpand={onToggleExpand}
              onToggle={onToggle}
              onOpen={onOpen}
              leafIcon={LeafIcon}
            />
          ))}
        </div>
      ) : null}
    </div>
  );
}

export function FileTree({
  nodes,
  selected,
  onToggle,
  onOpen,
  emptyMessage = "暂无文件",
  leafIcon,
  showCounts,
  selectable,
  className,
}: FileTreeProps) {
  const [expanded, setExpanded] = React.useState<Set<string>>(() => new Set());
  const withCounts = showCounts ?? selected !== undefined;
  const isSelectable = selectable ?? selected !== undefined;

  // Auto-expand the first level so the tree is immediately explorable.
  React.useEffect(() => {
    setExpanded((prev) => {
      const next = new Set(prev);
      for (const node of nodes) {
        if (!node.is_file) next.add(node.value);
      }
      return next;
    });
  }, [nodes]);

  const toggleExpand = React.useCallback((path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }, []);

  if (nodes.length === 0) {
    return (
      <div
        className={cn(
          "flex h-full min-h-24 items-center justify-center px-4 py-8 text-center text-sm text-muted-foreground",
          className,
        )}
      >
        {emptyMessage}
      </div>
    );
  }

  return (
    <div className={cn("space-y-px", className)}>
      {nodes.map((node) => (
        <TreeNode
          key={node.value}
          node={node}
          depth={0}
          selected={selected ?? new Set<string>()}
          expanded={expanded}
          showCounts={withCounts}
          selectable={isSelectable}
          onToggleExpand={toggleExpand}
          onToggle={onToggle ?? (() => undefined)}
          onOpen={onOpen}
          leafIcon={leafIcon ?? FileImage}
        />
      ))}
    </div>
  );
}

export { FileOutput };

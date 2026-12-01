import * as React from "react";
import { toast } from "sonner";

import { scanFileTrees } from "@/lib/tauri";
import type { FileTreeNode } from "@/lib/types";

export interface FileTrees {
  input_files: FileTreeNode[];
  output_files: FileTreeNode[];
}

const EMPTY_TREES: FileTrees = { input_files: [], output_files: [] };

export function useFileTrees(
  inputFolder: string,
  outputFolder: string,
  suffixes: string,
) {
  const [trees, setTrees] = React.useState<FileTrees>(EMPTY_TREES);
  const [loading, setLoading] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const [revision, setRevision] = React.useState(0);

  const refresh = React.useCallback(async () => {
    if (!inputFolder && !outputFolder) {
      setTrees(EMPTY_TREES);
      return;
    }
    setLoading(true);
    try {
      const result = await scanFileTrees(inputFolder, outputFolder, suffixes);
      setTrees({
        input_files: result?.input_files ?? [],
        output_files: result?.output_files ?? [],
      });
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setTrees(EMPTY_TREES);
    } finally {
      setLoading(false);
    }
  }, [inputFolder, outputFolder, suffixes]);

  React.useEffect(() => {
    void refresh();
  }, [refresh, revision]);

  const bump = React.useCallback(() => setRevision((r) => r + 1), []);

  // Surface backend scan failures without spamming the user on every keystroke.
  React.useEffect(() => {
    if (error) {
      toast.error("扫描文件失败", { description: error });
    }
  }, [error]);

  return { trees, loading, error, refresh, bump };
}

/* ------------------------------------------------------------------ */
/* Tree helpers                                                        */
/* ------------------------------------------------------------------ */

/** Returns every file path contained in the subtree of `node`. */
export function collectFilePaths(node: FileTreeNode): string[] {
  if (node.is_file) return [node.value];
  const children = node.children ?? [];
  return children.flatMap((child) => collectFilePaths(child));
}

/** Returns every file path of the forest. */
export function collectAllFilePaths(nodes: FileTreeNode[]): string[] {
  return nodes.flatMap((node) => collectFilePaths(node));
}

/**
 * Filters a tree by a case-insensitive label query, keeping the ancestors of
 * any matching node so the hierarchy stays navigable.
 */
export function filterTree(
  nodes: FileTreeNode[],
  query: string,
): FileTreeNode[] {
  const q = query.trim().toLowerCase();
  if (!q) return nodes;

  const walk = (node: FileTreeNode): FileTreeNode | null => {
    if (node.is_file) {
      return node.label.toLowerCase().includes(q) ? node : null;
    }
    const children = (node.children ?? [])
      .map(walk)
      .filter((child): child is FileTreeNode => child !== null);
    if (children.length > 0) {
      return { ...node, children };
    }
    return node.label.toLowerCase().includes(q) ? node : null;
  };

  return nodes.map(walk).filter((node): node is FileTreeNode => node !== null);
}

import * as React from "react";
import { toast } from "sonner";

import { expandImportPaths, pickFiles, pickFolder } from "@/lib/tauri";
import type { PhotoEntry } from "@/lib/types";

const DEFAULT_SUFFIXES = ".jpeg,.jpg,.png,.heic";

export interface LibraryState {
  /** Every imported photo, newest first. */
  photos: PhotoEntry[];
  /** Index of the photo that is shown on the center canvas. */
  activeIndex: number;
  /** Paths of the photos that will be exported. */
  selected: Set<string>;
  /** Free text filter applied to the filmstrip. */
  query: string;
  /** Paths that have already been exported during this session. */
  exported: Set<string>;
}

export interface UseLibraryResult extends LibraryState {
  activePhoto: PhotoEntry | null;
  filteredPhotos: PhotoEntry[];
  importFiles: () => Promise<void>;
  importFolder: () => Promise<void>;
  importPaths: (paths: string[]) => Promise<void>;
  removePhoto: (path: string) => void;
  removeSelected: () => void;
  toggleSelect: (path: string) => void;
  setActiveIndex: (index: number) => void;
  stepActive: (delta: number) => void;
  selectAll: () => void;
  invertSelection: () => void;
  clearSelection: () => void;
  setQuery: (query: string) => void;
  markExported: (paths: string[]) => void;
  clearExported: () => void;
}

function suffixList(suffixes: string | undefined): string[] {
  const raw = suffixes && suffixes.trim() ? suffixes : DEFAULT_SUFFIXES;
  return raw
    .split(",")
    .map((item) => item.trim().toLowerCase())
    .filter(Boolean);
}

function sortPhotos(photos: PhotoEntry[]): PhotoEntry[] {
  return [...photos].sort((a, b) => {
    if (b.mtime !== a.mtime) return b.mtime - a.mtime;
    return a.name.localeCompare(b.name, "zh-Hans-CN");
  });
}

/**
 * Holds every imported photo together with the selection state.
 *
 * The hook also knows how to bring new photos into the library — from the
 * file picker, the folder picker or a native drag & drop.
 */
export function useLibrary(suffixes?: string): UseLibraryResult {
  const [photos, setPhotos] = React.useState<PhotoEntry[]>([]);
  const [activeIndex, setActiveIndexState] = React.useState(0);
  const [selected, setSelected] = React.useState<Set<string>>(() => new Set());
  const [query, setQuery] = React.useState("");
  const [exported, setExported] = React.useState<Set<string>>(() => new Set());

  const suffixesRef = React.useRef(suffixes);
  suffixesRef.current = suffixes;

  const importPaths = React.useCallback(async (paths: string[]) => {
    const list = paths.filter(Boolean);
    if (list.length === 0) return;

    let entries: PhotoEntry[] = [];
    try {
      entries = await expandImportPaths(list, suffixList(suffixesRef.current));
    } catch (e) {
      toast.error("导入失败", {
        description: e instanceof Error ? e.message : String(e),
      });
      return;
    }

    if (!entries || entries.length === 0) {
      toast.info("没有找到可处理的照片");
      return;
    }

    setPhotos((prev) => {
      const known = new Set(prev.map((photo) => photo.path));
      const merged = [...prev];
      for (const entry of entries) {
        if (known.has(entry.path)) continue;
        known.add(entry.path);
        merged.push(entry);
      }
      const sorted = sortPhotos(merged);
      return sorted;
    });

    setSelected((prev) => {
      const next = new Set(prev);
      for (const entry of entries) next.add(entry.path);
      return next;
    });

    toast.success(`已导入 ${entries.length} 张照片`);
  }, []);

  const importFiles = React.useCallback(async () => {
    try {
      const files = await pickFiles();
      if (!files || files.length === 0) return;
      await importPaths(files);
    } catch (e) {
      toast.error("选择照片失败", {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  }, [importPaths]);

  const importFolder = React.useCallback(async () => {
    try {
      const folder = await pickFolder();
      if (!folder) return;
      await importPaths([folder]);
    } catch (e) {
      toast.error("选择文件夹失败", {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  }, [importPaths]);

  // Keep the active index inside the bounds of the library.
  React.useEffect(() => {
    setActiveIndexState((current) =>
      Math.min(current, Math.max(photos.length - 1, 0)),
    );
  }, [photos.length]);

  const removePhotos = (paths: ReadonlySet<string>) => {
    if (paths.size === 0) return;
    const remaining = photos.filter((photo) => !paths.has(photo.path));
    const beforeActive = photos.slice(0, activeIndex)
      .filter((photo) => !paths.has(photo.path)).length;
    setPhotos(remaining);
    setActiveIndexState(Math.max(0, Math.min(beforeActive, remaining.length - 1)));
    setSelected((prev) => new Set([...prev].filter((path) => !paths.has(path))));
  };

  const removePhoto = (path: string) => removePhotos(new Set([path]));
  const removeSelected = () => removePhotos(selected);

  const toggleSelect = React.useCallback((path: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }, []);

  const setActiveIndex = React.useCallback((index: number) => {
    setActiveIndexState(Math.max(0, index));
  }, []);

  const stepActive = React.useCallback(
    (delta: number) => {
      setActiveIndexState((current) => {
        const total = photos.length;
        if (total === 0) return 0;
        const next = current + delta;
        if (next < 0) return total - 1;
        if (next >= total) return 0;
        return next;
      });
    },
    [photos.length],
  );

  const selectAll = React.useCallback(() => {
    setSelected((prev) => {
      const next = new Set(prev);
      for (const photo of photos) next.add(photo.path);
      return next;
    });
  }, [photos]);

  const invertSelection = React.useCallback(() => {
    setSelected((prev) => {
      const next = new Set<string>();
      for (const photo of photos) {
        if (!prev.has(photo.path)) next.add(photo.path);
      }
      return next;
    });
  }, [photos]);

  const clearSelection = React.useCallback(() => setSelected(new Set()), []);

  const markExported = React.useCallback((paths: string[]) => {
    setExported((prev) => {
      const next = new Set(prev);
      for (const path of paths) next.add(path);
      return next;
    });
  }, []);

  const clearExported = React.useCallback(() => setExported(new Set()), []);

  const filteredPhotos = React.useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return photos;
    return photos.filter(
      (photo) =>
        photo.name.toLowerCase().includes(needle) ||
        photo.dir.toLowerCase().includes(needle),
    );
  }, [photos, query]);

  const activePhoto = photos[activeIndex] ?? null;

  return {
    photos,
    activeIndex,
    activePhoto,
    selected,
    query,
    exported,
    filteredPhotos,
    importFiles,
    importFolder,
    importPaths,
    removePhoto,
    removeSelected,
    toggleSelect,
    setActiveIndex,
    stepActive,
    selectAll,
    invertSelection,
    clearSelection,
    setQuery,
    markExported,
    clearExported,
  };
}

export function searchTemplates(names: string[], query: string, labels?: Record<string, string>) {
  const term = query.trim().toLowerCase();
  return names.filter((name) => (labels?.[name] ?? name).toLowerCase().includes(term));
}

export type PhotoFilter = "all" | "selected" | "unselected" | "exported" | "overridden";

export function filterPhotos<T extends { path: string }>(
  photos: T[], filter: PhotoFilter, selected: ReadonlySet<string>,
  exported: ReadonlySet<string>, overridden?: ReadonlySet<string>,
): T[] {
  switch (filter) {
    case "selected": return photos.filter(({ path }) => selected.has(path));
    case "unselected": return photos.filter(({ path }) => !selected.has(path));
    case "exported": return photos.filter(({ path }) => exported.has(path));
    case "overridden": return photos.filter(({ path }) => overridden?.has(path));
    default: return photos;
  }
}

export type SelectionAction = "all" | "invert" | "clear";

export function updateVisibleSelection(
  selected: ReadonlySet<string>, visible: readonly { path: string }[], action: SelectionAction,
) {
  const next = new Set(selected);
  for (const { path } of visible) {
    if (action === "all" || (action === "invert" && !selected.has(path))) next.add(path);
    else next.delete(path);
  }
  return next;
}

export function adjacentPhotoIndex(
  photos: readonly { path: string }[], visible: readonly { path: string }[], current: number, delta: number,
) {
  if (!visible.length) return current;
  const position = visible.findIndex(({ path }) => path === photos[current]?.path);
  const target = position < 0 ? (delta < 0 ? visible.length - 1 : 0)
    : (position + delta + visible.length) % visible.length;
  return photos.findIndex(({ path }) => path === visible[target].path);
}

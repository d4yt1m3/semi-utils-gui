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

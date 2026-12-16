export function decodePreference(raw: string | null): string[] {
  try {
    const value = JSON.parse(raw ?? "null");
    if (value?.version === 1 && Array.isArray(value.items)) {
      return [...new Set<string>(value.items.filter((item: unknown) => typeof item === "string"))];
    }
  } catch {
    // Fall back when storage contains invalid JSON.
  }
  return [];
}

export function readPreference(key: string): string[] {
  try {
    return decodePreference(localStorage.getItem(key));
  } catch {
    return [];
  }
}

export function writePreference(key: string, items: readonly string[]) {
  try {
    localStorage.setItem(key, JSON.stringify({ version: 1, items }));
  } catch {
    // Preferences still work for the current session.
  }
}

export function togglePreference(items: string[], item: string): string[] {
  return items.includes(item) ? items.filter((value) => value !== item) : [...items, item];
}

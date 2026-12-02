import * as React from "react";

import type { TemplateSettingsValue, TextSetting } from "@/lib/style-schema";

type StyleSettings = Record<string, TemplateSettingsValue>;
type StoredSettings = {
  global: StyleSettings;
  photos: Record<string, StyleSettings>;
};
const STORAGE_KEY = "semi-utils-template-settings";

function loadSettings(): StoredSettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) {
      const settings = JSON.parse(raw) as Partial<StoredSettings>;
      return { global: settings.global ?? {}, photos: settings.photos ?? {} };
    }
  } catch {
    // A fresh settings store is sufficient when local storage is unavailable.
  }
  return { global: {}, photos: {} };
}

export function mergeTemplateSettings(
  base?: TemplateSettingsValue,
  local?: TemplateSettingsValue,
): TemplateSettingsValue {
  const text = { ...base?.text };
  for (const [id, setting] of Object.entries(local?.text ?? {})) {
    text[id] = { ...text[id], ...setting };
  }
  return { text, visual: { ...base?.visual, ...local?.visual } };
}

function applyPhotoChange(
  current: TemplateSettingsValue,
  displayed: TemplateSettingsValue,
  next: TemplateSettingsValue,
): TemplateSettingsValue {
  const text = { ...current.text };
  for (const [id, setting] of Object.entries(next.text ?? {})) {
    const previous = displayed.text?.[id];
    if (setting === previous) continue;
    if (Object.keys(setting).length === 0) {
      delete text[id];
      continue;
    }
    const patch: TextSetting = { ...text[id] };
    for (const key of Object.keys(setting) as (keyof TextSetting)[]) {
      if (setting[key] !== previous?.[key]) {
        const value = setting[key];
        if (value === undefined) delete patch[key];
        else Object.assign(patch, { [key]: value });
      }
    }
    if (Object.keys(patch).length > 0) text[id] = patch;
    else delete text[id];
  }

  const visual = { ...current.visual };
  for (const [id, value] of Object.entries(next.visual ?? {})) {
    if (value !== displayed.visual?.[id]) visual[id] = value;
  }
  return { text, visual };
}

export function useTemplateSettings(template: string, photoPath: string | undefined, single: boolean) {
  const [stored, setStored] = React.useState(loadSettings);
  const global = stored.global[template];
  const perPhoto = React.useMemo(() => {
    const result: Record<string, TemplateSettingsValue> = {};
    for (const [path, styles] of Object.entries(stored.photos)) {
      if (styles[template]) result[path] = styles[template];
    }
    return result;
  }, [stored.photos, template]);
  const local = photoPath ? perPhoto[photoPath] : undefined;
  const effective = React.useMemo(
    () => mergeTemplateSettings(global, local),
    [global, local],
  );
  const displayed = single && photoPath ? effective : global ?? {};

  React.useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(stored));
    } catch {
      // Keep the current session usable if disk storage fails.
    }
  }, [stored]);

  const update = (next: TemplateSettingsValue) => {
    setStored((previous) => {
      if (!single || !photoPath) {
        return { ...previous, global: { ...previous.global, [template]: next } };
      }
      const styles = previous.photos[photoPath] ?? {};
      const local = applyPhotoChange(styles[template] ?? {}, displayed, next);
      return {
        ...previous,
        photos: { ...previous.photos, [photoPath]: { ...styles, [template]: local } },
      };
    });
  };

  const reset = () => {
    setStored((previous) => {
      if (single && photoPath) {
        const styles = { ...previous.photos[photoPath] };
        delete styles[template];
        const photos = { ...previous.photos };
        if (Object.keys(styles).length) photos[photoPath] = styles;
        else delete photos[photoPath];
        return { ...previous, photos };
      }
      const global = { ...previous.global };
      delete global[template];
      return { ...previous, global };
    });
  };

  return { global, perPhoto, effective, displayed, update, reset };
}

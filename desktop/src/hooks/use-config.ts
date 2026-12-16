import * as React from "react";
import { toast } from "sonner";

import {
  createTemplate,
  deleteTemplate as deleteTemplateCommand,
  getConfig,
  getTemplate,
  listTemplates,
  saveConfig as saveConfigCommand,
} from "@/lib/tauri";
import type { AppConfigResponse } from "@/lib/types";
import { galleryTemplates, LEGACY_BLUR_TEMPLATES, SMART_BLUR_TEMPLATE } from "@/lib/templates";

export interface ConfigDraft {
  input_folder: string;
  output_folder: string;
  override_existed: boolean;
  quality: number;
  subsampling: number;
  template_name: string;
  template: string;
}

const EMPTY_DRAFT: ConfigDraft = {
  input_folder: "",
  output_folder: "",
  override_existed: false,
  quality: 90,
  subsampling: 2,
  template_name: "",
  template: "",
};

/** Auto-save debounce, in milliseconds. */
export const AUTO_SAVE_DELAY = 350;

export type AutoSaveStatus = "idle" | "saving" | "saved" | "error";

/** Minimal, valid watermark template used when creating a brand new template. */
export function createEmptyTemplateContent(): string {
  const skeleton = [
    {
      processor_name: "watermark",
      color: "white",
      right_bottom: {
        processor_name: "rich_text",
        text: "{{ exif.CameraModelName|default('-') }}",
        color: "#242424",
      },
      right_logo: "{{auto_logo()|replace('\\\\', '/')}}",
    },
  ];
  return `${JSON.stringify(skeleton, null, 2)}\n`;
}

function toDraft(config: AppConfigResponse): ConfigDraft {
  return {
    input_folder: config.input_folder,
    output_folder: config.output_folder,
    override_existed: config.override_existed,
    quality: config.quality,
    subsampling: config.subsampling,
    template_name: config.template_name,
    template: config.template,
  };
}

/**
 * Holds the application configuration.
 *
 * There is no "edit / save" mode any more: every change is applied
 * immediately and persisted automatically after {@link AUTO_SAVE_DELAY}.
 */
export function useConfig() {
  const [config, setConfig] = React.useState<AppConfigResponse | null>(null);
  const [draft, setDraft] = React.useState<ConfigDraft>(EMPTY_DRAFT);
  const [templates, setTemplates] = React.useState<string[]>([]);
  const [loading, setLoading] = React.useState(true);
  const [status, setStatus] = React.useState<AutoSaveStatus>("idle");
  const [error, setError] = React.useState<string | null>(null);

  // Monotonically increasing counter of user edits — used to detect whether
  // the configuration changed again while a save was in flight.
  const versionRef = React.useRef(0);
  const dirtyRef = React.useRef(false);
  const readyRef = React.useRef(false);
  const savedTimerRef = React.useRef<number | null>(null);

  const refreshTemplates = React.useCallback(async () => {
    try {
      const names = await listTemplates();
      setTemplates(Array.isArray(names) ? names : []);
      return names;
    } catch {
      // Outside the desktop runtime the backend simply is not there.
      setTemplates([]);
      return [] as string[];
    }
  }, []);

  const load = React.useCallback(async () => {
    setLoading(true);
    try {
      const cfg = await getConfig();
      setConfig(cfg);
      const names = await refreshTemplates();
      const nextDraft = toDraft(cfg);
      if (LEGACY_BLUR_TEMPLATES.has(cfg.template_name) && names?.includes(SMART_BLUR_TEMPLATE)) {
        try {
          nextDraft.template = await getTemplate(SMART_BLUR_TEMPLATE);
          nextDraft.template_name = SMART_BLUR_TEMPLATE;
        } catch {
          // Retain the old selection if the new template cannot be loaded.
        }
      }
      setDraft(nextDraft);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setTemplates([]);
    } finally {
      setLoading(false);
      readyRef.current = true;
    }
  }, [refreshTemplates]);

  React.useEffect(() => {
    void load();
  }, [load]);

  const patch = React.useCallback((partial: Partial<ConfigDraft>) => {
    versionRef.current += 1;
    dirtyRef.current = true;
    setStatus("saving");
    setDraft((prev) => ({ ...prev, ...partial }));
  }, []);

  /* ---------------------------------------------------------------- */
  /* Auto save                                                         */
  /* ---------------------------------------------------------------- */

  React.useEffect(() => {
    if (!readyRef.current || !dirtyRef.current) return;

    const version = versionRef.current;
    const timer = window.setTimeout(async () => {
      try {
        await saveConfigCommand({
          input_folder: draft.input_folder,
          output_folder: draft.output_folder,
          override_existed: draft.override_existed,
          quality: draft.quality,
          subsampling: draft.subsampling,
          template_name: draft.template_name,
          template: draft.template,
        });
        if (versionRef.current === version) {
          dirtyRef.current = false;
          setStatus("saved");
          if (savedTimerRef.current) window.clearTimeout(savedTimerRef.current);
          savedTimerRef.current = window.setTimeout(() => {
            setStatus((prev) => (prev === "saved" ? "idle" : prev));
          }, 2400);
        }
      } catch (e) {
        if (versionRef.current === version) setStatus("error");
        toast.error("自动保存失败", {
          description: e instanceof Error ? e.message : String(e),
        });
      }
    }, AUTO_SAVE_DELAY);

    return () => window.clearTimeout(timer);
  }, [draft]);

  React.useEffect(
    () => () => {
      if (savedTimerRef.current) window.clearTimeout(savedTimerRef.current);
    },
    [],
  );

  /* ---------------------------------------------------------------- */
  /* Templates                                                         */
  /* ---------------------------------------------------------------- */

  const selectionRequest = React.useRef(0);
  const selectTemplate = React.useCallback(
    async (name: string) => {
      if (!name) return false;
      const request = ++selectionRequest.current;
      try {
        const content = await getTemplate(name);
        if (request !== selectionRequest.current) return false;
        patch({ template_name: name, template: content });
        return true;
      } catch (e) {
        if (request !== selectionRequest.current) return false;
        toast.error("载入模板失败", {
          description: e instanceof Error ? e.message : String(e),
        });
        return false;
      }
    },
    [patch],
  );

  const newTemplate = React.useCallback(
    async (name: string) => {
      const trimmed = name.trim();
      if (!trimmed) {
        toast.error("请输入模板名称");
        return false;
      }
      if (templates.includes(trimmed)) {
        toast.error(`模板「${trimmed}」已存在`);
        return false;
      }
      try {
        const content = createEmptyTemplateContent();
        await createTemplate(trimmed, content);
        await refreshTemplates();
        patch({ template_name: trimmed, template: content });
        toast.success(`模板「${trimmed}」已创建`);
        return true;
      } catch (e) {
        toast.error("创建模板失败", {
          description: e instanceof Error ? e.message : String(e),
        });
        return false;
      }
    },
    [templates, refreshTemplates, patch],
  );

  const saveAsTemplate = React.useCallback(
    async (name: string) => {
      const trimmed = name.trim();
      if (!trimmed) {
        toast.error("请输入模板名称");
        return false;
      }
      try {
        await createTemplate(trimmed, draft.template);
        await refreshTemplates();
        patch({ template_name: trimmed });
        toast.success(`模板已另存为「${trimmed}」`);
        return true;
      } catch (e) {
        toast.error("另存为失败", {
          description: e instanceof Error ? e.message : String(e),
        });
        return false;
      }
    },
    [draft.template, refreshTemplates, patch],
  );

  const removeTemplate = React.useCallback(
    async (name: string) => {
      if (!name) return false;
      try {
        await deleteTemplateCommand(name);
        const next = await refreshTemplates();
        if (draft.template_name === name) {
          const fallback = galleryTemplates(next).find((item) => item !== name) ?? "";
          if (fallback) {
            try {
              const content = await getTemplate(fallback);
              patch({ template_name: fallback, template: content });
            } catch {
              patch({ template_name: fallback, template: "" });
            }
          } else {
            patch({ template_name: "", template: "" });
          }
        }
        toast.success(`模板「${name}」已删除`);
        return true;
      } catch (e) {
        toast.error("删除模板失败", {
          description: e instanceof Error ? e.message : String(e),
        });
        return false;
      }
    },
    [draft.template_name, refreshTemplates, patch],
  );

  /** Applies the content of the template editor to the current template. */
  const applyTemplateContent = React.useCallback(
    (content: string) => {
      patch({ template: content });
    },
    [patch],
  );

  return {
    config,
    draft,
    templates,
    loading,
    status,
    error,
    patch,
    load,
    selectTemplate,
    newTemplate,
    saveAsTemplate,
    removeTemplate,
    applyTemplateContent,
    refreshTemplates,
  };
}

export type UseConfigResult = ReturnType<typeof useConfig>;

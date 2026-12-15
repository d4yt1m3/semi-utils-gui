import * as React from "react";
import { Code2, FilePlus2, Save } from "lucide-react";

import { ExportSettings } from "@/components/inspector/export-settings";
import { PhotoInfo } from "@/components/inspector/photo-info";
import { type EditScope, StyleTweaks } from "@/components/inspector/style-tweaks";
import { TemplateSettings } from "@/components/inspector/template-settings";
import { PostcardSettings } from "@/components/inspector/postcard-settings";
import { POSTCARD_TEMPLATE } from "@/lib/templates";
import { TemplateGallery } from "@/components/inspector/template-gallery";
import { PromptDialog } from "@/components/dialogs";
import { TemplateSourceDialog } from "@/components/template-source-dialog";
import { Button } from "@/components/ui/button";
import type { ExifSummary } from "@/lib/exif";
import type {
  ExifOverrides,
  PhotoEntry,
  PhotoPalette,
  StyleOverrides,
} from "@/lib/types";
import { getStyleSchema, type TemplateSettingsValue } from "@/lib/style-schema";
import { cn } from "@/lib/utils";

export type InspectorTab = "style" | "export" | "info";

export interface InspectorPanelProps {
  templates: string[];
  activeTemplate: string;
  onSelectTemplate: (name: string) => void;
  onDeleteTemplate: (name: string) => void;
  signatureCards: { key: string; name: string }[];
  /** The preview image of every signature card (keyed by the card key). */
  signaturePreviews?: Record<string, string>;
  onAddSignature: () => Promise<void>;
  signatureSettings: React.ReactNode;

  overrides: StyleOverrides;
  templateSettings: TemplateSettingsValue;
  canResetTemplateSettings: boolean;
  onResetTemplateSettings: () => void;
  onTemplateSettingsChange: (value: TemplateSettingsValue) => void;
  editScope: EditScope;
  hasPhotoOverride: boolean;
  onEditScopeChange: (scope: EditScope) => void;
  onOverridesChange: (partial: StyleOverrides) => void;
  onOverridesReset: () => void;
  activePalette: PhotoPalette | null;
  lockedPalette: string[] | undefined;
  onToggleLockPalette: () => void;

  templateContent: string;
  onApplyTemplateContent: (content: string) => void;
  onNewTemplate: (name: string) => Promise<boolean>;
  onSaveAsTemplate: (name: string) => Promise<boolean>;

  outputFolder: string;
  quality: number;
  subsampling: number;
  overrideExisted: boolean;
  onOutputFolderChange: (folder: string) => void;
  onQualityChange: (quality: number) => void;
  onSubsamplingChange: (subsampling: number) => void;
  onOverrideChange: (value: boolean) => void;
  onPickFolder: () => void;
  onRevealFolder: () => void;

  activePhoto: PhotoEntry | null;
  exif: ExifSummary;
  exifOverrides?: ExifOverrides;
  onExifOverridesChange?: (partial: ExifOverrides) => void;
  onExifOverridesReset?: () => void;
  onRevealPhoto: (path: string) => void;
}

export function InspectorPanel({
  templates,
  activeTemplate,
  onSelectTemplate,
  onDeleteTemplate,
  signatureCards,
  signaturePreviews,
  onAddSignature,
  signatureSettings,
  overrides,
  templateSettings,
  canResetTemplateSettings,
  onResetTemplateSettings,
  onTemplateSettingsChange,
  editScope,
  hasPhotoOverride,
  onEditScopeChange,
  onOverridesChange,
  onOverridesReset,
  activePalette,
  lockedPalette,
  onToggleLockPalette,
  templateContent,
  onApplyTemplateContent,
  onNewTemplate,
  onSaveAsTemplate,
  outputFolder,
  quality,
  subsampling,
  overrideExisted,
  onOutputFolderChange,
  onQualityChange,
  onSubsamplingChange,
  onOverrideChange,
  onPickFolder,
  onRevealFolder,
  activePhoto,
  exif,
  exifOverrides,
  onExifOverridesChange,
  onExifOverridesReset,
  onRevealPhoto,
}: InspectorPanelProps) {
  const styleSchema = getStyleSchema(activeTemplate);
  const isPostcard = activeTemplate === POSTCARD_TEMPLATE;
  const [tab, setTab] = React.useState<InspectorTab>("style");
  const searchRequested = React.useRef(false);
  const panelRef = React.useRef<HTMLElement>(null);
  React.useEffect(() => {
    const focusSearch = () => {
      const input = panelRef.current?.querySelector<HTMLInputElement>("#studio-template-search");
      if (input) {
        input.focus();
        searchRequested.current = false;
      }
    };

    if (tab === "style" && searchRequested.current) focusSearch();

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey ||
        document.querySelector('[role="dialog"][data-state="open"]')) return;
      const target = event.target;
      const modifier = event.ctrlKey || event.metaKey;
      if (modifier) {
        const next = ({ "1": "style", "2": "export", "3": "info" } as const)[event.key as "1" | "2" | "3"];
        if (next) {
          event.preventDefault();
          searchRequested.current = false;
          setTab(next);
          panelRef.current?.querySelector<HTMLButtonElement>(`[data-inspector-tab="${next}"]`)?.focus();
        }
      } else if (event.key === "/" && !(target instanceof HTMLElement &&
        (target.isContentEditable || target.closest("input, select, textarea")))) {
        event.preventDefault();
        searchRequested.current = true;
        if (tab === "style") focusSearch();
        else setTab("style");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [tab]);
  const [sourceOpen, setSourceOpen] = React.useState(false);
  const [promptMode, setPromptMode] = React.useState<"new" | "saveAs" | null>(
    null,
  );
  const [promptValue, setPromptValue] = React.useState("");

  const openPrompt = (mode: "new" | "saveAs") => {
    setPromptMode(mode);
    setPromptValue(mode === "new" ? "" : `${activeTemplate} 副本`);
  };

  return (
    <aside ref={panelRef} aria-label="检查器" className="flex w-[340px] shrink-0 flex-col border-l border-studio-hairline bg-studio-panel">
      {/* Segmented tabs */}
      <div className="flex h-11 shrink-0 items-center gap-1 border-b border-studio-hairline px-2">
        {(
          [
            { id: "style", label: "样式" },
            { id: "export", label: "导出" },
            { id: "info", label: "信息" },
          ] as const
        ).map((item, index) => (
          <button
            key={item.id}
            type="button"
            data-inspector-tab={item.id}
            aria-pressed={tab === item.id}
            aria-keyshortcuts={`Control+${index + 1} Meta+${index + 1}`}
            onClick={() => setTab(item.id)}
            className={cn(
              "h-8 flex-1 rounded-md text-xs font-medium transition-colors",
              tab === item.id
                ? "bg-accent text-accent-foreground shadow-sm"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            {item.label}
          </button>
        ))}
      </div>

      <div className="scrollbar-thin min-h-0 flex-1 overflow-y-auto px-3 py-3">
        {tab === "style" ? (
          <div className="space-y-5">
            <section className="space-y-2">
              <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                视觉模板
              </h3>
              <TemplateGallery
                templates={[...templates, ...signatureCards.map(({ key }) => key)]}
                labels={Object.fromEntries(signatureCards.map(({ key, name }) => [key, name]))}
                previews={signaturePreviews}
                onAddSignature={onAddSignature}
                activeTemplate={activeTemplate}
                onSelect={onSelectTemplate}
                onDelete={onDeleteTemplate}
              />
            </section>

            {signatureSettings ? (
              <section aria-label="快速调整">
                <h3 className="mb-2 text-[11px] font-semibold tracking-wider text-muted-foreground">快速调整</h3>
                {signatureSettings}
              </section>
            ) : <><section className="border-t border-studio-hairline pt-4">
              <StyleTweaks
                overrides={overrides}
                editScope={editScope}
                hasActivePhoto={Boolean(activePhoto)}
                hasPhotoOverride={hasPhotoOverride}
                onEditScopeChange={onEditScopeChange}
                onChange={onOverridesChange}
                onReset={isPostcard ? onResetTemplateSettings : onOverridesReset}
                palette={activePalette}
                lockedPalette={lockedPalette}
                onToggleLockPalette={onToggleLockPalette}
                showCommonControls={!isPostcard}
                resetAvailable={isPostcard && canResetTemplateSettings}
              >
                {isPostcard ? (
                  <PostcardSettings value={templateSettings} onChange={onTemplateSettingsChange} />
                ) : styleSchema && (
                  <TemplateSettings key={activeTemplate} schema={styleSchema}
                    value={templateSettings} onChange={onTemplateSettingsChange} />
                )}
              </StyleTweaks>
            </section>

            {!isPostcard && <section className="space-y-2 border-t border-studio-hairline pt-4">
              <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
                模板源码
              </h3>
              <div className="flex flex-wrap gap-1.5">
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 gap-1.5 text-[11px]"
                  onClick={() => setSourceOpen(true)}
                >
                  <Code2 className="size-3.5" />
                  编辑模板源码 (JSON)
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 gap-1.5 text-[11px]"
                  onClick={() => openPrompt("new")}
                >
                  <FilePlus2 className="size-3.5" />
                  新建
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  className="h-7 gap-1.5 text-[11px]"
                  onClick={() => openPrompt("saveAs")}
                >
                  <Save className="size-3.5" />
                  另存为
                </Button>
              </div>
            </section>}
            </>}
          </div>
        ) : tab === "export" ? (
          <ExportSettings
            outputFolder={outputFolder}
            quality={quality}
            subsampling={subsampling}
            overrideExisted={overrideExisted}
            onOutputFolderChange={onOutputFolderChange}
            onQualityChange={onQualityChange}
            onSubsamplingChange={onSubsamplingChange}
            onOverrideChange={onOverrideChange}
            onPickFolder={onPickFolder}
            onRevealFolder={onRevealFolder}
          />
        ) : (
          <PhotoInfo
            photo={activePhoto}
            exif={exif}
            exifOverrides={exifOverrides}
            onExifOverridesChange={onExifOverridesChange}
            onExifOverridesReset={onExifOverridesReset}
            onRevealPhoto={onRevealPhoto}
          />
        )}
      </div>

      <TemplateSourceDialog
        open={sourceOpen}
        templateName={activeTemplate}
        content={templateContent}
        onOpenChange={setSourceOpen}
        onApply={onApplyTemplateContent}
      />

      <PromptDialog
        open={promptMode !== null}
        title={promptMode === "new" ? "新建模板" : "另存为模板"}
        description={
          promptMode === "new"
            ? "输入新模板的名称，将基于当前内容创建。"
            : "输入新的模板名称，将当前内容保存为该模板。"
        }
        placeholder="模板名称"
        initialValue={promptValue}
        confirmLabel={promptMode === "new" ? "创建" : "保存"}
        onOpenChange={(open) => {
          if (!open) setPromptMode(null);
        }}
        onConfirm={async (value) => {
          if (promptMode === "new") return onNewTemplate(value);
          return onSaveAsTemplate(value);
        }}
      />
    </aside>
  );
}

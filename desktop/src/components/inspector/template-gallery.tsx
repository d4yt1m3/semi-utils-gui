import * as React from "react";
import { Check, ImageIcon, ImagePlus, Trash2 } from "lucide-react";

import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  builtinTemplatePreview,
  groupTemplatesByCategory,
  POSTCARD_TEMPLATE,
  TEMPLATE_CATEGORIES,
  templateAccent,
  templateCategory,
  type TemplateCategoryId,
} from "@/lib/templates";
import { isSignatureKey } from "@/lib/signatures";
import { cn } from "@/lib/utils";

export interface TemplateGalleryProps {
  templates: string[];
  activeTemplate: string;
  labels?: Record<string, string>;
  /** Optional — the preview image of a card (used by the signatures). */
  previews?: Record<string, string>;
  onSelect: (name: string) => void;
  onDelete: (name: string) => void;
  /** Optional — opens the PNG import dialog of the `自定义` category. */
  onAddSignature?: () => void | Promise<void>;
}

export function TemplateGallery({
  templates,
  activeTemplate,
  labels,
  previews,
  onSelect,
  onDelete,
  onAddSignature,
}: TemplateGalleryProps) {
  const groups = React.useMemo(
    () => groupTemplatesByCategory(templates),
    [templates],
  );

  const [category, setCategory] = React.useState<TemplateCategoryId>(() =>
    activeTemplate
      ? templateCategory(activeTemplate)
      : firstPopulatedCategory(groups),
  );
  const [pendingDelete, setPendingDelete] = React.useState<string | null>(null);

  // Roving tab index — only the browsed category is in the tab order.
  const tabRefs = React.useRef<
    Partial<Record<TemplateCategoryId, HTMLButtonElement | null>>
  >({});

  const focusCategory = (id: TemplateCategoryId) => {
    setCategory(id);
    tabRefs.current[id]?.focus();
  };

  const onTabKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    const index = TEMPLATE_CATEGORIES.findIndex((item) => item.id === category);
    const step = (delta: number) => {
      const next =
        TEMPLATE_CATEGORIES[
          (index + delta + TEMPLATE_CATEGORIES.length) % TEMPLATE_CATEGORIES.length
        ];
      focusCategory(next.id);
    };
    switch (event.key) {
      case "ArrowRight":
      case "ArrowDown":
        event.preventDefault();
        step(1);
        break;
      case "ArrowLeft":
      case "ArrowUp":
        event.preventDefault();
        step(-1);
        break;
      case "Home":
        event.preventDefault();
        focusCategory(TEMPLATE_CATEGORIES[0].id);
        break;
      case "End":
        event.preventDefault();
        focusCategory(TEMPLATE_CATEGORIES[TEMPLATE_CATEGORIES.length - 1].id);
        break;
      default:
        break;
    }
  };

  // The selection is independent of the browsed category: browsing never
  // changes the selected template. When the active template changes from the
  // outside, the gallery follows it and switches to its category.
  const previousRef = React.useRef({ templates, activeTemplate });
  React.useEffect(() => {
    const previous = previousRef.current;
    previousRef.current = { templates, activeTemplate };

    // The template list arrives asynchronously — land on the category that
    // holds the active template (or on the first populated one).
    const firstLoad = previous.templates.length === 0 && templates.length > 0;
    if (firstLoad) {
      setCategory(
        activeTemplate
          ? templateCategory(activeTemplate)
          : firstPopulatedCategory(groups),
      );
      return;
    }

    if (previous.activeTemplate !== activeTemplate && activeTemplate) {
      setCategory(templateCategory(activeTemplate));
    }
  }, [templates, activeTemplate, groups]);

  const confirmDelete = async () => {
    const name = pendingDelete;
    setPendingDelete(null);
    if (name) await onDelete(name);
  };

  const visible = groups[category];
  const activeCategory = activeTemplate
    ? templateCategory(activeTemplate)
    : null;

  if (templates.length === 0 && !onAddSignature) {
    return (
      <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-studio-hairline px-4 py-8 text-center">
        <ImageIcon className="size-5 text-muted-foreground/60" />
        <p className="text-[11px] text-muted-foreground">还没有可用的模板</p>
      </div>
    );
  }

  return (
    <>
      {/* First level — categories */}
      <div
        role="tablist"
        aria-label="模板分类"
        className="scrollbar-thin -mx-1 flex gap-1.5 overflow-x-auto px-1 pb-1"
      >
        {TEMPLATE_CATEGORIES.map((item) => {
          const isBrowsing = item.id === category;
          const holdsActive = item.id === activeCategory;
          return (
            <button
              key={item.id}
              ref={(node) => {
                tabRefs.current[item.id] = node;
              }}
              type="button"
              role="tab"
              id={`template-category-${item.id}`}
              aria-selected={isBrowsing}
              aria-controls="template-gallery-panel"
              tabIndex={isBrowsing ? 0 : -1}
              onClick={() => setCategory(item.id)}
              onKeyDown={onTabKeyDown}
              className={cn(
                "flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-medium transition-colors",
                isBrowsing
                  ? "border-transparent bg-primary text-primary-foreground"
                  : "border-studio-hairline text-muted-foreground hover:border-muted-foreground/40 hover:text-foreground",
              )}
            >
              {item.label}
              {holdsActive && !isBrowsing ? (
                <span
                  aria-hidden
                  className="size-1.5 rounded-full bg-primary"
                />
              ) : null}
            </button>
          );
        })}
      </div>

      {/* Second level — templates of the browsed category */}
      <div
        id="template-gallery-panel"
        role="tabpanel"
        aria-label={TEMPLATE_CATEGORIES.find((item) => item.id === category)?.label}
        className="mt-2.5 space-y-2"
      >
        <div className="flex items-center justify-between">
          <span className="text-[11px] font-medium text-muted-foreground">
            {TEMPLATE_CATEGORIES.find((item) => item.id === category)?.label}
            <span className="ml-1 tabular-nums text-muted-foreground/70">
              {visible.length}
            </span>
          </span>
          {category === "custom" && onAddSignature ? (
            <Button
              variant="outline"
              size="sm"
              className="h-7 gap-1.5 text-[11px]"
              onClick={() => void onAddSignature()}
            >
              <ImagePlus className="size-3.5" />
              添加 PNG 签名
            </Button>
          ) : null}
        </div>

        {visible.length === 0 ? (
          <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-studio-hairline px-4 py-6 text-center">
            <ImageIcon className="size-5 text-muted-foreground/60" />
            <p className="text-[11px] text-muted-foreground">
              {category === "custom"
                ? onAddSignature
                  ? "还没有 PNG 签名，点击右上角添加"
                  : "还没有自定义模板"
                : "该分类下暂无模板"}
            </p>
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-2">
            {visible.map((name) => (
              <TemplateCard
                key={name}
                name={name}
                label={labels?.[name] ?? name}
                preview={previews?.[name]}
                active={name === activeTemplate}
                onSelect={onSelect}
                onRequestDelete={setPendingDelete}
              />
            ))}
          </div>
        )}
      </div>

      <Dialog
        open={pendingDelete !== null}
        onOpenChange={(open) => {
          if (!open) setPendingDelete(null);
        }}
      >
        <DialogContent className="sm:max-w-sm">
          <DialogHeader>
            <DialogTitle>
              {pendingDelete && isSignatureKey(pendingDelete) ? "删除签名" : "删除模板"}
            </DialogTitle>
            <DialogDescription>
              确定要删除
              {pendingDelete && isSignatureKey(pendingDelete) ? "签名" : "模板"}「
              {pendingDelete ? labels?.[pendingDelete] ?? pendingDelete : ""}
              」吗？该操作无法撤销。
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button
              variant="outline"
              size="sm"
              onClick={() => setPendingDelete(null)}
            >
              取消
            </Button>
            <Button
              variant="destructive"
              size="sm"
              onClick={() => void confirmDelete()}
            >
              删除
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

function TemplateCard({
  name,
  label,
  preview: previewOverride,
  active,
  onSelect,
  onRequestDelete,
}: {
  name: string;
  label: string;
  /** The preview image of the card (the signature PNGs use it). */
  preview?: string;
  active: boolean;
  onSelect: (name: string) => void;
  onRequestDelete: (name: string) => void;
}) {
  const preview = previewOverride ?? builtinTemplatePreview(name);

  return (
    <div
      className={cn(
        "group relative overflow-hidden rounded-lg border bg-studio-raised text-left transition-all",
        active
          ? "border-primary/70 ring-2 ring-primary"
          : "border-studio-hairline hover:border-muted-foreground/40",
      )}
    >
      {/* The card is a real button — no nested interactive element. */}
      <button
        type="button"
        onClick={() => onSelect(name)}
        aria-current={active ? "true" : undefined}
        aria-label={label}
        className="block w-full cursor-pointer text-left outline-none focus-visible:ring-2 focus-visible:ring-ring/60"
      >
        <div className="relative aspect-[4/3] w-full overflow-hidden bg-black/10">
          {preview ? (
            previewOverride ? (
              /* A signature is a transparent PNG — it needs a neutral backdrop
                 and must not be cropped. */
              <div className="flex size-full items-center justify-center bg-neutral-800 p-3">
                <img
                  src={preview}
                  /* The label below carries the accessible name. */
                  alt=""
                  loading="lazy"
                  className="max-h-full max-w-full object-contain"
                />
              </div>
            ) : (
              <img
                src={preview}
                /* The label below carries the accessible name. */
                alt=""
                loading="lazy"
                className={cn(
                  "size-full",
                  name === "65比24全景留边" && "object-contain bg-neutral-900",
                  name === POSTCARD_TEMPLATE && "object-contain bg-[#faf7ef]",
                  name !== "65比24全景留边" && name !== POSTCARD_TEMPLATE && "object-cover",
                )}
              />
            )
          ) : (
            <div
              aria-hidden
              className="flex size-full items-center justify-center"
              style={{
                background: `linear-gradient(135deg, ${templateAccent(
                  name,
                )}55, ${templateAccent(name)}22)`,
              }}
            >
              <span
                className="px-3 text-center text-[11px] font-medium text-white/90"
                style={{ textShadow: "0 1px 6px rgba(0,0,0,.5)" }}
              >
                {label}
              </span>
            </div>
          )}

          {active ? (
            <span className="absolute top-1.5 left-1.5 flex size-4 items-center justify-center rounded-full bg-primary text-primary-foreground shadow">
              <Check className="size-2.5" strokeWidth={3} />
            </span>
          ) : null}
        </div>

        <div className="truncate px-2 py-1.5 text-[11px] font-medium">{label}</div>
      </button>

      {!preview ? (
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              size="icon-sm"
              variant="secondary"
              aria-label={`删除模板 ${label}`}
              onClick={(event) => {
                event.stopPropagation();
                onRequestDelete(name);
              }}
              className="absolute top-1.5 right-1.5 size-6 border-0 bg-black/60 text-white opacity-0 shadow transition-opacity group-hover:opacity-100 focus-visible:opacity-100 hover:bg-destructive hover:text-destructive-foreground"
            >
              <Trash2 className="size-3" />
            </Button>
          </TooltipTrigger>
          <TooltipContent>删除该模板</TooltipContent>
        </Tooltip>
      ) : null}
    </div>
  );
}

/** The category that holds at least one template, `自定义` as a fallback. */
function firstPopulatedCategory(
  groups: Record<TemplateCategoryId, string[]>,
): TemplateCategoryId {
  for (const item of TEMPLATE_CATEGORIES) {
    if (groups[item.id].length > 0) return item.id;
  }
  return "custom";
}

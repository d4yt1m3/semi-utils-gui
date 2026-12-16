import * as React from "react";
import { Check, ImageIcon, ImagePlus, Star, Trash2 } from "lucide-react";

import { Input } from "@/components/ui/input";
import { searchTemplates } from "@/lib/studio-filters";
import { readPreference, togglePreference, writePreference } from "@/lib/studio-preferences";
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
  galleryTemplates,
  groupTemplatesByCategory,
  POSTCARD_TEMPLATE,
  TEMPLATE_CATEGORIES,
  templateAccent,
  templateCategory,
  type TemplateCategoryId,
} from "@/lib/templates";
import { isSignatureKey } from "@/lib/signatures";
import { cn } from "@/lib/utils";

const FAVORITES_KEY = "semi-utils-template-favorites";
type GalleryCategory = TemplateCategoryId | "favorites";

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
  templates: allTemplates,
  activeTemplate,
  labels,
  previews,
  onSelect,
  onDelete,
  onAddSignature,
}: TemplateGalleryProps) {
  const templates = React.useMemo(
    () => galleryTemplates(allTemplates, activeTemplate),
    [allTemplates, activeTemplate],
  );
  const groups = React.useMemo(
    () => groupTemplatesByCategory(templates),
    [templates],
  );

  const categories = [
    { id: "favorites", label: "收藏" } as const,
    ...TEMPLATE_CATEGORIES.filter(({ id }) => id !== "frame" || groups.frame.length > 0),
  ];

  const [category, setCategory] = React.useState<GalleryCategory>(() =>
    activeTemplate
      ? templateCategory(activeTemplate)
      : firstPopulatedCategory(groups),
  );
  const [pendingDelete, setPendingDelete] = React.useState<string | null>(null);

  const [query, setQuery] = React.useState("");
  const [favorites, setFavorites] = React.useState(() => readPreference(FAVORITES_KEY));
  React.useEffect(() => writePreference(FAVORITES_KEY, favorites), [favorites]);
  const favoriteTemplates = templates.filter((name) => favorites.includes(name));
  const searching = query.trim().length > 0;
  const categoryLabel = categories.find((item) => item.id === category)?.label;

  // Roving tab index — only the browsed category is in the tab order.
  const tabRefs = React.useRef<
    Partial<Record<GalleryCategory, HTMLButtonElement | null>>
  >({});

  const focusCategory = (id: GalleryCategory) => {
    setCategory(id);
    tabRefs.current[id]?.focus();
  };

  const onTabKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    const index = categories.findIndex((item) => item.id === category);
    const step = (delta: number) => {
      const next =
        categories[
          (index + delta + categories.length) % categories.length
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
        focusCategory(categories[0].id);
        break;
      case "End":
        event.preventDefault();
        focusCategory(categories[categories.length - 1].id);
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
      setCategory((current) => current === "favorites" ? current : templateCategory(activeTemplate));
    }
  }, [templates, activeTemplate, groups]);

  const confirmDelete = async () => {
    const name = pendingDelete;
    setPendingDelete(null);
    if (name) await onDelete(name);
  };

  const visible = searching ? searchTemplates(templates, query, labels)
    : category === "favorites" ? favoriteTemplates : groups[category];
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
      <Input id="studio-template-search" type="search" aria-label="搜索模板"
        aria-keyshortcuts="/" placeholder="搜索模板名称…"
        value={query} onChange={(event) => setQuery(event.target.value)}
        onKeyDown={(event) => { if (event.key === "Escape") setQuery(""); }}
        className="h-8 border-studio-hairline bg-studio-raised text-xs" />
      {/* First level — categories */}
      {!searching && <div
        role="tablist"
        aria-label="模板分类"
        className="scrollbar-thin -mx-1 flex gap-1.5 overflow-x-auto px-1 pb-1"
      >
        {categories.map((item) => {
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
              {item.label}{item.id === "favorites" && ` (${favoriteTemplates.length})`}
              {holdsActive && !isBrowsing ? (
                <span
                  aria-hidden
                  className="size-1.5 rounded-full bg-primary"
                />
              ) : null}
            </button>
          );
        })}
      </div>}

      {/* Second level — templates of the browsed category */}
      <div
        id="template-gallery-panel"
        role={searching ? "region" : "tabpanel"}
        aria-label={searching ? "模板搜索结果" : categoryLabel}
        className="mt-2.5 space-y-2"
      >
        <div className="flex items-center justify-between">
          <span role="status" className="text-[11px] font-medium text-muted-foreground">
            {searching ? "搜索命中" : categoryLabel}
            <span className="ml-1 tabular-nums text-muted-foreground/70">
              {visible.length}
            </span>
          </span>
          {!searching && category === "custom" && onAddSignature ? (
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
              {searching ? "没有匹配的模板" : category === "favorites" ? "点击模板上的星标添加收藏" : category === "custom"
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
                favorite={favorites.includes(name)}
                onToggleFavorite={() => setFavorites((items) => togglePreference(items, name))}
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
  favorite,
  onToggleFavorite,
  active,
  onSelect,
  onRequestDelete,
}: {
  name: string;
  label: string;
  /** The preview image of the card (the signature PNGs use it). */
  preview?: string;
  favorite: boolean;
  onToggleFavorite: () => void;
  active: boolean;
  onSelect: (name: string) => void;
  onRequestDelete: (name: string) => void;
}) {
  const preview = previewOverride ?? builtinTemplatePreview(name);

  return (
    <div
      className={cn(
        "group relative overflow-hidden rounded-lg border bg-studio-raised text-left transition-colors",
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

      <Button type="button" size="icon-sm" variant="secondary"
        aria-label={`收藏模板 ${label}`} aria-pressed={favorite}
        onClick={onToggleFavorite}
        className="absolute right-1.5 bottom-7 size-6 bg-black/70 text-white transition-colors">
        <Star aria-hidden="true" className={cn("size-3", favorite && "fill-amber-400 text-amber-400")} />
      </Button>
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

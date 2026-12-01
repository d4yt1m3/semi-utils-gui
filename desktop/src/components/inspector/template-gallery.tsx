import * as React from "react";
import { Check, ImageIcon, Trash2 } from "lucide-react";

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
import { builtinTemplatePreview, templateAccent } from "@/lib/templates";
import { cn } from "@/lib/utils";

export interface TemplateGalleryProps {
  templates: string[];
  activeTemplate: string;
  onSelect: (name: string) => void;
  onDelete: (name: string) => void;
}

export function TemplateGallery({
  templates,
  activeTemplate,
  onSelect,
  onDelete,
}: TemplateGalleryProps) {
  const [pendingDelete, setPendingDelete] = React.useState<string | null>(null);

  const confirmDelete = async () => {
    const name = pendingDelete;
    setPendingDelete(null);
    if (name) await onDelete(name);
  };

  if (templates.length === 0) {
    return (
      <div className="flex flex-col items-center gap-2 rounded-lg border border-dashed border-studio-hairline px-4 py-8 text-center">
        <ImageIcon className="size-5 text-muted-foreground/60" />
        <p className="text-[11px] text-muted-foreground">还没有可用的模板</p>
      </div>
    );
  }

  return (
    <>
      <div className="grid grid-cols-2 gap-2">
        {templates.map((name) => {
          const preview = builtinTemplatePreview(name);
          const active = name === activeTemplate;
          return (
            <div
              key={name}
              role="button"
              tabIndex={0}
              onClick={() => onSelect(name)}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  onSelect(name);
                }
              }}
              className={cn(
                "group relative cursor-pointer overflow-hidden rounded-lg border bg-studio-raised text-left transition-all",
                active
                  ? "border-primary/70 ring-2 ring-primary"
                  : "border-studio-hairline hover:border-muted-foreground/40",
              )}
            >
              <div className="relative aspect-[4/3] w-full overflow-hidden bg-black/10">
                {preview ? (
                  <img
                    src={preview}
                    alt={name}
                    loading="lazy"
                    className="size-full object-cover"
                  />
                ) : (
                  <div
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
                      {name}
                    </span>
                  </div>
                )}

                {active ? (
                  <span className="absolute top-1.5 right-1.5 flex size-4 items-center justify-center rounded-full bg-primary text-primary-foreground shadow">
                    <Check className="size-2.5" strokeWidth={3} />
                  </span>
                ) : null}

                {!preview ? (
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <Button
                        size="icon-sm"
                        variant="secondary"
                        aria-label={`删除模板 ${name}`}
                        onClick={(event) => {
                          event.stopPropagation();
                          setPendingDelete(name);
                        }}
                        className="absolute top-1.5 right-1.5 size-6 border-0 bg-black/60 text-white opacity-0 shadow transition-opacity group-hover:opacity-100 hover:bg-destructive hover:text-destructive-foreground"
                      >
                        <Trash2 className="size-3" />
                      </Button>
                    </TooltipTrigger>
                    <TooltipContent>删除该模板</TooltipContent>
                  </Tooltip>
                ) : null}
              </div>

              <div className="truncate px-2 py-1.5 text-[11px] font-medium">
                {name}
              </div>
            </div>
          );
        })}
      </div>

      <Dialog
        open={pendingDelete !== null}
        onOpenChange={(open) => {
          if (!open) setPendingDelete(null);
        }}
      >
        <DialogContent className="sm:max-w-sm">
          <DialogHeader>
            <DialogTitle>删除模板</DialogTitle>
            <DialogDescription>
              确定要删除模板「{pendingDelete}」吗？该操作无法撤销。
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

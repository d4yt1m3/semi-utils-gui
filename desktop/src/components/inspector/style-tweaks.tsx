import { useState, type ReactNode } from "react";
import { Lock, Palette, RotateCcw, Unlock } from "lucide-react";

import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import type {
  AspectRatioPreset,
  BackdropMode,
  PhotoPalette,
  StyleOverrides,
} from "@/lib/types";
import { readPreference, togglePreference, writePreference } from "@/lib/studio-preferences";
import { cn } from "@/lib/utils";

export type EditScope = "global" | "photo";

export interface StyleTweaksProps {
  overrides: StyleOverrides;
  editScope: EditScope;
  hasActivePhoto: boolean;
  hasPhotoOverride: boolean;
  onEditScopeChange: (scope: EditScope) => void;
  onChange: (partial: StyleOverrides) => void;
  onReset: () => void;
  palette: PhotoPalette | null;
  lockedPalette: string[] | undefined;
  onToggleLockPalette: () => void;
  children?: ReactNode;
  showCommonControls?: boolean;
  resetAvailable?: boolean;
}

const ASPECT_RATIOS: { id: AspectRatioPreset; label: string }[] = [
  { id: "original", label: "原图" },
  { id: "3:4", label: "3:4" },
  { id: "4:5", label: "4:5" },
  { id: "1:1", label: "1:1" },
  { id: "16:9", label: "16:9" },
];

const BACKDROP_MODES: { id: BackdropMode; label: string }[] = [
  { id: "solid", label: "纯白底" },
  { id: "adaptive", label: "取色纸底" },
  { id: "blur", label: "高斯模糊" },
];

function Row({
  label,
  description,
  checked,
  onCheckedChange,
}: {
  label: string;
  description?: string;
  checked: boolean;
  onCheckedChange: (value: boolean) => void;
}) {
  return (
    <div className="flex items-start justify-between gap-3 py-1.5">
      <div className="min-w-0 space-y-0.5">
        <Label className="text-xs font-medium leading-none">{label}</Label>
        {description ? (
          <p className="text-[10px] leading-relaxed text-muted-foreground">
            {description}
          </p>
        ) : null}
      </div>
      <Switch
        checked={checked}
        onCheckedChange={onCheckedChange}
        aria-label={label}
        className="mt-0.5 shrink-0"
      />
    </div>
  );
}

const COLLAPSED_KEY = "semi-utils-collapsed-style-groups";

function StyleGroup({ label, children }: { label: string; children: ReactNode }) {
  const [open, setOpen] = useState(() => !readPreference(COLLAPSED_KEY).includes(label));

  return (
    <details open={open} onToggle={(event) => {
      const next = event.currentTarget.open;
      if (next === open) return;
      setOpen(next);
      const collapsed = readPreference(COLLAPSED_KEY);
      if (collapsed.includes(label) === next) {
        writePreference(COLLAPSED_KEY, togglePreference(collapsed, label));
      }
    }} className="rounded-md border border-studio-hairline px-2.5">
      <summary aria-expanded={open}
        className="cursor-pointer rounded py-2 text-xs font-medium text-muted-foreground transition-colors hover:text-foreground focus-visible:outline-ring">
        {label}
      </summary>
      <div className="space-y-3 pb-2.5">{children}</div>
    </details>
  );
}

export function StyleTweaks({
  overrides,
  editScope,
  hasActivePhoto,
  hasPhotoOverride,
  onEditScopeChange,
  onChange,
  onReset,
  palette,
  lockedPalette,
  onToggleLockPalette,
  children,
  showCommonControls = true,
  resetAvailable = false,
}: StyleTweaksProps) {
  const rounded = overrides.enable_rounded_corner ?? false;
  const radius = overrides.rounded_radius_vh ?? 1.2;
  const aspectRatio: AspectRatioPreset = overrides.aspect_ratio ?? "original";
  const backdropMode: BackdropMode = overrides.backdrop_mode ?? "solid";

  const isPaletteLocked = Boolean(lockedPalette && lockedPalette.length > 0);
  const displayColors = isPaletteLocked
    ? lockedPalette!
    : palette?.colors ?? [];

  const dirty = resetAvailable || (showCommonControls && (
    overrides.rounded_radius_vh !== undefined ||
    overrides.enable_rounded_corner !== undefined ||
    overrides.enable_shadow !== undefined ||
    overrides.enable_blur_bg !== undefined ||
    (overrides.custom_text !== undefined && overrides.custom_text !== "") ||
    (overrides.aspect_ratio !== undefined &&
      overrides.aspect_ratio !== "original") ||
    overrides.backdrop_mode !== undefined ||
    isPaletteLocked));

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
          调整范围
        </h3>
        <button
          type="button"
          onClick={onReset}
          disabled={!dirty}
          className={cn(
            "flex items-center gap-1 text-[11px] transition-colors",
            dirty
              ? "text-muted-foreground hover:text-foreground"
              : "text-muted-foreground/40",
          )}
        >
          <RotateCcw className="size-3" />
          {editScope === "photo" ? "重置单图效果" : "重置效果"}
        </button>
      </div>

      {/* Global vs Per-Photo override scope */}
      {hasActivePhoto ? (
        <div className="flex rounded-md border border-studio-hairline bg-background/50 p-0.5">
          <button
            type="button"
            aria-pressed={editScope === "global"} onClick={() => onEditScopeChange("global")}
            className={cn(
              "flex-1 rounded py-1 text-[11px] font-medium transition-colors",
              editScope === "global"
                ? "bg-accent text-accent-foreground shadow-sm"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            全部照片
          </button>
          <button
            type="button"
            aria-pressed={editScope === "photo"} onClick={() => onEditScopeChange("photo")}
            className={cn(
              "flex flex-1 items-center justify-center gap-1.5 rounded py-1 text-[11px] font-medium transition-colors",
              editScope === "photo"
                ? "bg-amber-500/20 text-amber-800 dark:text-amber-300 shadow-sm"
                : "text-muted-foreground hover:text-foreground",
            )}
          >
            <span>仅当前照片</span>
            {hasPhotoOverride ? (
              <span className="size-1.5 rounded-full bg-amber-400" />
            ) : null}
          </button>
        </div>
      ) : null}

      {children}
      {showCommonControls && <>
      <StyleGroup label="画幅与配色">
      {/* Non-cropping social aspect ratio */}
      <div className="space-y-2">
        <div className="flex items-center justify-between">
          <Label className="text-xs font-medium">社交画幅（无裁切）</Label>
          <span className="text-[10px] text-muted-foreground">
            {aspectRatio === "original" ? "保持原比例" : `适配 ${aspectRatio}`}
          </span>
        </div>
        <div className="grid grid-cols-5 gap-1">
          {ASPECT_RATIOS.map((item) => (
            <button
              key={item.id}
              type="button"
              onClick={() => onChange({ aspect_ratio: item.id })}
              className={cn(
                "h-7 rounded-md border text-[11px] font-medium transition-colors",
                aspectRatio === item.id
                  ? "border-primary bg-primary/15 text-primary"
                  : "border-studio-hairline bg-background/40 text-muted-foreground hover:text-foreground",
              )}
            >
              {item.label}
            </button>
          ))}
        </div>

        {aspectRatio !== "original" ? (
          <div className="grid grid-cols-3 gap-1 pt-0.5">
            {BACKDROP_MODES.map((mode) => (
              <button
                key={mode.id}
                type="button"
                onClick={() => onChange({ backdrop_mode: mode.id })}
                className={cn(
                  "h-6 rounded border text-[10px] font-medium transition-colors",
                  backdropMode === mode.id
                    ? "border-primary/70 bg-accent text-accent-foreground"
                    : "border-studio-hairline bg-background/30 text-muted-foreground hover:text-foreground",
                )}
              >
                {mode.label}
              </button>
            ))}
          </div>
        ) : null}
      </div>

      {/* Extracted OKLab 5-color palette & group lock */}
      {displayColors.length > 0 ? (
        <div className="space-y-2 rounded-lg border border-studio-hairline bg-background/40 p-2.5">
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-[11px] font-medium text-muted-foreground">
              <Palette className="size-3" />
              {isPaletteLocked ? "整组已锁色" : "照片五色色卡"}
            </span>
            <button
              type="button"
              onClick={onToggleLockPalette}
              className={cn(
                "flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-medium transition-colors",
                isPaletteLocked
                  ? "bg-amber-500/20 text-amber-800 dark:text-amber-300 hover:bg-amber-500/30"
                  : "bg-accent/70 text-foreground hover:bg-accent",
              )}
            >
              {isPaletteLocked ? (
                <>
                  <Lock className="size-2.5" />
                  解除锁色
                </>
              ) : (
                <>
                  <Unlock className="size-2.5" />
                  锁定给整组
                </>
              )}
            </button>
          </div>
          <div className="grid grid-cols-5 gap-1.5">
            {displayColors.map((hex, index) => (
              <div
                key={`${hex}-${index}`}
                title={hex}
                className="flex flex-col items-center gap-1"
              >
                <span
                  className="h-5 w-full rounded border border-white/15 shadow-xs"
                  style={{ backgroundColor: hex }}
                />
                <span className="font-mono text-[9px] text-muted-foreground">
                  {hex.replace("#", "")}
                </span>
              </div>
            ))}
          </div>
        </div>
      ) : null}

      </StyleGroup>
      <StyleGroup label="边框与文案">
      <div className="divide-y divide-studio-hairline">
        <Row
          label="圆角"
          checked={rounded}
          onCheckedChange={(value) =>
            onChange({ enable_rounded_corner: value })
          }
        />

        {rounded ? (
          <div className="space-y-2 py-2.5 pl-1">
            <div className="flex items-center justify-between">
              <span className="text-[11px] text-muted-foreground">圆角半径</span>
              <span className="text-[11px] font-medium tabular-nums">
                {radius.toFixed(1)}%
              </span>
            </div>
            <Slider
              value={[radius]}
              min={0.5}
              max={3}
              step={0.1}
              onValueChange={([value]) =>
                onChange({ rounded_radius_vh: value })
              }
            />
          </div>
        ) : null}

        <Row
          label="阴影"
          checked={overrides.enable_shadow ?? false}
          onCheckedChange={(value) => onChange({ enable_shadow: value })}
        />
        <Row
          label="背景模糊"
          checked={overrides.enable_blur_bg ?? false}
          onCheckedChange={(value) => onChange({ enable_blur_bg: value })}
        />
      </div>

      <div className="space-y-1.5">
        <Label className="text-xs font-medium">自定义文案</Label>
        <Input
          value={overrides.custom_text ?? ""}
          placeholder="留空使用默认 EXIF 信息"
          onChange={(event) => onChange({ custom_text: event.target.value })}
          className="h-8 text-xs"
        />
      </div>
      </StyleGroup>
      </>}
    </div>
  );
}

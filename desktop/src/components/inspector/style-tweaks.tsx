import { RotateCcw } from "lucide-react";

import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import type { StyleOverrides } from "@/lib/types";
import { cn } from "@/lib/utils";

export interface StyleTweaksProps {
  overrides: StyleOverrides;
  onChange: (partial: StyleOverrides) => void;
  onReset: () => void;
}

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

export function StyleTweaks({
  overrides,
  onChange,
  onReset,
}: StyleTweaksProps) {
  const rounded = overrides.enable_rounded_corner ?? false;
  const radius = overrides.rounded_radius_vh ?? 1.2;

  const dirty =
    overrides.enable_rounded_corner !== undefined ||
    overrides.enable_shadow !== undefined ||
    overrides.enable_blur_bg !== undefined ||
    (overrides.custom_text !== undefined && overrides.custom_text !== "");

  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
          快速调整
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
          重置
        </button>
      </div>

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
    </div>
  );
}

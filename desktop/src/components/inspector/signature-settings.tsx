import { RotateCcw } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  SIGNATURE_ANCHOR_LABELS,
  SIGNATURE_ANCHORS,
  SIGNATURE_MAX_PERCENT,
  SIGNATURE_MAX_PIXELS,
  SIGNATURE_MIN_PERCENT,
  SIGNATURE_MIN_PIXELS,
  SIGNATURE_SIZE_MODE_LABELS,
  clampSignatureWidth,
} from "@/lib/signatures";
import type { SignatureAnchor, SignatureSizeMode, SignatureSpec } from "@/lib/types";

/**
 * The settings of the PNG signature.
 *
 * The component is deliberately independent of the visual template: the
 * signature is stamped on top of the rendered photo, therefore the very same
 * signature works with every template.
 */
export function SignatureSettings({
  spec,
  onChange,
  onReset,
  onDelete,
}: {
  spec: SignatureSpec;
  /** Applies a partial update to the signature. */
  onChange: (patch: Partial<SignatureSpec>) => void;
  /** Restores the default placement of the signature. */
  onReset?: () => void;
  /** Deletes the signature. */
  onDelete?: () => void;
}) {
  const isPercent = spec.size_mode === "percent";

  const setWidth = (width: number) => {
    onChange({
      width: clampSignatureWidth({ ...spec, width }),
      size_mode: spec.size_mode,
    });
  };

  const setAnchor = (anchor: SignatureAnchor) => {
    // A new anchor resets the free-form offset — the offset is relative to
    // the anchor and would move the signature into a corner otherwise.
    onChange({ anchor, offset_x: 0, offset_y: 0 });
  };

  return (
    <section className="space-y-3 border-t border-studio-hairline pt-3">
      <div className="flex items-center justify-between gap-2">
        <h3 className="text-sm font-medium">签名设置</h3>
        <div className="flex items-center gap-1">
          {onReset ? (
            <Button
              variant="ghost"
              size="sm"
              className="h-6 gap-1 px-1.5 text-[11px] text-muted-foreground"
              onClick={onReset}
            >
              <RotateCcw className="size-3" />
              恢复
            </Button>
          ) : null}
          {onDelete ? (
            <Button
              variant="ghost"
              size="sm"
              className="h-6 px-1.5 text-[11px] text-muted-foreground hover:text-destructive"
              onClick={onDelete}
            >
              删除
            </Button>
          ) : null}
        </div>
      </div>

      <label className="flex items-center justify-between gap-2 text-xs">
        名称
        <Input
          className="h-7 w-32 text-xs"
          value={spec.name}
          onChange={(event) => onChange({ name: event.target.value })}
        />
      </label>

      <label className="flex items-center justify-between gap-2 text-xs">
        位置
        <select
          className="h-7 rounded-md border border-input bg-background px-1.5 text-xs"
          value={spec.anchor}
          onChange={(event) => setAnchor(event.target.value as SignatureAnchor)}
        >
          {SIGNATURE_ANCHORS.map((anchor) => (
            <option key={anchor} value={anchor}>
              {SIGNATURE_ANCHOR_LABELS[anchor]}
            </option>
          ))}
        </select>
      </label>

      <div className="space-y-1.5">
        <div className="flex items-center justify-between gap-2 text-xs">
          <span>大小</span>
          <select
            className="h-7 rounded-md border border-input bg-background px-1.5 text-xs"
            value={spec.size_mode}
            onChange={(event) => {
              const sizeMode = event.target.value as SignatureSizeMode;
              // Keep the visual size when the unit changes.
              const width =
                sizeMode === "percent"
                  ? Math.round((spec.width / 1000) * 100 * 10) / 10
                  : 240;
              onChange({
                size_mode: sizeMode,
                width: clampSignatureWidth({
                  ...spec,
                  size_mode: sizeMode,
                  width:
                    sizeMode === "percent"
                      ? Math.max(SIGNATURE_MIN_PERCENT, Math.min(SIGNATURE_MAX_PERCENT, width))
                      : Math.max(SIGNATURE_MIN_PIXELS, Math.min(SIGNATURE_MAX_PIXELS, width)),
                }),
              });
            }}
          >
            {(Object.keys(SIGNATURE_SIZE_MODE_LABELS) as SignatureSizeMode[]).map((mode) => (
              <option key={mode} value={mode}>
                {SIGNATURE_SIZE_MODE_LABELS[mode]}
              </option>
            ))}
          </select>
        </div>
        <div className="flex items-center gap-2">
          <input
            aria-label="签名大小"
            className="w-full accent-primary"
            type="range"
            min={isPercent ? SIGNATURE_MIN_PERCENT : SIGNATURE_MIN_PIXELS}
            max={isPercent ? SIGNATURE_MAX_PERCENT : SIGNATURE_MAX_PIXELS}
            step={isPercent ? 1 : 8}
            value={spec.width}
            onChange={(event) => setWidth(Number(event.target.value))}
          />
          <span className="w-14 shrink-0 text-right text-[11px] tabular-nums text-muted-foreground">
            {isPercent ? `${spec.width}%` : `${spec.width}px`}
          </span>
        </div>
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center justify-between gap-2 text-xs">
          <span>不透明度</span>
          <span className="text-[11px] tabular-nums text-muted-foreground">
            {Math.round(spec.opacity * 100)}%
          </span>
        </div>
        <input
          aria-label="签名不透明度"
          className="w-full accent-primary"
          type="range"
          min={5}
          max={100}
          step={1}
          value={Math.round(spec.opacity * 100)}
          onChange={(event) => onChange({ opacity: Number(event.target.value) / 100 })}
        />
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center justify-between gap-2 text-xs">
          <span>边距</span>
          <span className="text-[11px] tabular-nums text-muted-foreground">
            {spec.margin_x}% / {spec.margin_y}%
          </span>
        </div>
        <div className="flex items-center gap-2">
          <input
            aria-label="水平边距"
            className="w-full accent-primary"
            type="range"
            min={0}
            max={15}
            step={0.5}
            value={spec.margin_x}
            onChange={(event) => onChange({ margin_x: Number(event.target.value) })}
          />
          <input
            aria-label="垂直边距"
            className="w-full accent-primary"
            type="range"
            min={0}
            max={15}
            step={0.5}
            value={spec.margin_y}
            onChange={(event) => onChange({ margin_y: Number(event.target.value) })}
          />
        </div>
      </div>

      {spec.offset_x !== 0 || spec.offset_y !== 0 ? (
        <div className="flex items-center justify-between gap-2 text-xs">
          <span className="text-muted-foreground">
            微调 {spec.offset_x.toFixed(1)}% / {spec.offset_y.toFixed(1)}%
          </span>
          <Button
            variant="ghost"
            size="sm"
            className="h-6 px-1.5 text-[11px] text-muted-foreground"
            onClick={() => onChange({ offset_x: 0, offset_y: 0 })}
          >
            归位
          </Button>
        </div>
      ) : null}
    </section>
  );
}

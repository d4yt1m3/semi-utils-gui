import { Cpu, FolderOpen, FolderSearch, Zap } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import type { GpuInfo } from "@/lib/types";
import { cn } from "@/lib/utils";

export interface ExportSettingsProps {
  outputFolder: string;
  quality: number;
  subsampling: number;
  overrideExisted: boolean;
  useGpu: boolean;
  gpuInfo: GpuInfo | null;
  onOutputFolderChange: (folder: string) => void;
  onQualityChange: (quality: number) => void;
  onSubsamplingChange: (subsampling: number) => void;
  onOverrideChange: (value: boolean) => void;
  onUseGpuChange: (value: boolean) => void;
  onPickFolder: () => void;
  onRevealFolder: () => void;
}

const QUALITY_PRESETS = [
  { value: 80, label: "80%", hint: "标准" },
  { value: 92, label: "92%", hint: "高画质" },
  { value: 100, label: "100%", hint: "极致" },
];

const SUBSAMPLING_OPTIONS = [
  { value: 0, label: "4:4:4", hint: "最高色彩" },
  { value: 1, label: "4:2:2", hint: "均衡" },
  { value: 2, label: "4:2:0", hint: "较小体积" },
];

export function ExportSettings({
  outputFolder,
  quality,
  subsampling,
  overrideExisted,
  useGpu,
  gpuInfo,
  onOutputFolderChange,
  onQualityChange,
  onSubsamplingChange,
  onOverrideChange,
  onUseGpuChange,
  onPickFolder,
  onRevealFolder,
}: ExportSettingsProps) {
  return (
    <div className="space-y-5">
      {/* Output folder */}
      <section className="space-y-2">
        <Label className="text-xs font-medium">输出目录</Label>
        <div className="rounded-lg border border-studio-hairline bg-studio-raised px-3 py-2">
          <input
            value={outputFolder}
            onChange={(event) => onOutputFolderChange(event.target.value)}
            placeholder="尚未选择输出目录"
            spellCheck={false}
            className="w-full bg-transparent font-mono text-[11px] text-foreground/90 outline-none placeholder:text-muted-foreground/60"
          />
        </div>
        <div className="flex items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            onClick={onPickFolder}
            className="h-7 flex-1 gap-1.5 text-[11px]"
          >
            <FolderSearch className="size-3.5" />
            选择
          </Button>
          <Button
            variant="outline"
            size="sm"
            onClick={onRevealFolder}
            disabled={!outputFolder}
            className="h-7 flex-1 gap-1.5 text-[11px]"
          >
            <FolderOpen className="size-3.5" />
            打开
          </Button>
        </div>
      </section>

      {/* Quality */}
      <section className="space-y-2.5">
        <div className="flex items-center justify-between">
          <Label className="text-xs font-medium">输出质量</Label>
          <span className="text-[11px] font-medium tabular-nums text-primary">
            {quality}%
          </span>
        </div>
        <Slider
          value={[quality]}
          min={60}
          max={100}
          step={1}
          onValueChange={([value]) => onQualityChange(value)}
        />
        <div className="flex gap-1.5">
          {QUALITY_PRESETS.map((preset) => (
            <button
              key={preset.value}
              type="button"
              onClick={() => onQualityChange(preset.value)}
              className={cn(
                "flex-1 rounded-md border px-2 py-1.5 text-center transition-colors",
                quality === preset.value
                  ? "border-primary/60 bg-primary/10 text-primary"
                  : "border-studio-hairline bg-studio-raised text-muted-foreground hover:text-foreground",
              )}
            >
              <span className="block text-[11px] font-semibold leading-tight">
                {preset.label}
              </span>
              <span className="block text-[9px] leading-tight opacity-70">
                {preset.hint}
              </span>
            </button>
          ))}
        </div>
      </section>

      {/* Chroma subsampling */}
      <section className="space-y-2">
        <Label className="text-xs font-medium">色度子采样</Label>
        <div className="flex overflow-hidden rounded-lg border border-studio-hairline">
          {SUBSAMPLING_OPTIONS.map((option, index) => (
            <button
              key={option.value}
              type="button"
              onClick={() => onSubsamplingChange(option.value)}
              className={cn(
                "flex-1 px-1 py-2 text-center transition-colors",
                index > 0 && "border-l border-studio-hairline",
                subsampling === option.value
                  ? "bg-primary/12 text-primary"
                  : "bg-studio-raised text-muted-foreground hover:text-foreground",
              )}
            >
              <span className="block text-[11px] font-semibold leading-tight">
                {option.label}
              </span>
              <span className="block text-[9px] leading-tight opacity-70">
                {option.hint}
              </span>
            </button>
          ))}
        </div>
      </section>

      {/* Overwrite */}
      <section className="rounded-lg border border-studio-hairline bg-studio-raised/60 px-3 py-2.5">
        <div className="flex items-start justify-between gap-3">
          <div className="min-w-0 space-y-0.5">
            <Label className="text-xs font-medium leading-none">
              覆盖已存在文件
            </Label>
            <p className="text-[10px] leading-relaxed text-muted-foreground">
              开启后同名文件会被直接覆盖；关闭时自动跳过已存在的照片。
            </p>
          </div>
          <Switch
            checked={overrideExisted}
            onCheckedChange={onOverrideChange}
            aria-label="覆盖已存在文件"
            className="mt-0.5 shrink-0"
          />
        </div>
      </section>

      {/* Performance & hardware acceleration */}
      <section className="space-y-2.5 border-t border-studio-hairline pt-4">
        <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">
          性能与硬件加速
        </h3>

        <div className="rounded-lg border border-studio-hairline bg-studio-raised/60 px-3 py-2.5">
          <div className="flex items-start justify-between gap-3">
            <div className="min-w-0 space-y-0.5">
              <Label className="text-xs font-medium leading-none">
                GPU 硬件加速
              </Label>
              <p className="text-[10px] leading-relaxed text-muted-foreground">
                开启后由显卡 (Metal / DX12 / Vulkan) 负责大图的缩放与合成，
                关闭时自动使用 CPU 引擎。
              </p>
            </div>
            <Switch
              checked={useGpu && Boolean(gpuInfo?.available)}
              onCheckedChange={onUseGpuChange}
              disabled={!gpuInfo?.available}
              aria-label="GPU 硬件加速"
              className="mt-0.5 shrink-0"
            />
          </div>

          <div className="mt-2.5 flex items-center gap-2 border-t border-studio-hairline pt-2.5">
            {gpuInfo?.available ? (
              <>
                <Badge variant="success" className="gap-1 px-1.5 py-0 text-[10px]">
                  <Zap className="size-3" />
                  {gpuInfo.adapter_name} · {gpuInfo.backend}
                </Badge>
                <span className="text-[10px] text-muted-foreground">
                  最大缓冲 {gpuInfo.max_buffer_mb.toLocaleString()} MB
                </span>
              </>
            ) : (
              <>
                <Badge variant="muted" className="gap-1 px-1.5 py-0 text-[10px]">
                  <Cpu className="size-3" />
                  未检测到可用 GPU
                </Badge>
                <span className="text-[10px] text-muted-foreground">
                  自动使用 CPU 引擎
                </span>
              </>
            )}
          </div>
        </div>
      </section>

      <p className="text-[10px] leading-relaxed text-muted-foreground/80">
        所有参数修改后会自动保存并立即应用到预览与批量导出。
      </p>
    </div>
  );
}

import * as React from "react";
import {
  CircleAlert,
  FileJson,
  FolderOpen,
  FolderPlus,
  Pencil,
  RotateCcw,
  Save,
  Trash2,
} from "lucide-react";
import { toast } from "sonner";

import { TemplateEditor } from "@/components/template-editor";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog, PromptDialog } from "@/components/dialogs";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import type { UseConfigResult } from "@/hooks/use-config";
import { pickFolder, revealInFileManager } from "@/lib/tauri";
import { cn } from "@/lib/utils";

export interface ConfigPanelProps {
  configApi: UseConfigResult;
  editing: boolean;
  onEditingChange: (editing: boolean) => void;
}

function FolderField({
  id,
  label,
  value,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  value: string;
  disabled?: boolean;
  onChange: (value: string) => void;
}) {
  const [picking, setPicking] = React.useState(false);

  const browse = async () => {
    setPicking(true);
    try {
      const picked = await pickFolder(value || undefined);
      if (picked) onChange(picked);
    } catch (e) {
      toast.error("选择文件夹失败", {
        description: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setPicking(false);
    }
  };

  const reveal = async () => {
    if (!value) {
      toast.error("尚未设置文件夹");
      return;
    }
    try {
      await revealInFileManager(value);
    } catch (e) {
      toast.error("无法在文件管理器中显示", {
        description: e instanceof Error ? e.message : String(e),
      });
    }
  };

  return (
    <div className="space-y-1.5">
      <Label htmlFor={id}>{label}</Label>
      <div className="flex items-center gap-1.5">
        <Input
          id={id}
          value={value}
          disabled={disabled}
          spellCheck={false}
          placeholder="未设置"
          onChange={(e) => onChange(e.target.value)}
          className="font-mono text-xs"
        />
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="shrink-0"
          onClick={() => void browse()}
          disabled={disabled}
          loading={picking}
        >
          <FolderOpen />
          浏览
        </Button>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          className="shrink-0"
          onClick={() => void reveal()}
          disabled={disabled || !value}
          aria-label={`在文件管理器中显示${label}`}
        >
          <FolderOpen />
        </Button>
      </div>
    </div>
  );
}

export function ConfigPanel({
  configApi,
  editing,
  onEditingChange,
}: ConfigPanelProps) {
  const { draft, templates, dirty, saving, patch } = configApi;

  const [newOpen, setNewOpen] = React.useState(false);
  const [saveAsOpen, setSaveAsOpen] = React.useState(false);
  const [deleteOpen, setDeleteOpen] = React.useState(false);

  const quality = draft.quality ?? 80;

  const handleSave = async () => {
    const ok = await configApi.save();
    if (ok) onEditingChange(false);
  };

  const handleCancel = () => {
    configApi.reset();
    onEditingChange(false);
  };

  const statusBadge = !editing
    ? { label: "已保存", variant: "success" as const }
    : dirty
      ? { label: "编辑中 · 未保存", variant: "warning" as const }
      : { label: "编辑中", variant: "secondary" as const };

  /** Template management always stays available and implicitly enters edit mode. */
  const enterEditing = React.useCallback(() => {
    if (!editing) onEditingChange(true);
  }, [editing, onEditingChange]);

  return (
    <section className="flex h-full min-h-0 flex-col bg-card">
      <div className="flex h-11 shrink-0 items-center justify-between gap-2 border-b px-4">
        <h2 className="text-sm font-semibold">配置与模板</h2>
        <Badge variant={statusBadge.variant} className="gap-1">
          {dirty ? <CircleAlert className="size-3" /> : null}
          {statusBadge.label}
        </Badge>
      </div>

      <div className="scrollbar-thin min-h-0 flex-1 space-y-5 overflow-y-auto px-4 py-4">
        <FolderField
          id="input-folder"
          label="输入文件夹"
          value={draft.input_folder}
          disabled={!editing}
          onChange={(value) => patch({ input_folder: value })}
        />

        <FolderField
          id="output-folder"
          label="输出文件夹"
          value={draft.output_folder}
          disabled={!editing}
          onChange={(value) => patch({ output_folder: value })}
        />

        <div className="flex items-center justify-between gap-3 rounded-lg border border-dashed px-3 py-2.5">
          <div className="space-y-0.5">
            <Label htmlFor="override-switch">覆盖已存在</Label>
            <p
              className={cn(
                "text-xs",
                draft.override_existed
                  ? "text-destructive"
                  : "text-muted-foreground",
              )}
            >
              {draft.override_existed
                ? "同名输出文件将被直接覆盖"
                : "同名输出文件将被自动跳过"}
            </p>
          </div>
          <Switch
            id="override-switch"
            checked={draft.override_existed}
            disabled={!editing}
            onCheckedChange={(checked) => patch({ override_existed: checked })}
            className={cn(
              "data-[state=checked]:bg-destructive data-[state=checked]:focus-visible:ring-destructive/30",
            )}
          />
        </div>

        <div className="space-y-2">
          <div className="flex items-center justify-between">
            <Label htmlFor="quality-slider">输出质量</Label>
            <div className="flex items-center gap-1.5">
              <Input
                id="quality-input"
                type="number"
                min={60}
                max={100}
                value={quality}
                disabled={!editing}
                onChange={(e) => {
                  const next = Number.parseInt(e.target.value, 10);
                  if (Number.isNaN(next)) return;
                  patch({ quality: Math.min(100, Math.max(60, next)) });
                }}
                className="h-7 w-16 text-center text-xs tabular-nums"
              />
              <span className="text-xs text-muted-foreground">/ 100</span>
            </div>
          </div>
          <Slider
            id="quality-slider"
            min={60}
            max={100}
            step={1}
            value={[quality]}
            disabled={!editing}
            onValueChange={([next]) => {
              if (typeof next === "number") patch({ quality: next });
            }}
          />
        </div>

        <Separator />

        <div className="space-y-3">
          <div className="flex items-center justify-between gap-2">
            <Label htmlFor="template-select">模板管理</Label>
            <div className="flex items-center gap-1">
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                onClick={() => {
                  enterEditing();
                  setNewOpen(true);
                }}
                aria-label="新建模板"
                title="新建模板"
              >
                <FolderPlus />
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                onClick={() => {
                  enterEditing();
                  setSaveAsOpen(true);
                }}
                aria-label="另存为"
                title="另存为"
              >
                <FileJson />
              </Button>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                onClick={() => {
                  enterEditing();
                  setDeleteOpen(true);
                }}
                disabled={!draft.template_name}
                aria-label="删除模板"
                title="删除模板"
                className="text-destructive hover:text-destructive"
              >
                <Trash2 />
              </Button>
            </div>
          </div>

          <Select
            value={draft.template_name || undefined}
            onValueChange={(value) => {
              if (value === draft.template_name) return;
              enterEditing();
              void configApi.selectTemplate(value);
            }}
          >
            <SelectTrigger id="template-select">
              <SelectValue placeholder="选择一个模板" />
            </SelectTrigger>
            <SelectContent>
              {templates.length === 0 && !draft.template_name ? (
                <SelectItem value="__empty__" disabled>
                  暂无模板
                </SelectItem>
              ) : null}
              {draft.template_name &&
              !templates.includes(draft.template_name) ? (
                <SelectItem value={draft.template_name}>
                  {draft.template_name}
                </SelectItem>
              ) : null}
              {templates.map((name) => (
                <SelectItem key={name} value={name}>
                  {name}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>

          <TemplateEditor
            value={draft.template}
            onChange={(value) => patch({ template: value })}
            disabled={!editing}
          />
        </div>
      </div>

      <div className="flex shrink-0 items-center justify-between gap-2 border-t bg-muted/30 px-4 py-2.5">
        <div className="flex items-center gap-1.5">
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={() => onEditingChange(!editing)}
          >
            <Pencil />
            {editing ? "退出编辑" : "编辑配置"}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={handleCancel}
            disabled={!editing || !dirty}
          >
            <RotateCcw />
            取消
          </Button>
        </div>
        <Button
          type="button"
          size="sm"
          onClick={() => void handleSave()}
          disabled={!editing || !dirty}
          loading={saving}
        >
          <Save />
          保存配置
        </Button>
      </div>

      <PromptDialog
        open={newOpen}
        title="新建模板"
        description="输入新模板的名称，将基于默认骨架创建。"
        placeholder="例如：标准水印"
        confirmLabel="创建"
        onOpenChange={setNewOpen}
        onConfirm={async (name) => {
          const ok = await configApi.newTemplate(name);
          if (ok) toast.success("模板已创建");
          return ok;
        }}
      />

      <PromptDialog
        open={saveAsOpen}
        title="模板另存为"
        description="将当前编辑内容保存为一个新模板。"
        placeholder="例如：标准水印-副本"
        confirmLabel="另存为"
        onOpenChange={setSaveAsOpen}
        onConfirm={async (name) => {
          const ok = await configApi.saveAsTemplate(name);
          return ok;
        }}
      />

      <ConfirmDialog
        open={deleteOpen}
        title="删除模板"
        description={`确定要删除模板「${draft.template_name}」吗？此操作不可撤销。`}
        confirmLabel="删除"
        destructive
        onOpenChange={setDeleteOpen}
        onConfirm={() => configApi.removeTemplate(draft.template_name)}
      />
    </section>
  );
}

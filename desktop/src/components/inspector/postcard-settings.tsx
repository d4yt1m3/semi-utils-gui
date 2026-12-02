import * as React from "react";
import { toast } from "sonner";

import { TemplateSettings } from "@/components/inspector/template-settings";
import { Button } from "@/components/ui/button";
import type { TemplateSettingsSchema, TemplateSettingsValue, VisualControl } from "@/lib/style-schema";
import { listPostcardEmblems, pickPostcardEmblem, type PostcardEmblem } from "@/lib/tauri";

const positions = ["top-left", "top-right", "bottom-left", "bottom-right"];
const emblemControls: readonly VisualControl[] = [
  { id: "postcard_emblem_size", label: "校徽大小（%）", type: "number", default: 15, min: 5, max: 35, step: 1 },
  { id: "postcard_emblem_position", label: "校徽位置", type: "enum", default: "top-left", options: positions },
];
const textPosition: VisualControl = {
  id: "postcard_text_position", label: "文字位置", type: "enum", default: "bottom-right", options: positions,
};

export function PostcardSettings({ value, onChange }: {
  value: TemplateSettingsValue;
  onChange: (value: TemplateSettingsValue) => void;
}) {
  const [assets, setAssets] = React.useState<PostcardEmblem[]>([]);
  const [importing, setImporting] = React.useState(false);
  const valueRef = React.useRef(value);
  React.useEffect(() => { valueRef.current = value; }, [value]);
  React.useEffect(() => {
    let active = true;
    void listPostcardEmblems().then(
      (assets) => { if (active) setAssets(assets); },
      (error) => { if (active) toast.error("无法读取校徽素材", { description: String(error) }); },
    );
    return () => { active = false; };
  }, []);

  const setEmblem = (id: string) => {
    const current = valueRef.current;
    onChange({ ...current, visual: { ...current.visual, postcard_emblem: id } });
  };
  const importEmblem = async () => {
    setImporting(true);
    try {
      const emblem = await pickPostcardEmblem();
      if (!emblem) return;
      setAssets((previous) => previous.some(({ id }) => id === emblem.id) ? previous : [...previous, emblem]);
      setEmblem(emblem.id);
    } catch (error) {
      toast.error("导入校徽失败", { description: String(error) });
    } finally {
      setImporting(false);
    }
  };
  const selected = String(value.visual?.postcard_emblem ?? "");
  const schema: TemplateSettingsSchema = {
    text: [{ id: "caption", label: "正面文字" }],
    visual: [
      ...(selected ? emblemControls : []),
      ...(value.text?.caption?.content === "custom" ? [textPosition] : []),
    ],
  };

  return (
    <div className="space-y-3">
      <div className="flex items-end gap-2">
        <label className="min-w-0 flex-1 space-y-1 text-xs">
          <span className="block font-medium">校徽</span>
          <select className="h-8 w-full rounded-md border border-input bg-background px-2 text-xs"
            value={selected} disabled={importing} onChange={(event) => setEmblem(event.target.value)}>
            <option value="">不添加</option>
            {assets.map(({ id, name }) => <option key={id} value={id}>{name}</option>)}
            {selected && !assets.some(({ id }) => id === selected) && <option value={selected}>素材未找到</option>}
          </select>
        </label>
        <Button type="button" variant="outline" size="sm" className="h-8" disabled={importing}
          onClick={() => void importEmblem()}>
          {importing ? "导入中" : "导入校徽"}
        </Button>
      </div>
      <TemplateSettings schema={schema} value={value} onChange={onChange}
        textContentOptions={{ default: "不添加", custom: "自定义文字" }} />
    </div>
  );
}

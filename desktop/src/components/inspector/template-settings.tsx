import * as React from "react";
import { ChevronRight } from "lucide-react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { isTauriRuntime, listSystemFonts, type SystemFont } from "@/lib/tauri";

import {
  TEMPLATE_FONTS,
  TEXT_CONTENT_LABELS,
  type TemplateSettingsSchema,
  type TemplateSettingsValue,
  type TextContent,
  type TextSetting,
} from "@/lib/style-schema";

const VISUAL_OPTION_LABELS: Record<string, string> = {
  pill: "胶囊",
  circle: "圆形",
  bar: "条形",
  auto: "自动识别",
  generic: "通用",
  nikon: "尼康",
  sony: "索尼",
  fujifilm: "富士",
  "top-left": "左上",
  "top-right": "右上",
  "bottom-left": "左下",
  "bottom-right": "右下",
};

let systemFontRequest: Promise<SystemFont[]> | undefined;

const SELECT_CLASS = "h-8 w-full rounded-md border border-input bg-background px-2 text-xs";

export function TemplateSettings({
  schema, value, onChange, textContentOptions,
}: {
  schema: TemplateSettingsSchema;
  value: TemplateSettingsValue;
  onChange: (value: TemplateSettingsValue) => void;
  textContentOptions?: Partial<Record<TextContent, string>>;
}) {
  const [systemFonts, setSystemFonts] = React.useState<SystemFont[]>([]);
  React.useEffect(() => {
    if (!isTauriRuntime()) return;
    let mounted = true;
    systemFontRequest ??= listSystemFonts().then(
      (fonts) => fonts.sort((a, b) => a.label.localeCompare(b.label, "zh-CN")),
    );
    void systemFontRequest.then((fonts) => {
      if (mounted) setSystemFonts(fonts);
    }, () => {
      systemFontRequest = undefined;
    });
    return () => { mounted = false; };
  }, []);

  const changeText = (id: string, next: TextSetting) =>
    onChange({ ...value, text: { ...value.text, [id]: next } });

  return (
    <section aria-label="样式设置" className="flex flex-col gap-2 border-t border-studio-hairline pt-3">
      <h4 className="text-xs font-medium">样式设置</h4>
      {schema.visual.length > 0 && (
        <details className="group rounded-md border p-2.5"
          open={schema.visual.some((control) => control.id === "blur_brand") || undefined}>
          <summary className="flex cursor-pointer list-none items-center gap-1.5 text-xs font-medium [&::-webkit-details-marker]:hidden">
            <ChevronRight className="size-3 transition-transform group-open:rotate-90" />
            外观
          </summary>
          <div className="mt-3 flex flex-col gap-2">
            {schema.visual.map((control) => {
              const selected = value.visual?.[control.id] ?? control.default;
              const set = (next: boolean | number | string) =>
                onChange({ ...value, visual: { ...value.visual, [control.id]: next } });
              return (
                <div key={control.id} className="flex items-center justify-between gap-3 text-xs">
                  <label htmlFor={`visual-${control.id}`}>{control.label}</label>
                  {control.type === "boolean" ? (
                    <Switch id={`visual-${control.id}`} checked={selected === true} onCheckedChange={set} />
                  ) : control.type === "number" ? (
                    <Input id={`visual-${control.id}`} type="number" className="h-8 w-24"
                      min={control.min} max={control.max} step={control.step ?? 1} value={String(selected)}
                      onChange={(event) => {
                        const next = event.currentTarget.valueAsNumber;
                        if (Number.isFinite(next) && next >= control.min && next <= control.max) set(next);
                      }} />
                  ) : control.type === "enum" ? (
                    <select id={`visual-${control.id}`} className={`${SELECT_CLASS} max-w-28`}
                      value={String(selected)} onChange={(event) => set(event.target.value)}>
                      {control.options.map((option) => (
                        <option key={option} value={option}>{VISUAL_OPTION_LABELS[option] ?? option}</option>
                      ))}
                    </select>
                  ) : (
                    <Input id={`visual-${control.id}`} type="color" className="h-8 w-14 p-1"
                      value={String(selected).slice(0, 7)}
                      onChange={(event) => set(event.target.value + String(selected).slice(7))} />
                  )}
                </div>
              );
            })}
          </div>
        </details>
      )}
      {schema.text.map(({ id, label }) => {
        const text = value.text?.[id] ?? {};
        const patch = (partial: TextSetting) => changeText(id, { ...text, ...partial });
        const content = text.content ?? "default";
        return (
          <details key={id} className="group rounded-md border p-2.5">
            <summary className="flex cursor-pointer list-none items-center gap-1.5 text-xs font-medium [&::-webkit-details-marker]:hidden">
              <ChevronRight className="size-3 transition-transform group-open:rotate-90" />
              {label}
            </summary>
            <div className="mt-3 grid grid-cols-2 gap-2 text-xs">
              <label className="space-y-1">内容
                <select className={SELECT_CLASS} value={content}
                  onChange={(event) => patch({ content: event.target.value as TextContent })}>
                  {Object.entries(textContentOptions ?? TEXT_CONTENT_LABELS)
                    .map(([key, title]) => <option key={key} value={key}>{title}</option>)}
                </select>
              </label>
              {content !== "hidden" && (!textContentOptions || content === "custom") && (
                <>
                  <label className="min-w-0 space-y-1">字体
                    <select className={SELECT_CLASS} value={text.font ?? ""}
                      onChange={(event) => patch({ font: event.target.value || undefined })}>
                      <option value="">模板默认</option>
                      <optgroup label="内置字体">
                        {TEMPLATE_FONTS.filter(({ file }) => file).map(({ file, label }) =>
                          <option key={file} value={file}>{label}</option>)}
                      </optgroup>
                      {systemFonts.length > 0 && (
                        <optgroup label="本机字体">
                          {systemFonts.map(({ id, label }) => <option key={id} value={id}>{label}</option>)}
                        </optgroup>
                      )}
                      {text.font && !TEMPLATE_FONTS.some(({ file }) => file === text.font) &&
                        !systemFonts.some(({ id }) => id === text.font) && (
                          <option value={text.font}>{text.font.replace(/^system:/, "")}</option>
                        )}
                    </select>
                  </label>
                  <label className="space-y-1">字号比例（%）
                    <Input type="number" className="h-8" min={25} max={300} value={text.size ?? 100}
                      onChange={(event) => {
                        const size = event.currentTarget.valueAsNumber;
                        if (Number.isFinite(size) && size >= 25 && size <= 300) patch({ size });
                      }} />
                  </label>
                  <label className="space-y-1">颜色
                    <Input type="color" className="h-8 p-1" value={text.color ?? "#000000"}
                      onChange={(event) => patch({ color: event.target.value })} />
                  </label>
                </>
              )}
              {(content === "custom" || ["camera", "date", "gps", "place"].includes(content)) && (
                <label className="col-span-2 space-y-1">
                  {content === "custom" ? "文字" : "缺少元数据时显示"}
                  <Input className="h-8" maxLength={textContentOptions ? 240 : undefined}
                    placeholder={content === "place" ? "例如：中国·江苏" : undefined}
                    value={(content === "custom" ? text.value : text.fallback) ?? ""}
                    onChange={(event) => patch(content === "custom"
                      ? { value: event.target.value } : { fallback: event.target.value })} />
                </label>
              )}
              <Button className="col-span-2 justify-self-start" size="sm" variant="ghost"
                onClick={() => changeText(id, {})}>恢复该区域默认值</Button>
            </div>
          </details>
        );
      })}
    </section>
  );
}

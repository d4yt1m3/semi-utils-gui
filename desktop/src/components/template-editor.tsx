import * as React from "react";
import CodeMirror from "@uiw/react-codemirror";
import { json } from "@codemirror/lang-json";
import { oneDark } from "@codemirror/theme-one-dark";
import { Braces, Check, TriangleAlert } from "lucide-react";

import { Button } from "@/components/ui/button";
import { useTheme } from "@/components/theme-provider";
import { cn } from "@/lib/utils";

export interface TemplateEditorProps {
  value: string;
  onChange: (value: string) => void;
  disabled?: boolean;
  /** Height of the editor viewport in pixels. */
  height?: string;
  className?: string;
}

const basicSetup = {
  lineNumbers: true,
  foldGutter: true,
  highlightActiveLine: true,
  highlightActiveLineGutter: true,
  bracketMatching: true,
  closeBrackets: true,
  autocompletion: true,
  searchKeymap: true,
  codeFolding: true,
  indentOnInput: true,
};

export function TemplateEditor({
  value,
  onChange,
  disabled,
  height = "240px",
  className,
}: TemplateEditorProps) {
  const { resolvedTheme } = useTheme();
  const [focused, setFocused] = React.useState(false);

  const trimmed = value.trim();
  let jsonValid = true;
  let jsonMessage = "";
  if (trimmed.length > 0) {
    try {
      JSON.parse(trimmed);
    } catch (e) {
      jsonValid = false;
      jsonMessage = e instanceof Error ? e.message : "JSON 格式错误";
    }
  } else {
    jsonValid = false;
    jsonMessage = "模板内容为空";
  }

  const format = () => {
    try {
      const parsed = JSON.parse(trimmed);
      onChange(`${JSON.stringify(parsed, null, 2)}\n`);
    } catch {
      /* invalid JSON — nothing to format */
    }
  };

  const extensions = React.useMemo(() => [json()], []);

  return (
    <div className={cn("space-y-1.5", className)}>
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-xs">
          {jsonValid ? (
            <>
              <Check className="size-3.5 text-success" />
              <span className="text-muted-foreground">JSON 格式有效</span>
            </>
          ) : (
            <>
              <TriangleAlert className="size-3.5 text-destructive" />
              <span className="text-destructive">{jsonMessage}</span>
            </>
          )}
        </div>
        <Button
          type="button"
          variant="ghost"
          size="sm"
          onClick={format}
          disabled={disabled || !jsonValid}
          className="h-7 text-xs"
        >
          <Braces className="size-3.5" />
          格式化 JSON
        </Button>
      </div>

      <div
        className={cn(
          "overflow-hidden rounded-md border bg-muted/30 transition-shadow focus-within:border-ring focus-within:ring-[3px] focus-within:ring-ring/30",
          disabled && "pointer-events-none opacity-60",
        )}
      >
        <CodeMirror
          value={value}
          onChange={onChange}
          theme={resolvedTheme === "dark" ? oneDark : "light"}
          extensions={extensions}
          basicSetup={basicSetup}
          editable={!disabled}
          height={height}
          onFocus={() => setFocused(true)}
          onBlur={() => setFocused(false)}
          className={cn("text-[13px]", focused && "outline-none")}
        />
      </div>
    </div>
  );
}

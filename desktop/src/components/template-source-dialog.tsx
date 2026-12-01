import * as React from "react";
import { Braces, Save } from "lucide-react";

import { TemplateEditor } from "@/components/template-editor";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";

export interface TemplateSourceDialogProps {
  open: boolean;
  templateName: string;
  content: string;
  onOpenChange: (open: boolean) => void;
  onApply: (content: string) => void;
}

/**
 * The spacious template source drawer.
 *
 * It hosts the CodeMirror editor, the JSON validation and the
 * 「保存并应用」 action.
 */
export function TemplateSourceDialog({
  open,
  templateName,
  content,
  onOpenChange,
  onApply,
}: TemplateSourceDialogProps) {
  const [draft, setDraft] = React.useState(content);

  React.useEffect(() => {
    if (open) setDraft(content);
  }, [open, content]);

  const valid = React.useMemo(() => {
    try {
      JSON.parse(draft.trim());
      return draft.trim().length > 0;
    } catch {
      return false;
    }
  }, [draft]);

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="flex max-h-[88vh] flex-col gap-4 overflow-hidden sm:max-w-4xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Braces className="size-4 text-primary" />
            编辑模板源码 (JSON)
          </DialogTitle>
          <DialogDescription>
            当前模板：{templateName || "未选择"} — 修改后点击「保存并应用」即可立即生效。
          </DialogDescription>
        </DialogHeader>

        <div className="min-h-0 flex-1 overflow-y-auto">
          <TemplateEditor
            value={draft}
            onChange={setDraft}
            height="52vh"
          />
        </div>

        <DialogFooter>
          <Button
            variant="outline"
            size="sm"
            onClick={() => onOpenChange(false)}
          >
            取消
          </Button>
          <Button
            size="sm"
            disabled={!valid}
            className="gap-1.5"
            onClick={() => {
              onApply(draft);
              onOpenChange(false);
            }}
          >
            <Save className="size-3.5" />
            保存并应用
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

import * as React from "react";
import { FolderOpen, Moon, Sun } from "lucide-react";
import { toast } from "sonner";

import { useTheme } from "@/components/theme-provider";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { revealInFileManager } from "@/lib/tauri";

export interface HeaderBarProps {
  appVersion?: string;
  outputFolder: string;
}

export function HeaderBar({ appVersion, outputFolder }: HeaderBarProps) {
  const { resolvedTheme, toggleTheme } = useTheme();
  const [revealing, setRevealing] = React.useState(false);

  const handleReveal = async () => {
    if (!outputFolder) {
      toast.error("尚未设置输出目录");
      return;
    }
    setRevealing(true);
    try {
      await revealInFileManager(outputFolder);
    } catch (e) {
      toast.error("打开输出目录失败", {
        description: e instanceof Error ? e.message : String(e),
      });
    } finally {
      setRevealing(false);
    }
  };

  return (
    <header className="flex h-14 shrink-0 items-center justify-between gap-4 border-b bg-card/80 px-4 backdrop-blur-xl">
      <div className="flex items-center gap-3">
        <div className="flex size-8 items-center justify-center rounded-lg bg-primary text-primary-foreground shadow-sm">
          <svg
            viewBox="0 0 24 24"
            fill="none"
            className="size-4.5"
            aria-hidden
          >
            <path
              d="M4 7.5A2.5 2.5 0 0 1 6.5 5h3.05c.6 0 1.17.27 1.55.73l.8.98c.38.46.94.73 1.55.73h4.05A2.5 2.5 0 0 1 20 9.94v6.56A2.5 2.5 0 0 1 17.5 19h-11A2.5 2.5 0 0 1 4 16.5v-9Z"
              fill="currentColor"
              opacity="0.9"
            />
            <circle cx="9" cy="12" r="1.6" fill="currentColor" />
            <path
              d="M15 15.5a1.25 1.25 0 1 0 2.5 0 1.25 1.25 0 0 0-2.5 0Z"
              fill="currentColor"
            />
          </svg>
        </div>
        <div className="flex items-center gap-2">
          <span className="text-[15px] font-semibold tracking-tight">
            Semi-Utils Pro
          </span>
          <Badge variant="muted" className="font-mono text-[11px]">
            v{appVersion || "2.1.5"}
          </Badge>
        </div>
      </div>

      <div className="flex items-center gap-2">
        <Button
          variant="outline"
          size="sm"
          onClick={handleReveal}
          loading={revealing}
        >
          <FolderOpen />
          打开输出目录
        </Button>

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              variant="ghost"
              size="icon-sm"
              onClick={toggleTheme}
              aria-label="切换主题"
            >
              {resolvedTheme === "dark" ? <Sun /> : <Moon />}
            </Button>
          </TooltipTrigger>
          <TooltipContent>
            {resolvedTheme === "dark" ? "切换到浅色模式" : "切换到深色模式"}
          </TooltipContent>
        </Tooltip>
      </div>
    </header>
  );
}

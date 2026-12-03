import * as React from "react";
import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { Settings as SettingsIcon } from "lucide-react";
import { toast } from "sonner";

import { useTheme, type Theme } from "@/components/theme-provider";
import { Button } from "@/components/ui/button";
import {
  Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle, DialogTrigger,
} from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";

interface AvailableUpdate {
  version: string;
  notes: string;
  canInstall: boolean;
}

const AUTO_CHECK = "semi-utils-auto-check-updates";
const SKIPPED_VERSION_PREFIX = "semi-utils-skipped-update:";

export function Settings({ version, busy }: { version?: string; busy: boolean }) {
  const { theme, setTheme } = useTheme();
  const [settingsOpen, setSettingsOpen] = React.useState(false);
  // 默认关闭，等更新链加固后再打开：只有用户明确存过 "on" 才视为开启。
  const [autoCheck, setAutoCheck] = React.useState(() => localStorage.getItem(AUTO_CHECK) === "on");
  const [checking, setChecking] = React.useState(false);
  const [status, setStatus] = React.useState("");
  const [update, setUpdate] = React.useState<AvailableUpdate | null>(null);
  const [installing, setInstalling] = React.useState(false);
  const [progress, setProgress] = React.useState<number | null>(null);
  const [installError, setInstallError] = React.useState("");
  const started = React.useRef(false);
  const checkInFlight = React.useRef(false);

  const check = React.useCallback(async (manual: boolean) => {
    if (checkInFlight.current) return;
    checkInFlight.current = true;
    setChecking(true);
    try {
      const found = await invoke<AvailableUpdate | null>("check_app_update");
      const skipped = found && !manual && localStorage.getItem(SKIPPED_VERSION_PREFIX + found.version) === "yes";
      setStatus(found ? (skipped ? `已跳过 v${found.version}` : `可更新至 v${found.version}`) : "当前已是最新可用版本");
      if (found && !skipped && (manual || localStorage.getItem(AUTO_CHECK) !== "off")) {
        setInstallError("");
        setSettingsOpen(false);
        setUpdate(found);
      }
    } catch (error) {
      setStatus(`检查失败：${String(error)}`);
    } finally {
      checkInFlight.current = false;
      setChecking(false);
    }
  }, []);

  React.useEffect(() => {
    if (!started.current && isTauri()) {
      started.current = true;
      if (autoCheck) void check(false);
    }
  }, [autoCheck, check]);

  const openReleases = async (releaseVersion?: string) => {
    try {
      await invoke("open_app_releases", { version: releaseVersion ?? null });
    } catch (error) {
      toast.error(`无法打开发布页：${String(error)}`);
    }
  };

  const install = async () => {
    if (!update || busy || installing) return;
    setInstalling(true);
    setInstallError("");
    setProgress(null);
    const channel = new Channel<number | null>();
    channel.onmessage = setProgress;
    try {
      await invoke("install_app_update", { version: update.version, progress: channel });
    } catch (error) {
      setInstallError(`更新失败：${String(error)}`);
      setInstalling(false);
    }
  };

  return (
    <>
      <Dialog open={settingsOpen} onOpenChange={setSettingsOpen}>
        <DialogTrigger asChild>
          <Button variant="ghost" size="icon-sm" className="size-8" aria-label="设置" title="设置">
            <SettingsIcon className="size-4" />
          </Button>
        </DialogTrigger>
        <DialogContent aria-describedby={undefined}>
          <DialogHeader><DialogTitle>设置</DialogTitle></DialogHeader>
          <section className="space-y-3">
            <h3 className="text-sm font-semibold">通用</h3>
            <div className="flex items-center justify-between">
              <label htmlFor="settings-theme" className="text-sm">外观</label>
              <Select value={theme} onValueChange={(value) => setTheme(value as Theme)}>
                <SelectTrigger id="settings-theme" className="w-36"><SelectValue /></SelectTrigger>
                <SelectContent>
                  <SelectItem value="system">跟随系统</SelectItem>
                  <SelectItem value="light">浅色</SelectItem>
                  <SelectItem value="dark">深色</SelectItem>
                </SelectContent>
              </Select>
            </div>
          </section>
          <section className="space-y-3 border-t pt-4">
            <h3 className="text-sm font-semibold">更新</h3>
            <p className="text-sm text-muted-foreground">当前版本 {version ? `v${version}` : "—"}</p>
            <div className="flex items-center justify-between">
              <label htmlFor="auto-check-updates" className="text-sm">启动时检查更新</label>
              <Switch id="auto-check-updates" checked={autoCheck} onCheckedChange={(enabled) => {
                localStorage.setItem(AUTO_CHECK, enabled ? "on" : "off");
                setAutoCheck(enabled);
              }} />
            </div>
            <div className="flex gap-2">
              <Button variant="secondary" disabled={checking} onClick={() => void check(true)}>
                {checking ? "检查中…" : "检查更新"}
              </Button>
              <Button variant="ghost" onClick={() => void openReleases()}>GitHub 发布页</Button>
            </div>
            <p role="status" className="break-words text-sm text-muted-foreground">{status}</p>
          </section>
        </DialogContent>
      </Dialog>
      <Dialog open={update !== null} onOpenChange={(open) => {
        if (!open && !installing) setUpdate(null);
      }}>
        <DialogContent showCloseButton={!installing}>
          <DialogHeader>
            <DialogTitle>发现新版本 v{update?.version}</DialogTitle>
            <DialogDescription>当前版本 {version ? `v${version}` : "—"}</DialogDescription>
          </DialogHeader>
          {update?.notes && (
            <div className="max-h-64 overflow-auto whitespace-pre-wrap break-words rounded-md border p-3 text-sm">
              {update.notes}
            </div>
          )}
          {busy && update?.canInstall && <p className="text-sm">请在导出结束、配置保存成功后更新。</p>}
          {installing && <div role="status" className="space-y-2 text-sm">
            {progress === 100 ? "正在校验并安装…" : `正在下载… ${progress === null ? "" : `${progress}%`}`}
            <Progress value={progress} />
          </div>}
          {installError && <p role="alert" className="break-words text-sm text-destructive">{installError}</p>}
          <DialogFooter>
            <Button variant="ghost" disabled={installing} onClick={() => {
              if (update) {
                localStorage.setItem(SKIPPED_VERSION_PREFIX + update.version, "yes");
                setStatus(`已跳过 v${update.version}`);
              }
              setUpdate(null);
            }}>跳过此版本</Button>
            <Button variant="outline" disabled={installing} onClick={() => setUpdate(null)}>稍后</Button>
            {update?.canInstall ? (
              <Button disabled={busy || installing} onClick={() => void install()}>
                {installError ? "重试" : "更新"}
              </Button>
            ) : (
              <Button onClick={() => void openReleases(update?.version)}>前往下载</Button>
            )}
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}

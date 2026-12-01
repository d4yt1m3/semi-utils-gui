import { Images, UploadCloud } from "lucide-react";

export interface DropOverlayProps {
  visible: boolean;
}

/**
 * The full-window overlay that appears while the user drags files over the
 * application window.
 */
export function DropOverlay({ visible }: DropOverlayProps) {
  return (
    <div
      aria-hidden={!visible}
      className={[
        "pointer-events-none fixed inset-0 z-50 flex items-center justify-center transition-opacity duration-200",
        visible ? "opacity-100" : "opacity-0",
      ].join(" ")}
    >
      <div className="absolute inset-0 bg-black/55 backdrop-blur-[3px]" />

      <div className="relative m-6 flex w-full max-w-xl flex-col items-center gap-4 rounded-2xl border-2 border-dashed border-primary/70 bg-primary/5 px-10 py-14 text-center shadow-2xl shadow-black/40">
        <div className="flex size-16 items-center justify-center rounded-2xl bg-primary/15 text-primary ring-1 ring-inset ring-primary/30">
          <UploadCloud className="size-7" />
        </div>
        <div className="space-y-1.5">
          <h2 className="text-lg font-semibold text-white">释放以导入照片</h2>
          <p className="text-xs text-white/70">
            支持拖入单个照片、多个照片或整个文件夹
          </p>
        </div>
        <div className="flex items-center gap-1.5 text-[11px] text-white/50">
          <Images className="size-3.5" />
          JPEG · PNG · HEIC
        </div>
      </div>
    </div>
  );
}

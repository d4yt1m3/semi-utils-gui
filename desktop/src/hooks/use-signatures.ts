import * as React from "react";
import { toast } from "sonner";

import {
  deleteSignature as deleteSignatureCommand,
  getSignaturePng,
  importSignaturePng,
  listSignatures,
  pickSignatureImage,
  resetSignature as resetSignatureCommand,
  saveSignature as saveSignatureCommand,
  toAssetUrl,
  verifySignature,
} from "@/lib/tauri";
import type { SignatureSpec, SignatureVerifyResponse } from "@/lib/types";

export interface UseSignaturesResult {
  /** Every signature of the signature folder. */
  signatures: SignatureSpec[];
  /** The identifier of the built-in signatures. */
  builtinIds: string[];
  /** The absolute path of the signature folder. */
  signaturesDir: string;
  /** The signature that is currently stamped onto the photo. */
  active: SignatureSpec | undefined;
  /** The URL of the PNG of the active signature (empty when there is none). */
  activePngUrl: string;
  /** The URL of the PNG of every signature, keyed by its identifier. */
  pngUrls: Record<string, string>;
  /** `true` while the signature list is being loaded. */
  loading: boolean;
  /** Selects a signature (the placement options are kept). */
  select: (id: string | undefined) => void;
  /** Merges a partial update into the active signature. */
  update: (partial: Partial<SignatureSpec>) => void;
  /** Removes the active signature. */
  clear: () => void;
  /** Persists the placement options of the active signature. */
  persist: (partial?: Partial<SignatureSpec>) => Promise<void>;
  /** Imports a PNG as a new signature. */
  importPng: (path?: string) => Promise<SignatureSpec | undefined>;
  /** Deletes a signature. */
  remove: (id: string) => Promise<void>;
  /** Restores the default placement of a signature. */
  reset: (id: string) => Promise<void>;
  /** Checks that the PNG of a signature exists and can be decoded. */
  verify: (id: string) => Promise<SignatureVerifyResponse | undefined>;
  /** Refreshes the list of signatures. */
  refresh: () => Promise<void>;
}

/**
 * Holds the PNG signatures of the application.
 *
 * The signature is *independent* of the visual template: it is applied on top
 * of the rendered photo, therefore the very same signature works with every
 * template.
 */
export function useSignatures(): UseSignaturesResult {
  const [signatures, setSignatures] = React.useState<SignatureSpec[]>([]);
  const [builtinIds, setBuiltinIds] = React.useState<string[]>([]);
  const [signaturesDir, setSignaturesDir] = React.useState("");
  const [activeId, setActiveId] = React.useState<string | undefined>(() => localStorage.getItem("semi-utils-active-signature") ?? undefined);
  const [activePngUrl, setActivePngUrl] = React.useState("");
  const [pngUrls, setPngUrls] = React.useState<Record<string, string>>({});
  const [loading, setLoading] = React.useState(true);

  // The placement options of the active signature (the persisted spec is the
  // source of truth, the overrides are what the user tweaks).
  const [overrides, setOverrides] = React.useState<
    Partial<SignatureSpec> | undefined
  >();

  const refresh = React.useCallback(async () => {
    try {
      const response = await listSignatures();
      setSignatures(response.signatures ?? []);
      setBuiltinIds(response.builtin_ids ?? []);
      setSignaturesDir(response.signatures_dir ?? "");
    } catch {
      // Outside the desktop runtime the backend simply is not there.
      setSignatures([]);
      setBuiltinIds([]);
    } finally {
      setLoading(false);
    }
  }, []);

  React.useEffect(() => {
    void refresh();
  }, [refresh]);

  // The spec of the active signature (the stored one plus the overrides).
  const stored = React.useMemo(
    () => signatures.find((item) => item.id === activeId),
    [signatures, activeId],
  );

  // The signature that was selected last no longer exists (it was deleted
  // outside of the application) — fall back to no signature at all.
  React.useEffect(() => {
    if (!loading && activeId && !stored) {
      setActiveId(undefined);
      setOverrides(undefined);
    }
  }, [loading, activeId, stored]);

  const active = React.useMemo<SignatureSpec | undefined>(() => {
    if (!stored) return undefined;
    return { ...stored, ...overrides, id: stored.id, png: stored.png };
  }, [stored, overrides]);

  // The URL of the PNG of the active signature.
  React.useEffect(() => {
    if (!activeId) {
      setActivePngUrl("");
      return;
    }
    let cancelled = false;
    void getSignaturePng(activeId)
      .then((path) => {
        if (cancelled) return;
        setActivePngUrl(toAssetUrl(path));
      })
      .catch(() => {
        if (!cancelled) setActivePngUrl("");
      });
    return () => {
      cancelled = true;
    };
  }, [activeId, signatures]);

  // The URLs of the PNGs of every signature — the gallery shows them as the
  // preview of the card.
  React.useEffect(() => {
    if (signatures.length === 0) {
      setPngUrls({});
      return;
    }
    let cancelled = false;
    void (async () => {
      const entries = await Promise.all(
        signatures.map(async (signature) => {
          try {
            const path = await getSignaturePng(signature.id);
            return [signature.id, toAssetUrl(path)] as const;
          } catch {
            return [signature.id, ""] as const;
          }
        }),
      );
      if (cancelled) return;
      setPngUrls(Object.fromEntries(entries.filter(([, url]) => url)));
    })();
    return () => {
      cancelled = true;
    };
  }, [signatures]);

  React.useEffect(() => {
    if (activeId) localStorage.setItem("semi-utils-active-signature", activeId);
    else localStorage.removeItem("semi-utils-active-signature");
  }, [activeId]);

  const select = React.useCallback(
    (id: string | undefined) => {
      setActiveId(id);
      setOverrides(undefined);
    },
    [],
  );

  const update = React.useCallback((partial: Partial<SignatureSpec>) => {
    setOverrides((prev) => ({ ...(prev ?? {}), ...partial }));
  }, []);

  const clear = React.useCallback(() => {
    setActiveId(undefined);
    setOverrides(undefined);
  }, []);

  // The writes are serialized: a slider that is dragged quickly fires many
  // `persist` calls, and their responses would otherwise arrive out of order
  // and leave a stale spec on the disk.
  const writeQueue = React.useRef<Promise<unknown>>(Promise.resolve());
  const writeToken = React.useRef(0);

  const persist = React.useCallback(async (partial?: Partial<SignatureSpec>) => {
    if (!active) return;
    const next = { ...active, ...partial };
    const token = ++writeToken.current;

    writeQueue.current = writeQueue.current
      .catch(() => undefined)
      .then(async () => {
        try {
          const saved = await saveSignatureCommand(active.id, next);
          // A newer write already happened — its result wins.
          if (token !== writeToken.current) return;
          setSignatures((prev) =>
            prev.map((item) => (item.id === saved.id ? saved : item)),
          );
          setOverrides(undefined);
        } catch (e) {
          if (token !== writeToken.current) return;
          toast.error("保存签名失败", {
            description: e instanceof Error ? e.message : String(e),
          });
        }
      });

    await writeQueue.current;
  }, [active]);

  const importPng = React.useCallback(
    async (path?: string) => {
      try {
        const chosen =
          path ?? (await pickSignatureImage(signaturesDir || undefined));
        if (!chosen) return undefined;

        const spec = await importSignaturePng({ path: chosen });
        await refresh();
        setActiveId(spec.id);
        setOverrides(undefined);
        toast.success(`签名「${spec.name}」已导入`);
        return spec;
      } catch (e) {
        toast.error("导入签名失败", {
          description: e instanceof Error ? e.message : String(e),
        });
        return undefined;
      }
    },
    [refresh, signaturesDir],
  );

  const remove = React.useCallback(
    async (id: string) => {
      try {
        await deleteSignatureCommand(id);
        await refresh();
        if (activeId === id) {
          setActiveId(undefined);
          setOverrides(undefined);
        }
        toast.success(`签名「${id}」已删除`);
      } catch (e) {
        toast.error("删除签名失败", {
          description: e instanceof Error ? e.message : String(e),
        });
      }
    },
    [activeId, refresh],
  );

  const reset = React.useCallback(
    async (id: string) => {
      try {
        const spec = await resetSignatureCommand(id);
        await refresh();
        setOverrides(undefined);
        toast.success(`签名「${spec.name}」已恢复默认位置`);
      } catch (e) {
        toast.error("恢复签名失败", {
          description: e instanceof Error ? e.message : String(e),
        });
      }
    },
    [refresh],
  );

  const verify = React.useCallback(async (id: string) => {
    try {
      return await verifySignature(id);
    } catch {
      // Outside the desktop runtime the backend simply is not there.
      return undefined;
    }
  }, []);

  return {
    signatures,
    builtinIds,
    signaturesDir,
    active,
    activePngUrl,
    pngUrls,
    loading,
    select,
    update,
    clear,
    persist,
    importPng,
    remove,
    reset,
    verify,
    refresh,
  };
}

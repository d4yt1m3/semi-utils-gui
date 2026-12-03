// @vitest-environment jsdom
/**
 * Runtime check of the automatic update check.
 *
 * The update chain itself is untouched — only the frontend default changed.
 * This test therefore pins down the behaviour the user sees:
 *   - a fresh installation does not ask the backend for an update on startup,
 *   - an installation that once stored "off" keeps not asking,
 *   - an installation that explicitly stored "on" still asks on startup,
 *   - the manual "检查更新" button always asks, whatever the default is.
 */
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Settings } from "@/components/settings";

const AUTO_CHECK = "semi-utils-auto-check-updates";

const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => {
  void command;
  void args;
  return null;
});

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args?: Record<string, unknown>) => invoke(command, args),
  // The startup check only happens inside the Tauri runtime.
  isTauri: () => true,
  Channel: class {
    onmessage: ((value: number | null) => void) | null = null;
  },
}));

vi.mock("sonner", () => ({
  toast: { error: vi.fn(), success: vi.fn() },
}));

vi.mock("@/components/theme-provider", () => ({
  useTheme: () => ({
    theme: "dark",
    resolvedTheme: "dark",
    setTheme: vi.fn(),
    toggleTheme: vi.fn(),
  }),
}));

beforeEach(() => {
  invoke.mockClear();
  localStorage.clear();
});

afterEach(() => {
  cleanup();
});

/** The number of update checks the component asked the backend for. */
function checkCalls(): number {
  return invoke.mock.calls.filter((call) => call[0] === "check_app_update").length;
}

describe("Settings 的自动更新检查", () => {
  it("默认关闭：全新安装启动时不发请求", () => {
    render(<Settings version="3.0.0" busy={false} />);

    expect(checkCalls()).toBe(0);
  });

  it("存过 off 的安装启动时同样不发请求", () => {
    localStorage.setItem(AUTO_CHECK, "off");

    render(<Settings version="3.0.0" busy={false} />);

    expect(checkCalls()).toBe(0);
  });

  it("用户明确打开过的话，启动时仍然检查", async () => {
    localStorage.setItem(AUTO_CHECK, "on");

    render(<Settings version="3.0.0" busy={false} />);

    await waitFor(() => expect(checkCalls()).toBe(1));
  });

  it("手动的检查更新按钮始终可用", async () => {
    render(<Settings version="3.0.0" busy={false} />);

    fireEvent.click(screen.getByLabelText("设置"));
    fireEvent.click(await screen.findByRole("button", { name: "检查更新" }));

    await waitFor(() => expect(checkCalls()).toBe(1));
  });
});

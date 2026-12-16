// @vitest-environment jsdom
/**
 * Runtime check of the template gallery categories.
 *
 * The real component is driven through jsdom to assert the behaviour the
 * gallery has to provide:
 *   - first level categories with the expected labels,
 *   - second level gallery that only shows the browsed category,
 *   - the selection is independent of the browsed category,
 *   - the gallery follows the active template when it changes,
 *   - custom templates land in `自定义`,
 *   - the optional PNG import button,
 *   - the delete confirmation is preserved.
 *
 * Ported from the ad-hoc `tmp/gallery-category-check.tsx` script.
 */
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { TemplateGallery } from "@/components/inspector/template-gallery";
import { TooltipProvider } from "@/components/ui/tooltip";
import { TEMPLATE_CATEGORIES } from "@/lib/templates";

const BUILTIN = [
  "背景模糊",
  "logo居中",
  "标准水印",
  "标准水印2",
  "右下角参数",
  "相机机身合成",
  "拍立得",
  "美术馆卡纸",
];

const CUSTOM = ["我的模板A", "我的模板B"];

afterEach(() => {
  cleanup();
  localStorage.clear();
});

function renderGallery(
  props: Partial<React.ComponentProps<typeof TemplateGallery>> = {},
) {
  const onSelect = vi.fn();
  const onDelete = vi.fn();
  const onAddSignature = vi.fn();

  const view = render(
    <TooltipProvider delayDuration={0}>
      <TemplateGallery
        templates={[...BUILTIN, ...CUSTOM]}
        activeTemplate="标准水印"
        onSelect={onSelect}
        onDelete={onDelete}
        {...props}
      />
    </TooltipProvider>,
  );

  return { view, onSelect, onDelete, onAddSignature };
}

/** The tab of a category. */
function tab(label: string): HTMLElement {
  return screen.getByRole("tab", { name: label });
}

/** The card of a template. */
function card(label: string): HTMLElement {
  return screen.getByRole("button", { name: label });
}

describe("the categories of the gallery", () => {
  it("hides paused cards from categories, search and favorites without erasing preferences", () => {
    const key = "semi-utils-template-favorites";
    localStorage.setItem(key, JSON.stringify({ version: 1, items: ["赛博霓虹"] }));
    renderGallery({ templates: [...BUILTIN, "赛博霓虹", "赛博霓虹副本"] });
    fireEvent.click(tab("参数水印"));
    expect(card("相机机身合成")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "赛博霓虹" })).toBeNull();
    expect(tab("收藏 (0)")).toBeTruthy();
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "赛博" } });
    expect(card("赛博霓虹副本")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "赛博霓虹" })).toBeNull();
    expect(localStorage.getItem(key)).toContain("赛博霓虹");
  });

  it("omits the empty frame tab", () => {
    renderGallery();

    const tabs = screen.getAllByRole("tab");
    expect(screen.queryByRole("tab", { name: "边框与画幅" })).toBeNull();
    expect(tabs).toHaveLength(TEMPLATE_CATEGORIES.length);
    expect(tabs[0].textContent).toBe("收藏 (0)");
    for (const category of TEMPLATE_CATEGORIES.filter(({ id }) => id !== "frame")) {
      expect(tab(category.label)).toBeTruthy();
    }
  });

  it("preserves a saved frame until another template is selected", () => {
    const { view } = renderGallery({ activeTemplate: "拍立得" });
    expect(card("拍立得").getAttribute("aria-current")).toBe("true");
    view.rerender(
      <TooltipProvider>
        <TemplateGallery templates={BUILTIN} activeTemplate="标准水印" onSelect={vi.fn()} onDelete={vi.fn()} />
      </TooltipProvider>,
    );
    expect(screen.queryByRole("tab", { name: "边框与画幅" })).toBeNull();
    expect(card("标准水印")).toBeTruthy();
  });

  it("starts on the category of the active template", () => {
    renderGallery();

    expect(tab("Logo 水印").getAttribute("aria-selected")).toBe("true");
    expect(tab("参数水印").getAttribute("aria-selected")).toBe("false");
  });

  it("only shows the templates of the browsed category", () => {
    renderGallery();

    expect(card("标准水印")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "相机机身合成" })).toBeNull();
  });
});

describe("browsing and selecting", () => {
  it("does not select anything while browsing", () => {
    const { onSelect } = renderGallery();

    fireEvent.click(tab("参数水印"));

    expect(onSelect).not.toHaveBeenCalled();
    expect(tab("参数水印").getAttribute("aria-selected")).toBe("true");
    expect(card("相机机身合成")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "标准水印" })).toBeNull();
  });

  it("selects the template of a clicked card", () => {
    const { onSelect } = renderGallery();

    fireEvent.click(tab("参数水印"));
    fireEvent.click(card("相机机身合成"));

    expect(onSelect).toHaveBeenCalledTimes(1);
    expect(onSelect).toHaveBeenCalledWith("相机机身合成");
  });

  it("follows the active template when it changes", () => {
    const { view } = renderGallery();

    view.rerender(
      <TooltipProvider delayDuration={0}>
        <TemplateGallery
          templates={[...BUILTIN, ...CUSTOM]}
          activeTemplate="背景模糊"
          onSelect={() => {}}
          onDelete={() => {}}
        />
      </TooltipProvider>,
    );

    expect(tab("背景模糊").getAttribute("aria-selected")).toBe("true");
    expect(tab("参数水印").getAttribute("aria-selected")).toBe("false");
    expect(screen.queryByRole("button", { name: "尼康专用背景模糊" })).toBeNull();
  });
});

describe("the custom category", () => {
  it("lists the custom templates", () => {
    renderGallery();

    fireEvent.click(tab("自定义"));

    expect(card("我的模板A")).toBeTruthy();
    expect(card("我的模板B")).toBeTruthy();
  });

  it("hides the import button without the prop", () => {
    renderGallery();

    fireEvent.click(tab("自定义"));

    expect(screen.queryByRole("button", { name: /添加 PNG 签名/ })).toBeNull();
  });

  it("calls onAddSignature when the import button is clicked", () => {
    const onAddSignature = vi.fn();
    renderGallery({ onAddSignature });

    fireEvent.click(tab("自定义"));
    fireEvent.click(screen.getByRole("button", { name: /添加 PNG 签名/ }));

    expect(onAddSignature).toHaveBeenCalledTimes(1);
  });
});

describe("deleting a template", () => {
  it("asks for a confirmation and deletes afterwards", () => {
    const { onDelete } = renderGallery();

    fireEvent.click(tab("自定义"));
    fireEvent.click(screen.getByRole("button", { name: "删除模板 我的模板A" }));

    expect(document.querySelectorAll('[role="dialog"]')).toHaveLength(1);
    expect(document.body.textContent ?? "").toContain("我的模板A");
    expect(onDelete).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "删除" }));

    expect(onDelete).toHaveBeenCalledTimes(1);
    expect(onDelete).toHaveBeenCalledWith("我的模板A");
  });
});

describe("the accessibility of the gallery", () => {
  it("uses a tablist with exactly one selected tab", () => {
    renderGallery();

    expect(document.querySelectorAll('[role="tablist"]')).toHaveLength(1);
    expect(document.querySelectorAll('[role="tabpanel"]')).toHaveLength(1);

    const tabs = screen.getAllByRole("tab");
    expect(
      tabs.filter((el) => el.getAttribute("aria-selected") === "true"),
    ).toHaveLength(1);
    expect(tabs.filter((el) => el.getAttribute("tabindex") === "0")).toHaveLength(
      1,
    );
    expect(
      tabs.every(
        (el) => el.getAttribute("aria-controls") === "template-gallery-panel",
      ),
    ).toBe(true);
  });

  it("marks the active card with aria-current", () => {
    renderGallery();

    expect(card("标准水印").getAttribute("aria-current")).toBe("true");
    expect(card("logo居中").getAttribute("aria-current")).toBeNull();
  });

  it("renders the cards as real buttons", () => {
    renderGallery();

    expect(document.querySelectorAll('div[role="button"]')).toHaveLength(0);
    expect(screen.getByRole("button", { name: "标准水印" }).tagName).toBe(
      "BUTTON",
    );
  });

  it("gives every preview an empty alt text", () => {
    renderGallery();

    for (const image of Array.from(document.querySelectorAll("img"))) {
      expect(image.getAttribute("alt")).toBe("");
    }
  });
});

describe("the keyboard navigation of the tab bar", () => {
  it("moves with the arrow keys, Home and End", () => {
    renderGallery();

    fireEvent.keyDown(tab("Logo 水印"), { key: "ArrowRight" });
    expect(tab("参数水印").getAttribute("aria-selected")).toBe("true");

    fireEvent.keyDown(tab("参数水印"), { key: "ArrowLeft" });
    expect(tab("Logo 水印").getAttribute("aria-selected")).toBe("true");

    fireEvent.keyDown(tab("Logo 水印"), { key: "End" });
    expect(tab("自定义").getAttribute("aria-selected")).toBe("true");

    fireEvent.keyDown(tab("自定义"), { key: "Home" });
    expect(tab("收藏 (0)").getAttribute("aria-selected")).toBe("true");
  });
});

describe("template search and favorites", () => {
  it("searches across categories and restores the previous category on clear", () => {
    renderGallery();
    const search = screen.getByRole("searchbox", { name: "搜索模板" });
    fireEvent.change(search, { target: { value: "机身" } });
    expect(card("相机机身合成")).toBeTruthy();
    expect(screen.queryByRole("tablist")).toBeNull();
    fireEvent.keyDown(search, { key: "Escape" });
    expect(tab("Logo 水印").getAttribute("aria-selected")).toBe("true");
  });

  it("persists favorites and does not select a template when starring", () => {
    const { onSelect, view } = renderGallery();
    fireEvent.click(screen.getByRole("button", { name: "收藏模板 标准水印" }));
    expect(onSelect).not.toHaveBeenCalled();
    view.unmount();
    renderGallery();
    fireEvent.click(tab("收藏 (1)"));
    expect(card("标准水印")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "收藏模板 标准水印" }));
    expect(tab("收藏 (0)")).toBeTruthy();
  });
});

describe("the empty state", () => {
  it("is shown when there is no template at all", () => {
    render(
      <TooltipProvider delayDuration={0}>
        <TemplateGallery
          templates={[]}
          activeTemplate=""
          onSelect={() => {}}
          onDelete={() => {}}
        />
      </TooltipProvider>,
    );

    expect(document.body.textContent ?? "").toContain("还没有可用的模板");
  });
});

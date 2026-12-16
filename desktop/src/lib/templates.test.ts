/**
 * Cross-checks the gallery classification against the templates that really
 * ship in `config/templates/` — every template has to be classified exactly
 * once and the membership has to match the agreed spec.
 *
 * The template directory is resolved relative to this file, therefore the test
 * does not depend on the working directory it is started from.
 */
import { readdirSync } from "node:fs";
import { fileURLToPath } from "node:url";

import { describe, expect, it } from "vitest";

import {
  builtinTemplatePreview,
  groupTemplatesByCategory,
  LEGACY_BLUR_TEMPLATES,
  POSTCARD_TEMPLATE,
  SMART_BLUR_TEMPLATE,
  TEMPLATE_CATEGORIES,
  templateAccent,
  templateCategory,
  type TemplateCategoryId,
} from "./templates";

const TEMPLATE_DIR = fileURLToPath(
  new URL("../../../config/templates/", import.meta.url),
);

/** The bundled templates, grouped the way the gallery shows them. */
const EXPECTED_MEMBERS: Record<
  Exclude<TemplateCategoryId, "custom">,
  string[]
> = {
  blur: [
    SMART_BLUR_TEMPLATE,
    "背景模糊",
    "尼康专用背景模糊",
    "索尼专用背景模糊",
    "富士专用背景模糊",
    "小红书3比4画幅",
    "磨砂玻璃浮卡",
  ],
  logo: ["logo居中", "标准水印", "标准水印2", "色卡画廊", "美术馆卡纸"],
  params: [
    "右下角参数",
    "文件夹名+右下角参数",
    "橙色日期压印",
    "赛博霓虹",
    "暖色大地系",
    "相机机身合成",
    "相机机身合成-横版",
  ],
  frame: [
    "宝丽来撕边",
    "小红书竖版3比4封面",
    "联系印样网格",
    "极简黑白线框",
    "博物馆超大留白",
    "120中画幅6×6方片",
    "依尔福黑白暗房",
    "柯达Portra胶片条",
    "拍立得",
    "135胶片底片",
    "哈苏中画幅1比1",
    "电影宽银幕",
    "暗黑徕卡极简",
    "暗房黑边留白",
    "65比24全景留边",
    "杂志边栏",
    POSTCARD_TEMPLATE,
  ],
};

const onDisk = readdirSync(TEMPLATE_DIR)
  .filter((file) => file.endsWith(".json"))
  .map((file) => file.slice(0, -".json".length))
  .sort();

const expectedOnDisk = [
  ...EXPECTED_MEMBERS.blur,
  ...EXPECTED_MEMBERS.logo,
  ...EXPECTED_MEMBERS.params,
  ...EXPECTED_MEMBERS.frame,
].sort();

describe("bundled templates", () => {
  it("finds the templates of config/templates", () => {
    expect(onDisk.length).toBe(expectedOnDisk.length);
  });

  it("ships exactly the templates the spec knows about", () => {
    expect(onDisk).toEqual(expectedOnDisk);
  });
});

describe("templateCategory", () => {
  it("classifies every bundled template", () => {
    for (const name of onDisk) {
      expect(templateCategory(name)).not.toBe("custom");
    }
  });

  it("maps every template to the category of the spec", () => {
    for (const [id, members] of Object.entries(EXPECTED_MEMBERS)) {
      for (const name of members) {
        expect(templateCategory(name)).toBe(id);
      }
    }
  });

  it("treats an unknown template as a custom one", () => {
    expect(templateCategory("我的模板A")).toBe("custom");
    expect(templateCategory("")).toBe("custom");
  });
});

describe("groupTemplatesByCategory", () => {
  it("groups every template exactly once", () => {
    const groups = groupTemplatesByCategory(onDisk);
    const flattened = Object.values(groups).flat();

    // The smart blur template replaces the legacy blur templates.
    const hidden = onDisk.filter((name) =>
      LEGACY_BLUR_TEMPLATES.has(name),
    );
    expect(flattened.length).toBe(onDisk.length - hidden.length);
    expect(new Set(flattened).size).toBe(flattened.length);
    for (const name of hidden) {
      expect(flattened).not.toContain(name);
    }
  });

  it("keeps the legacy blur templates when there is no smart blur", () => {
    const withoutSmartBlur = onDisk.filter(
      (name) => name !== SMART_BLUR_TEMPLATE,
    );
    const groups = groupTemplatesByCategory(withoutSmartBlur);

    expect(groups.blur).toEqual(EXPECTED_MEMBERS.blur.filter((name) => name !== SMART_BLUR_TEMPLATE));
    expect(groups.logo).toEqual(EXPECTED_MEMBERS.logo);
    expect(groups.params).toEqual(EXPECTED_MEMBERS.params);
    expect(groups.frame).toEqual(EXPECTED_MEMBERS.frame);
    expect(groups.custom).toEqual([]);
    expect(Object.values(groups).flat().sort()).toEqual(withoutSmartBlur.sort());
  });

  it("hides the legacy blur templates in favour of the smart blur", () => {
    const groups = groupTemplatesByCategory(onDisk);

    expect(groups.blur).toEqual([
      SMART_BLUR_TEMPLATE,
      "小红书3比4画幅",
      "磨砂玻璃浮卡",
    ]);
    for (const legacy of LEGACY_BLUR_TEMPLATES) {
      expect(groups.blur).not.toContain(legacy);
    }
  });

  it("keeps the custom templates in 自定义 and in their given order", () => {
    const groups = groupTemplatesByCategory([...onDisk, "我的模板A", "我的模板B"]);

    expect(groups.custom).toEqual(["我的模板A", "我的模板B"]);
  });

  it("keeps the bundled order inside a category", () => {
    const groups = groupTemplatesByCategory([...EXPECTED_MEMBERS.frame].reverse());

    expect(groups.frame).toEqual(EXPECTED_MEMBERS.frame);
  });
});

describe("TEMPLATE_CATEGORIES", () => {
  it("has the labels and the order of the spec", () => {
    expect(TEMPLATE_CATEGORIES.map((category) => category.label).join(" / ")).toBe(
      "背景模糊 / Logo 水印 / 参数水印 / 边框与画幅 / 自定义",
    );
  });

  it("always ends with the custom category", () => {
    expect(TEMPLATE_CATEGORIES[TEMPLATE_CATEGORIES.length - 1].id).toBe("custom");
    expect(TEMPLATE_CATEGORIES.some((category) => category.id === "custom")).toBe(
      true,
    );
  });

  it("holds every bundled template exactly once", () => {
    const ids = new Set(TEMPLATE_CATEGORIES.map((category) => category.id));
    expect(ids.size).toBe(TEMPLATE_CATEGORIES.length);
  });
});

describe("preview helpers", () => {
  it("returns the bundled preview of a template", () => {
    expect(builtinTemplatePreview("标准水印")).toBe("/previews/standard1.jpeg");
    expect(builtinTemplatePreview("我的模板A")).toBeNull();
  });

  it("derives a deterministic accent color", () => {
    expect(templateAccent("我的模板A")).toMatch(/^hsl\(\d+ 62% 52%\)$/);
    expect(templateAccent("我的模板A")).toBe(templateAccent("我的模板A"));
    expect(templateAccent("我的模板A")).not.toBe(templateAccent("我的模板B"));
  });
});

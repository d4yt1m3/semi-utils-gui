/**
 * Helpers for the bundled visual template previews.
 *
 * The templates that ship with the application have a rendered preview in
 * `desktop/public/previews/` and belong to one of the gallery categories.
 * Custom templates get a generated fallback card instead and always live in
 * the `自定义` category.
 */

export const BUILTIN_TEMPLATE_PREVIEWS: Record<string, string> = {
  "宝丽来撕边": "/previews/polaroid_torn_edge.jpeg",
  "小红书竖版3比4封面": "/previews/xhs_editorial_cover.jpeg",
  "赛博霓虹": "/previews/cyber_neon.jpeg",
  "暖色大地系": "/previews/earth_tones.jpeg",
  "相机机身合成": "/previews/camera_body.jpeg",
  "相机机身合成-横版": "/previews/camera_body_wide.jpeg",
  "联系印样网格": "/previews/contact_sheet.jpeg",
  "极简黑白线框": "/previews/minimal_hairline.jpeg",
  "博物馆超大留白": "/previews/museum_wide_mat.jpeg",
  "120中画幅6×6方片": "/previews/medium_format_6x6.jpeg",
  "依尔福黑白暗房": "/previews/ilford_hp5_darkroom.jpeg",
  "柯达Portra胶片条": "/previews/kodak_portra_400.jpeg",
  "标准水印": "/previews/standard1.jpeg",
  "标准水印2": "/previews/standard2.jpeg",
  "尼康专用背景模糊": "/previews/nikon_blur.jpeg",
  "索尼专用背景模糊": "/previews/sony_blur.jpeg",
  "富士专用背景模糊": "/previews/fuji_blur.jpeg",
  "背景模糊": "/previews/blur.jpeg",
  "智能背景模糊": "/previews/blur.jpeg",
  "右下角参数": "/previews/normal1.jpeg",
  "文件夹名+右下角参数": "/previews/normal2.jpeg",
  "logo居中": "/previews/center_logo.jpeg",
  "色卡画廊": "/previews/palette_gallery.jpeg",
  "美术馆卡纸": "/previews/museum_mat.jpeg",
  "拍立得": "/previews/polaroid.jpeg",
  "小红书3比4画幅": "/previews/xhs_3_4.jpeg",
  "暗黑徕卡极简": "/previews/dark_leica.jpeg",
  "135胶片底片": "/previews/film_135.jpeg",
  "磨砂玻璃浮卡": "/previews/glass_card.jpeg",
  "哈苏中画幅1比1": "/previews/hasselblad_1_1.jpeg",
  "电影宽银幕": "/previews/cinema_letterbox.jpeg",
  "暗房黑边留白": "/previews/darkroom_black.jpeg",
  "65比24全景留边": "/previews/panorama_65_24.jpeg",
  "橙色日期压印": "/previews/orange_date.jpeg",
  "杂志边栏": "/previews/magazine_sidebar.jpeg",
  "明信片": "/previews/postcard.jpeg",
};

/** Returns the bundled preview of a template, or `null` for custom ones. */
export function builtinTemplatePreview(templateName: string): string | null {
  return BUILTIN_TEMPLATE_PREVIEWS[templateName] ?? null;
}

export const SMART_BLUR_TEMPLATE = "智能背景模糊";
export const POSTCARD_TEMPLATE = "明信片";
export const LEGACY_BLUR_TEMPLATES = new Set([
  "背景模糊", "尼康专用背景模糊", "索尼专用背景模糊", "富士专用背景模糊",
]);

// Keep the files and schema available for saved configurations and custom copies.
const PAUSED_TEMPLATES = new Set([
  "联系印样网格", "赛博霓虹", "小红书竖版3比4封面", "宝丽来撕边",
  "磨砂玻璃浮卡", "杂志边栏", "65比24全景留边", "博物馆超大留白",
  "暖色大地系", "135胶片底片", "哈苏中画幅1比1", "文件夹名+右下角参数",
  "右下角参数", "橙色日期压印",
  "极简黑白线框", "120中画幅6×6方片", "依尔福黑白暗房", "柯达Portra胶片条",
  "拍立得", "电影宽银幕", "暗黑徕卡极简", "暗房黑边留白", POSTCARD_TEMPLATE,
]);

export function galleryTemplates(names: readonly string[], active?: string) {
  const smartBlur = names.includes(SMART_BLUR_TEMPLATE);
  return names.filter((name) =>
    name === active ||
    (!PAUSED_TEMPLATES.has(name) && !(smartBlur && LEGACY_BLUR_TEMPLATES.has(name))),
  );
}

/** Deterministic accent color used for the fallback card of a custom template. */
export function templateAccent(templateName: string): string {
  let hash = 0;
  for (let index = 0; index < templateName.length; index += 1) {
    hash = (hash * 31 + templateName.charCodeAt(index)) % 360;
  }
  return `hsl(${hash} 62% 52%)`;
}

/* ------------------------------------------------------------------ */
/* Categories                                                          */
/* ------------------------------------------------------------------ */

/** Identifier of a first level gallery category. */
export type TemplateCategoryId =
  | "blur"
  | "logo"
  | "params"
  | "frame"
  | "custom";

export interface TemplateCategory {
  id: TemplateCategoryId;
  label: string;
}

/**
 * Members of every category, in the order they are shown in the gallery.
 *
 * Every bundled template is listed exactly once; a template that is missing
 * from this table (a user created one) is treated as a custom template.
 */
const CATEGORY_MEMBERS: Record<TemplateCategoryId, readonly string[]> = {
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
  custom: [],
};

/** The first level categories of the template gallery, in display order. */
export const TEMPLATE_CATEGORIES: readonly TemplateCategory[] = [
  { id: "blur", label: "背景模糊" },
  { id: "logo", label: "Logo 水印" },
  { id: "params", label: "参数水印" },
  { id: "frame", label: "边框与画幅" },
  { id: "custom", label: "自定义" },
];

/** Category of every bundled template, built from {@link CATEGORY_MEMBERS}. */
const TEMPLATE_CATEGORY_BY_NAME: Record<string, TemplateCategoryId> = (() => {
  const map: Record<string, TemplateCategoryId> = {};
  for (const category of TEMPLATE_CATEGORIES) {
    for (const name of CATEGORY_MEMBERS[category.id]) {
      map[name] = category.id;
    }
  }
  return map;
})();

/** Sort rank of every bundled template — defines the order inside a category. */
const TEMPLATE_RANK_BY_NAME: Record<string, number> = (() => {
  const rank: Record<string, number> = {};
  let index = 0;
  for (const category of TEMPLATE_CATEGORIES) {
    for (const name of CATEGORY_MEMBERS[category.id]) {
      rank[name] = index;
      index += 1;
    }
  }
  return rank;
})();

/**
 * The category a template belongs to.
 *
 * Templates that are not part of the bundled set are custom ones and always
 * end up in the `自定义` category.
 */
export function templateCategory(templateName: string): TemplateCategoryId {
  return TEMPLATE_CATEGORY_BY_NAME[templateName] ?? "custom";
}

/** The templates of every category, keyed by category id. */
export type TemplateCategoryGroups = Record<TemplateCategoryId, string[]>;

/**
 * Splits the given templates into the gallery categories.
 *
 * The order inside a category follows the bundled order; custom templates
 * keep the order in which they were given.
 */
export function groupTemplatesByCategory(
  templates: readonly string[],
): TemplateCategoryGroups {
  const groups: TemplateCategoryGroups = {
    blur: [],
    logo: [],
    params: [],
    frame: [],
    custom: [],
  };

  const hideLegacyBlur = templates.includes(SMART_BLUR_TEMPLATE);
  for (const name of templates) {
    if (hideLegacyBlur && LEGACY_BLUR_TEMPLATES.has(name)) continue;
    groups[templateCategory(name)].push(name);
  }

  for (const category of TEMPLATE_CATEGORIES) {
    groups[category.id].sort((a, b) => {
      const rankA = TEMPLATE_RANK_BY_NAME[a] ?? Number.MAX_SAFE_INTEGER;
      const rankB = TEMPLATE_RANK_BY_NAME[b] ?? Number.MAX_SAFE_INTEGER;
      return rankA - rankB;
    });
  }

  return groups;
}

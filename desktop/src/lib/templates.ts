/**
 * Helpers for the bundled visual template previews.
 *
 * The seven templates that ship with the application have a rendered preview
 * in `desktop/public/previews/`. Custom templates get a generated fallback
 * card instead.
 */

export const BUILTIN_TEMPLATE_PREVIEWS: Record<string, string> = {
  "标准水印": "/previews/standard1.jpeg",
  "标准水印2": "/previews/standard2.jpeg",
  "尼康专用背景模糊": "/previews/nikon_blur.jpeg",
  "索尼专用背景模糊": "/previews/sony_blur.jpeg",
  "富士专用背景模糊": "/previews/fuji_blur.jpeg",
  "背景模糊": "/previews/blur.jpeg",
  "右下角参数": "/previews/normal1.jpeg",
  "文件夹名+右下角参数": "/previews/normal2.jpeg",
  "logo居中": "/previews/center_logo.jpeg",
  "色卡画廊": "/previews/palette_gallery.jpeg",
  "美术馆卡纸": "/previews/museum_mat.jpeg",
  "拍立得": "/previews/polaroid.jpeg",
  "小红书3比4画幅": "/previews/xhs_3_4.jpeg",
};

/** Returns the bundled preview of a template, or `null` for custom ones. */
export function builtinTemplatePreview(templateName: string): string | null {
  return BUILTIN_TEMPLATE_PREVIEWS[templateName] ?? null;
}

/** Deterministic accent color used for the fallback card of a custom template. */
export function templateAccent(templateName: string): string {
  let hash = 0;
  for (let index = 0; index < templateName.length; index += 1) {
    hash = (hash * 31 + templateName.charCodeAt(index)) % 360;
  }
  return `hsl(${hash} 62% 52%)`;
}

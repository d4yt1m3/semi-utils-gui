//! Font loading and text rendering.
//!
//! Pillow renders every text at a fixed size of 512 pixels and scales the
//! result down afterwards; the very same approach is used here so that the
//! rendered glyphs stay crisp.
//!
//! The layout follows `processor.generators.RichTextGenerator`:
//!
//! * the canvas is `advance_width x (ascent + descent)` pixels,
//! * the glyphs are drawn with their baseline at `ascent`,
//! * the ink is blended onto the (transparent) canvas the same way Pillow's
//!   `ImageDraw.text` does it (the colour is premultiplied with the coverage).

use std::path::{Path, PathBuf};

use ab_glyph::{point, Font, FontVec, Glyph, OutlinedGlyph, PxScale, ScaleFont};

use crate::engine::color::Rgba;
use crate::engine::image::Img;

/// The size every text is rendered at (Pillow uses the same value).
pub const BASE_FONT_SIZE: f32 = 512.0;

/// A loaded font.
pub struct LoadedFont {
    font: FontVec,
    fonts_dir: PathBuf,
}

impl LoadedFont {
    /// The underlying font.
    pub fn font(&self) -> &FontVec {
        &self.font
    }
}

/// Loads a font, falling back to a bundled font when the requested one is
/// missing (the same fallback chain as `processor.generators.load_font`).
pub fn load_font(font_path: Option<&str>, fonts_dir: &Path) -> Result<LoadedFont, String> {
    if let Some(requested) = font_path {
        if !requested.trim().is_empty() {
            let mut candidate = PathBuf::from(requested);
            if !candidate.is_absolute() {
                candidate = fonts_dir.join(requested);
            }
            if candidate.is_file() {
                if let Some(font) = load_font_file(&candidate, fonts_dir) {
                    return Ok(font);
                }
            }
        }
    }

    let fallbacks = [
        "AlibabaPuHuiTi-2-85-Bold.otf",
        "Roboto-Bold.ttf",
        "AlibabaPuHuiTi-2-45-Light.otf",
        "arial.ttf",
        "Arial.ttf",
        "DejaVuSans.ttf",
    ];
    for fallback in fallbacks {
        let candidate = fonts_dir.join(fallback);
        if candidate.is_file() {
            if let Some(font) = load_font_file(&candidate, fonts_dir) {
                return Ok(font);
            }
        }
    }

    Err(format!(
        "没有可用的字体 (字体目录: {})",
        fonts_dir.display()
    ))
}

/// Loads a font file.
fn load_font_file(path: &Path, fonts_dir: &Path) -> Option<LoadedFont> {
    let bytes = std::fs::read(path).ok()?;
    let font = FontVec::try_from_vec(bytes).ok()?;
    log::debug!("已加载字体: {}", path.display());
    Some(LoadedFont {
        font,
        fonts_dir: fonts_dir.to_path_buf(),
    })
}

/// A glyph together with its bounding box (in the "la" coordinate system).
struct PositionedGlyph {
    outlined: OutlinedGlyph,
    min_x: i64,
    min_y: i64,
}

/// Renders a text into an image.
///
/// The returned image has the width of the advance of the text and the height
/// of the font (`ascent + descent`).
pub fn render_text(text: &str, font: &LoadedFont, color: Rgba) -> Img {
    let scale = PxScale::from(BASE_FONT_SIZE);
    let font_ref = font.font();
    let scaled = font_ref.as_scaled(scale);

    let fallback = text
        .chars()
        .any(|character| !character.is_control() && scaled.glyph_id(character).0 == 0)
        .then(|| {
            load_font_file(
                &font.fonts_dir.join("AlibabaPuHuiTi-2-45-Light.otf"),
                &font.fonts_dir,
            )
        })
        .flatten();
    let fallback = fallback.as_ref().map(|font| font.font().as_scaled(scale));

    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let canvas_height = (ascent - descent).max(1.0).ceil() as u32;
    let ascent_i = ascent.round() as i64;

    // Lay the glyphs out and collect their bounding boxes.
    let mut glyphs: Vec<PositionedGlyph> = Vec::new();
    let mut pen_x = 0f32;

    for character in text.chars() {
        let glyph_font = fallback
            .as_ref()
            .filter(|fallback| {
                scaled.glyph_id(character).0 == 0 && fallback.glyph_id(character).0 != 0
            })
            .unwrap_or(&scaled);
        let glyph_id = glyph_font.glyph_id(character);
        let advance = glyph_font.h_advance(glyph_id);
        let glyph = Glyph {
            id: glyph_id,
            position: point(pen_x, 0.0),
            scale,
        };
        if let Some(outlined) = glyph_font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            glyphs.push(PositionedGlyph {
                min_x: bounds.min.x.floor() as i64,
                min_y: bounds.min.y.floor() as i64 + ascent_i,
                outlined,
            });
        }
        pen_x += advance;
    }

    if glyphs.is_empty() {
        // Nothing was drawn (e.g. an empty text) — Pillow produces a
        // transparent canvas with the width of the advance.
        let width = (pen_x.ceil() as i64).max(1) as u32;
        return Img::new(width, canvas_height, [0, 0, 0, 0]);
    }

    // The bounding box of the whole text.
    let mut bbox_x0 = i64::MAX;
    let mut bbox_y0 = i64::MAX;
    let mut bbox_x1 = i64::MIN;
    let mut bbox_y1 = i64::MIN;
    for glyph in &glyphs {
        let bounds = glyph.outlined.px_bounds();
        bbox_x0 = bbox_x0.min(glyph.min_x);
        bbox_y0 = bbox_y0.min(glyph.min_y);
        bbox_x1 = bbox_x1.max(bounds.max.x.ceil() as i64);
        bbox_y1 = bbox_y1.max(bounds.max.y.ceil() as i64 + ascent_i);
    }

    let buffer_width = (bbox_x1 - bbox_x0).max(1) as u32;
    let buffer_height = (bbox_y1 - bbox_y0).max(1) as u32;

    // Rasterise the glyphs into a coverage buffer (overlapping glyphs are
    // combined with `max`, exactly like FreeType does it).
    let mut coverage = vec![0f32; (buffer_width as usize) * (buffer_height as usize)];
    for glyph in &glyphs {
        let origin_x = glyph.min_x - bbox_x0;
        let origin_y = glyph.min_y - bbox_y0;
        glyph.outlined.draw(|x, y, value| {
            let px = origin_x + x as i64;
            let py = origin_y + y as i64;
            if px < 0 || py < 0 || px >= buffer_width as i64 || py >= buffer_height as i64 {
                return;
            }
            let index = (py as usize) * (buffer_width as usize) + px as usize;
            if value > coverage[index] {
                coverage[index] = value;
            }
        });
    }

    // The ink bounding box (the pixels that are actually covered).
    let mut ink_left = i64::MAX;
    let mut ink_right = i64::MIN;
    let mut ink_top = i64::MAX;
    let mut ink_bottom = i64::MIN;
    for y in 0..buffer_height as i64 {
        for x in 0..buffer_width as i64 {
            let index = (y as usize) * (buffer_width as usize) + x as usize;
            if coverage[index] > 0.0 {
                ink_left = ink_left.min(x);
                ink_right = ink_right.max(x + 1);
                ink_top = ink_top.min(y);
                ink_bottom = ink_bottom.max(y + 1);
            }
        }
    }

    if ink_left > ink_right {
        // Nothing was drawn (e.g. a space) — Pillow produces a transparent
        // canvas with the width of the advance.
        let width = (pen_x.ceil() as i64).max(1) as u32;
        return Img::new(width, canvas_height, [0, 0, 0, 0]);
    }

    // Pillow draws the ink at the offset of the text, which clips it when the
    // offset is positive.
    let offset_x = bbox_x0 + ink_left;
    let offset_y = bbox_y0 + ink_top;

    // Pillow sizes the canvas with the advance width of the text.
    let canvas_width = (pen_x.ceil() as i64).max(1) as u32;
    let mut canvas = Img::new(canvas_width, canvas_height, [0, 0, 0, 0]);

    for y in 0..buffer_height as i64 {
        for x in 0..buffer_width as i64 {
            let index = (y as usize) * (buffer_width as usize) + x as usize;
            let value = coverage[index];
            if value <= 0.0 {
                continue;
            }
            let target_x = offset_x + (x - ink_left);
            let target_y = offset_y + (y - ink_top);
            if target_x < 0 || target_x >= canvas.width as i64 {
                continue;
            }
            if target_y < 0 || target_y >= canvas.height as i64 {
                continue;
            }
            // Pillow blends the colour with the coverage of the glyph.
            let mask = (value * 255.0).round().clamp(0.0, 255.0) as u32;
            if mask == 0 {
                continue;
            }
            let index = ((target_y as usize) * (canvas.width as usize) + target_x as usize) * 4;
            for (channel, value) in color.iter().enumerate() {
                let src = *value as u32;
                let dst = canvas.data[index + channel] as u32;
                canvas.data[index + channel] = ((src * mask + dst * (255 - mask)) / 255) as u8;
            }
        }
    }

    canvas
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fonts_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../config/fonts")
            .canonicalize()
            .expect("fonts missing")
    }

    #[test]
    fn renders_chinese_with_a_latin_font() {
        let dir = fonts_dir();
        let latin = load_font(Some("Roboto-Regular.ttf"), &dir).unwrap();
        let chinese = load_font(Some("AlibabaPuHuiTi-2-45-Light.otf"), &dir).unwrap();
        assert_eq!(latin.font().glyph_id('苏').0, 0);
        let from_latin = render_text("苏", &latin, [0, 0, 0, 255]);
        let from_chinese = render_text("苏", &chinese, [0, 0, 0, 255]);
        let trimmed = |image: &Img| {
            let (x0, y0, x1, y1) = image.foreground_bbox(10.0, true, true, true, true);
            image.crop(x0, y0, x1, y1)
        };
        assert_eq!(trimmed(&from_latin).data, trimmed(&from_chinese).data);
    }

    #[test]
    fn loads_the_bundled_font() {
        let font =
            load_font(Some("AlibabaPuHuiTi-2-85-Bold.otf"), &fonts_dir()).expect("font missing");
        let scale = PxScale::from(BASE_FONT_SIZE);
        let scaled = font.font().as_scaled(scale);
        assert!(scaled.ascent() > 0.0);
    }

    #[test]
    fn renders_text_with_a_visible_ink_box() {
        let font =
            load_font(Some("AlibabaPuHuiTi-2-85-Bold.otf"), &fonts_dir()).expect("font missing");
        let image = render_text("NIKON", &font, [0, 0, 0, 255]);
        assert!(image.width > 0);
        assert!(image.height > 0);
        // The ink must not touch the very first pixel of the canvas.
        assert_eq!(image.pixel(0, 0)[3], 0);
    }

    #[test]
    fn renders_an_empty_image_for_a_space() {
        let font =
            load_font(Some("AlibabaPuHuiTi-2-85-Bold.otf"), &fonts_dir()).expect("font missing");
        let image = render_text(" ", &font, [0, 0, 0, 255]);
        // A space has no ink at all.
        assert!(image.data.chunks_exact(4).all(|pixel| pixel[3] == 0));
    }
}

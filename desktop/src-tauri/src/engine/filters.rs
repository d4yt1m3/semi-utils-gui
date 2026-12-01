//! The filters — the Rust port of `processor/filters.py`.

use std::sync::Arc;

use serde_json::Value as Json;

use crate::engine::image::Img;
use crate::engine::pipeline::{start_process, Buffer, PipelineContext};
use crate::engine::Resources;

/// The alignment of the text blocks (the `Alignment` enum of `processor.types`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Start,
    Center,
    End,
}

impl Alignment {
    /// Parses an alignment out of its enum name.
    pub fn from_name(name: &str) -> Option<Alignment> {
        match name.to_ascii_uppercase().as_str() {
            "START" | "TOP" | "LEFT" => Some(Alignment::Start),
            "CENTER" | "MIDDLE" => Some(Alignment::Center),
            "END" | "BOTTOM" | "RIGHT" => Some(Alignment::End),
            _ => None,
        }
    }

    /// The offset of an item inside a larger area.
    pub fn offset(self, size: i64, max_size: i64) -> i64 {
        match self {
            Alignment::Start => 0,
            Alignment::Center => (max_size - size) / 2,
            Alignment::End => max_size - size,
        }
    }
}

/// Reads an alignment out of the context.
pub fn get_alignment(context: &PipelineContext, key: &str, default: Alignment) -> Alignment {
    match context.get_str(key) {
        Some(name) => Alignment::from_name(&name).unwrap_or(default),
        None => default,
    }
}

/// `blur` — blurs the image.
pub fn blur(context: &mut PipelineContext) -> Result<(), String> {
    let radius = context.get_int("blur_radius", 5) as f32;
    let buffer = context.get_buffer()?;

    let mut result: Buffer = Vec::new();
    for image in buffer {
        // Pillow converts the image to RGB before the blur.
        let mut rgb = Img::new(image.width, image.height, [0, 0, 0, 255]);
        for (target, source) in rgb.data.chunks_exact_mut(4).zip(image.data.chunks_exact(4)) {
            target[0] = source[0];
            target[1] = source[1];
            target[2] = source[2];
            target[3] = 255;
        }
        result.push(Arc::new(rgb.gaussian_blur(radius)));
    }

    context.update_buffer(result);
    Ok(())
}

/// `resize` — scales the image.
pub fn resize(context: &mut PipelineContext) -> Result<(), String> {
    let width = context.get_int("width", 0);
    let height = context.get_int("height", 0);
    let scale = context.get("scale").cloned();
    let buffer = context.get_buffer()?;

    let mut result: Buffer = Vec::new();
    for image in buffer {
        let target = if width != 0 && height != 0 {
            (width as u32, height as u32)
        } else {
            let factor = if width != 0 {
                width as f64 / image.width as f64
            } else if height != 0 {
                height as f64 / image.height as f64
            } else if let Some(scale) = &scale {
                match scale {
                    Json::Number(number) => number.as_f64().unwrap_or(0.0),
                    Json::String(text) => text.trim().parse::<f64>().unwrap_or(0.0),
                    _ => 0.0,
                }
            } else {
                context.set("success", Json::Bool(false));
                return Ok(());
            };
            if factor <= 0.0 {
                context.set("success", Json::Bool(false));
                return Ok(());
            }
            (
                (image.width as f64 * factor) as u32,
                (image.height as f64 * factor) as u32,
            )
        };
        result.push(Arc::new(image.resize(target.0, target.1)));
    }

    context.update_buffer(result);
    Ok(())
}

/// `trim` — removes the uniform border of the image.
pub fn trim(context: &mut PipelineContext) -> Result<(), String> {
    let threshold = 10.0f32;
    let trim_left = context.get_bool("trim_left", true);
    let trim_right = context.get_bool("trim_right", true);
    let trim_top = context.get_bool("trim_top", true);
    let trim_bottom = context.get_bool("trim_bottom", true);

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        if image.width == 0 || image.height == 0 {
            continue;
        }
        let bbox = image.foreground_bbox(threshold, trim_left, trim_right, trim_top, trim_bottom);
        result.push(Arc::new(image.crop(bbox.0, bbox.1, bbox.2, bbox.3)));
    }

    context.update_buffer(result);
    Ok(())
}

/// `margin` — adds a border around the image.
pub fn margin(context: &mut PipelineContext) -> Result<(), String> {
    let left_margin = context.get_int("left_margin", 0);
    let right_margin = context.get_int("right_margin", 0);
    let top_margin = context.get_int("top_margin", 0);
    let bottom_margin = context.get_int("bottom_margin", 0);
    let color = context.get_color("margin_color", [255, 255, 255, 255])?;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let width = image.width as i64 + left_margin + right_margin;
        let height = image.height as i64 + top_margin + bottom_margin;
        let mut canvas = Img::new(width.max(0) as u32, height.max(0) as u32, color);
        canvas.paste(&image, left_margin, top_margin);
        result.push(Arc::new(canvas));
    }

    context.update_buffer(result);
    Ok(())
}

/// `margin_with_ratio` — pads the image so that it matches a given ratio.
pub fn margin_with_ratio(context: &mut PipelineContext) -> Result<(), String> {
    let buffer = context.get_buffer()?;
    if buffer.is_empty() {
        return Ok(());
    }

    let exif = context.get_exif();
    let exif_width = exif
        .get("ImageWidth")
        .and_then(|value| value.as_str().map(|text| text.trim().to_string()))
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0);
    let exif_height = exif
        .get("ImageHeight")
        .and_then(|value| value.as_str().map(|text| text.trim().to_string()))
        .and_then(|text| text.parse::<f64>().ok())
        .unwrap_or(0.0);

    let mut real_ratio = if exif_height != 0.0 {
        exif_width / exif_height
    } else {
        0.0
    };

    if let Some(ratio) = context.get_str("ratio") {
        if is_ratio_pattern(&ratio) {
            if let Some((width, height)) = ratio.split_once(':') {
                let width: f64 = width.parse().unwrap_or(0.0);
                let height: f64 = height.parse().unwrap_or(0.0);
                if height != 0.0 {
                    real_ratio = width / height;
                }
            }
        }
    }

    let image = &buffer[0];
    if image.height == 0 {
        return Ok(());
    }
    let current_ratio = image.width as f64 / image.height as f64;
    let threshold = 0.01;

    if current_ratio - real_ratio > threshold {
        let new_height = (image.width as f64 / real_ratio) as i64;
        let padding = new_height - image.height as i64;
        context.set("top_margin", Json::from(padding / 2));
        context.set("bottom_margin", Json::from(padding - padding / 2));
    } else if current_ratio - real_ratio < -threshold {
        let new_width = (image.height as f64 * real_ratio) as i64;
        let padding = new_width - image.width as i64;
        context.set("left_margin", Json::from(padding / 2));
        context.set("right_margin", Json::from(padding - padding / 2));
    } else {
        return Ok(());
    }

    margin(context)
}

/// `true` when the value matches the `[0-9.]+:[0-9.]+` pattern.
fn is_ratio_pattern(value: &str) -> bool {
    let mut parts = value.splitn(2, ':');
    let Some(left) = parts.next() else {
        return false;
    };
    let Some(right) = parts.next() else {
        return false;
    };
    !left.is_empty()
        && !right.is_empty()
        && left.chars().all(|c| c.is_ascii_digit() || c == '.')
        && right.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// `watermark` — renders the watermark block.
pub fn watermark(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let buffer = context.get_buffer()?;
    let image = buffer
        .first()
        .cloned()
        .ok_or_else(|| "watermark 需要一张图片".to_string())?;

    let color = context.get_color("color", [255, 255, 255, 255])?;
    let delimiter_color = context.get_color("delimiter_color", [0, 0, 0, 255])?;
    let delimiter_width = context.get_int("delimiter_width", (image.width as f64 * 0.003) as i64);
    let left_margin = context.get_int("left_margin", 0);
    let right_margin = context.get_int("right_margin", 0);
    let top_margin = context.get_int("top_margin", 0);
    let bottom_margin = context.get_int("bottom_margin", (image.height as f64 * 0.12) as i64);
    let middle_spacing = context.get_int("middle_spacing", (bottom_margin as f64 * 0.05) as i64);
    let right_alignment = get_alignment(context, "right_alignment", Alignment::End);

    // The four text blocks of the watermark.
    let mut blocks: Vec<Json> = Vec::new();
    for key in ["left_top", "left_bottom", "right_top", "right_bottom"] {
        let mut block = context
            .get(key)
            .and_then(|value| value.as_object().cloned())
            .ok_or_else(|| format!("watermark 缺少 {key}"))?;
        if !block.contains_key("height") {
            block.insert(
                "height".to_string(),
                Json::from((bottom_margin as f64 * 0.3) as i64),
            );
        }
        blocks.push(Json::Object(block));
    }

    let render_block = |block: &Json| -> Result<Arc<Img>, String> {
        let image = start_process(
            vec![block.clone()],
            None,
            None,
            None,
            Some(90),
            Some(2),
            resources,
        )?;
        Ok(Arc::new(image))
    };

    let left_top = render_block(&blocks[0])?;
    let left_bottom = render_block(&blocks[1])?;
    let right_top = render_block(&blocks[2])?;
    let right_bottom = render_block(&blocks[3])?;

    let left_logo = load_logo(context.get_str("left_logo").as_deref(), resources)?;
    let right_logo = load_logo(context.get_str("right_logo").as_deref(), resources)?;
    let center_logo = load_logo(context.get_str("center_logo").as_deref(), resources)?;
    let center_logo_height = context.get_int("center_logo_height", 0);

    let canvas_width = image.width as i64 + left_margin + right_margin;
    let canvas_height = image.height as i64 + top_margin + bottom_margin;
    let common_spacing = (canvas_width as f64 * 0.02) as i64;

    let mut canvas = Img::new(
        canvas_width.max(0) as u32,
        canvas_height.max(0) as u32,
        color,
    );
    canvas.paste_masked(&image, left_margin, top_margin);

    let footer_start_y = top_margin + image.height as i64;

    // The logo on the left.
    let mut left_logo_width = 0i64;
    if let Some(mut logo) = left_logo {
        let logo_size = canvas_height - footer_start_y;
        if logo_size > 0 {
            logo = Arc::new(logo.resize(logo_size as u32, logo_size as u32));
            canvas.paste_masked(&logo, left_margin, footer_start_y);
            left_logo_width = logo_size;
        }
    }

    // The logo in the middle.
    if let Some(mut logo) = center_logo {
        let logo_height = if center_logo_height != 0 {
            center_logo_height
        } else {
            canvas_height - footer_start_y
        };
        if logo_height > 0 {
            let resized = crate::engine::filters::resize_logo(&logo, logo_height as u32);
            logo = Arc::new(resized);
            let center_x = (canvas.width as i64 - logo.width as i64) / 2;
            let center_y = footer_start_y + ((canvas.height as i64 - footer_start_y) - logo.height as i64) / 2;
            canvas.paste_masked(&logo, center_x, center_y);
        }
    }

    // The text blocks.
    let elem_height = (left_top.height as i64 + left_bottom.height as i64)
        .max(right_top.height as i64 + right_bottom.height as i64)
        + middle_spacing;
    let elem_margin = (bottom_margin - elem_height) / 2;
    let l_x = left_margin + left_logo_width + common_spacing;

    let right_content_end_x = canvas_width - right_margin;

    let bottom_dist_lt = elem_margin + left_bottom.height as i64 + middle_spacing + left_top.height as i64;
    let lt_y = canvas_height - bottom_dist_lt;
    let bottom_dist_lb = elem_margin + left_bottom.height as i64;
    let lb_y = canvas_height - bottom_dist_lb;

    let rt_y = (lt_y + left_top.height as i64) - right_top.height as i64;
    let mut rt_x = right_content_end_x - right_top.width as i64 - common_spacing;
    let rb_y = (lb_y + left_bottom.height as i64) - right_bottom.height as i64;
    let mut rb_x = right_content_end_x - right_bottom.width as i64 - common_spacing;
    if right_alignment == Alignment::Start {
        rt_x = rt_x.min(rb_x);
        rb_x = rt_x.min(rb_x);
    }

    canvas.paste_masked(&left_top, l_x, lt_y);
    canvas.paste_masked(&left_bottom, l_x, lb_y);
    canvas.paste_masked(&right_top, rt_x, rt_y);
    canvas.paste_masked(&right_bottom, rb_x, rb_y);

    // The logo on the right.
    if let Some(mut logo) = right_logo {
        let logo_size = elem_height;
        if logo_size > 0 {
            let delimiter = Img::new(
                delimiter_width.max(1) as u32,
                (logo_size as f64 * 1.1) as u32,
                delimiter_color,
            );
            let delimiter_x = canvas_width
                - right_margin
                - right_top.width.max(right_bottom.width) as i64
                - 2 * common_spacing
                - delimiter.width as i64;
            let delimiter_y = footer_start_y + elem_margin - (logo_size as f64 * 0.05) as i64;
            canvas.paste_masked(&delimiter, delimiter_x, delimiter_y);

            logo = Arc::new(logo.resize(logo_size as u32, logo_size as u32));
            let right_logo_x = delimiter_x - common_spacing - logo_size;
            let right_logo_y = footer_start_y + elem_margin;
            canvas.paste_masked(&logo, right_logo_x, right_logo_y);
        }
    }

    context.update_buffer(vec![Arc::new(canvas)]);
    Ok(())
}

/// Scales a logo to the given height (keeping the aspect ratio).
fn resize_logo(logo: &Img, height: u32) -> Img {
    if logo.height == 0 || height == 0 {
        return logo.clone();
    }
    let factor = height as f64 / logo.height as f64;
    let width = ((logo.width as f64 * factor).round() as u32).max(1);
    logo.resize(width, height)
}

/// Loads a logo file.
fn load_logo(path: Option<&str>, resources: &Resources) -> Result<Option<Arc<Img>>, String> {
    let Some(path) = path else {
        return Ok(None);
    };
    if path.trim().is_empty() {
        return Ok(None);
    }
    let mut candidate = std::path::PathBuf::from(path);
    if !candidate.is_absolute() {
        candidate = resources.logos_dir.join(path);
    }
    if !candidate.exists() {
        log::warn!("找不到 Logo: {}", candidate.display());
        return Ok(None);
    }
    let image = crate::engine::io::load_image(&candidate)?;
    Ok(Some(Arc::new(image)))
}

/// `watermark_with_timestamp` — renders the timestamp in the bottom right.
pub fn watermark_with_timestamp(
    context: &mut PipelineContext,
    resources: &Resources,
) -> Result<(), String> {
    let buffer = context.get_buffer()?;
    let image = buffer
        .first()
        .cloned()
        .ok_or_else(|| "watermark_with_timestamp 需要一张图片".to_string())?;

    if !context.contains("height") {
        context.set("height", Json::from((image.height as f64 * 0.02) as i64));
    }

    // The timestamp is rendered with the `multi_rich_text` generator.
    crate::engine::generators::multi_rich_text(context, resources)?;

    let buffer = context.get_buffer()?;
    let text = buffer
        .first()
        .cloned()
        .ok_or_else(|| "watermark_with_timestamp 没有生成文字".to_string())?;

    let text_x = (image.width as f64 * 0.93) as i64 - text.width as i64;
    let text_y = (image.height as f64 * 0.95) as i64;

    let mut canvas = (*image).clone();
    canvas.paste_masked(&text, text_x, text_y);

    context.update_buffer(vec![Arc::new(canvas)]);
    Ok(())
}

/// `rounded_corner` — rounds the corners of the image.
pub fn rounded_corner(context: &mut PipelineContext) -> Result<(), String> {
    let radius = context.get_int("border_radius", 10);
    let buffer = context.get_buffer()?;

    let mut result: Buffer = Vec::new();
    for image in buffer {
        let mask = rounded_rect_mask(image.width, image.height, radius as f32);
        let mut canvas = Img::new(image.width, image.height, [0, 0, 0, 0]);
        canvas.paste(&image, 0, 0);
        // Pillow replaces the alpha channel with the mask.
        for (index, pixel) in canvas.data.chunks_exact_mut(4).enumerate() {
            pixel[3] = mask[index];
        }
        result.push(Arc::new(canvas));
    }

    context.update_buffer(result);
    Ok(())
}

/// Builds an anti-aliased rounded rectangle mask.
fn rounded_rect_mask(width: u32, height: u32, radius: f32) -> Vec<u8> {
    let mut mask = vec![0u8; (width as usize) * (height as usize)];
    let radius = radius.max(0.0).min(width as f32).min(height as f32);
    if radius <= 0.0 {
        mask.fill(255);
        return mask;
    }

    let radius_sq = radius * radius;
    for y in 0..height {
        for x in 0..width {
            // The distance to the rounded rectangle.
            let dx = if (x as f32) < radius {
                radius - x as f32
            } else if (x as f32) > width as f32 - radius {
                x as f32 - (width as f32 - radius)
            } else {
                0.0
            };
            let dy = if (y as f32) < radius {
                radius - y as f32
            } else if (y as f32) > height as f32 - radius {
                y as f32 - (height as f32 - radius)
            } else {
                0.0
            };
            let distance = (dx * dx + dy * dy).sqrt();
            // Anti-alias the edge of the corner.
            let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
            let _ = radius_sq;
            mask[(y as usize) * (width as usize) + x as usize] = (coverage * 255.0).round() as u8;
        }
    }
    mask
}

/// `shadow` — adds a drop shadow below the image.
pub fn shadow(context: &mut PipelineContext) -> Result<(), String> {
    let shadow_color = context.get_color("shadow_color", [0, 0, 0, 180])?;
    let shadow_radius = context.get_int("shadow_radius", 30);
    let falloff = 1.5f32;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();

    for image in buffer {
        if shadow_radius <= 0 {
            result.push(image);
            continue;
        }

        let width = image.width as i64;
        let height = image.height as i64;
        let padding = shadow_radius * 2;
        let full_width = width + padding * 2;
        let full_height = height + padding * 2;

        let mut background = Img::new(full_width as u32, full_height as u32, [0, 0, 0, 0]);
        let mut shadow_layer = Img::new(image.width, image.height, shadow_color);
        // The alpha channel of the shadow is the alpha channel of the image.
        for (index, pixel) in shadow_layer.data.chunks_exact_mut(4).enumerate() {
            pixel[3] = image.data[index * 4 + 3];
        }
        background.paste(&shadow_layer, padding, padding);

        let mut blurred = background.gaussian_blur(shadow_radius as f32);

        // Apply the alpha falloff curve.
        for pixel in blurred.data.chunks_exact_mut(4) {
            let alpha = pixel[3] as f32 / 255.0;
            let mut value = alpha.powf(falloff);
            if value < 0.01 {
                value = 0.0;
            }
            pixel[3] = (value * 255.0) as u8;
        }

        blurred.paste_masked(&image, padding, padding);
        result.push(Arc::new(blurred));
    }

    context.update_buffer(result);
    Ok(())
}

/// `crop` — cuts a rectangle out of the image.
pub fn crop(context: &mut PipelineContext) -> Result<(), String> {
    let mut width = context.get_int("width", 0);
    let mut height = context.get_int("height", 0);
    let offset = parse_offset(context.get_str("offset").as_deref())?;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();

    for image in buffer {
        let image_width = image.width as i64;
        let image_height = image.height as i64;

        if width <= 0 {
            width = image_width;
        }
        if height <= 0 {
            height = image_height;
        }

        let mut left = (image_width - width) / 2;
        let mut top = (image_height - height) / 2;

        left += offset.0;
        top += offset.1;

        left = left.max(0).min(image_width - width);
        top = top.max(0).min(image_height - height);

        let right = left + width;
        let bottom = top + height;

        result.push(Arc::new(image.crop_padded(left, top, right, bottom)));
    }

    context.update_buffer(result);
    Ok(())
}

/// Parses the `offset` of the crop filter.
fn parse_offset(value: Option<&str>) -> Result<(i64, i64), String> {
    let Some(value) = value else {
        return Ok((0, 0));
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok((0, 0));
    }
    let parsed: Json = serde_json::from_str(trimmed)
        .map_err(|err| format!("无法解析 offset: {err}"))?;
    let items = parsed
        .as_array()
        .ok_or_else(|| "offset 必须是数组".to_string())?;
    let x = items.first().and_then(|value| value.as_i64()).unwrap_or(0);
    let y = items.get(1).and_then(|value| value.as_i64()).unwrap_or(0);
    Ok((x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_alignments() {
        assert_eq!(Alignment::from_name("right"), Some(Alignment::End));
        assert_eq!(Alignment::from_name("BOTTOM"), Some(Alignment::End));
        assert_eq!(Alignment::from_name("left"), Some(Alignment::Start));
        assert_eq!(Alignment::from_name("center"), Some(Alignment::Center));
        assert_eq!(Alignment::from_name("nonsense"), None);
    }

    #[test]
    fn builds_a_rounded_mask() {
        let mask = rounded_rect_mask(10, 10, 3.0);
        assert_eq!(mask[0], 0);
        assert_eq!(mask[55], 255);
    }
}

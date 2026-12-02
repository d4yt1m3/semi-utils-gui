//! The filters — the Rust port of `processor/filters.py`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use rayon::prelude::*;
use serde_json::Value as Json;

use crate::engine::image::{blur_alpha_plane, Img};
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
        // If already opaque, skip allocating a 200MB copy just to set alpha=255!
        let blurred = if image.is_opaque() {
            image.gaussian_blur(radius)
        } else {
            let mut rgb = (*image).clone();
            rgb.data.par_chunks_exact_mut(4).for_each(|px| px[3] = 255);
            rgb.gaussian_blur(radius)
        };
        result.push(Arc::new(blurred));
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
        let dst_pixels = (target.0 as u64) * (target.1 as u64);
        let resized = if target.0 > image.width && target.1 > image.height && dst_pixels >= 50_000_000 {
            image.resize_bilinear(target.0, target.1)
        } else {
            image.resize(target.0, target.1)
        };
        result.push(Arc::new(resized));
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
    let color = if context.get("margin_color").is_some() {
        context.get_color("margin_color", [255, 255, 255, 255])?
    } else {
        context.get_color("color", [255, 255, 255, 255])?
    };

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
    // The footer is a horizontal band: its height has to follow the shorter
    // side of the photo, otherwise it swallows a portrait photo from the
    // bottom and the logo inside it grows out of proportion.
    let short_side = image.width.min(image.height) as f64;
    let bottom_margin = context.get_int("bottom_margin", (short_side * 0.12) as i64);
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

    let (left_pair, right_pair) = rayon::join(
        || rayon::join(|| render_block(&blocks[0]), || render_block(&blocks[1])),
        || rayon::join(|| render_block(&blocks[2]), || render_block(&blocks[3])),
    );
    let left_top = left_pair.0?;
    let left_bottom = left_pair.1?;
    let right_top = right_pair.0?;
    let right_bottom = right_pair.1?;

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
    if image.is_opaque() {
        canvas.paste(&image, left_margin, top_margin);
    } else {
        canvas.paste_masked(&image, left_margin, top_margin);
    }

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

    // The free space between the two text blocks. The logo has to fit into
    // it: a narrow (portrait) photo leaves less room than the footer would
    // like to use, and the logo would otherwise cover the text.
    let left_edge = l_x + left_top.width.max(left_bottom.width) as i64;
    let right_edge = rt_x.min(rb_x);
    let gap = (right_edge - left_edge).max(0);
    // The logo keeps a spacing to the text on both sides.
    let logo_gap = (gap - 2 * common_spacing).max(0);

    // The logo in the middle.
    if let Some(mut logo) = center_logo {
        let logo_height = if center_logo_height != 0 {
            center_logo_height
        } else {
            canvas_height - footer_start_y
        };
        if logo_height > 0 && logo_gap > 0 {
            let resized = crate::engine::filters::resize_logo(&logo, logo_height as u32);
            // Shrink the logo when the text blocks leave too little room.
            let resized = if resized.width as i64 > logo_gap {
                let height = ((logo_height as f64) * logo_gap as f64 / resized.width as f64)
                    .round()
                    .max(1.0) as u32;
                crate::engine::filters::resize_logo(&logo, height)
            } else {
                resized
            };
            logo = Arc::new(resized);
            let x = left_edge + common_spacing + (logo_gap - logo.width as i64) / 2;
            let center_y = footer_start_y + ((canvas.height as i64 - footer_start_y) - logo.height as i64) / 2;
            canvas.paste_masked(&logo, x, center_y);
        }
    }

    canvas.paste_masked(&left_top, l_x, lt_y);
    canvas.paste_masked(&left_bottom, l_x, lb_y);
    canvas.paste_masked(&right_top, rt_x, rt_y);
    canvas.paste_masked(&right_bottom, rb_x, rb_y);

    // The logo on the right.
    if let Some(mut logo) = right_logo {
        let delimiter_width = delimiter_width.max(1) as u32;
        let delimiter_x = canvas_width
            - right_margin
            - right_top.width.max(right_bottom.width) as i64
            - 2 * common_spacing
            - delimiter_width as i64;
        // The logo sits between the left text block and the delimiter, so it
        // shrinks when the footer is too narrow for it.
        let available = (delimiter_x - 2 * common_spacing - left_edge).max(0);
        let logo_size = elem_height.min(available);
        if logo_size > 0 {
            let delimiter = Img::new(
                delimiter_width,
                (logo_size as f64 * 1.1) as u32,
                delimiter_color,
            );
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

/// Loads a logo file (cached in memory across renders).
fn load_logo(path: Option<&str>, resources: &Resources) -> Result<Option<Arc<Img>>, String> {
    static LOGO_CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<Img>>>> = OnceLock::new();

    let Some(path) = path else {
        return Ok(None);
    };
    if path.trim().is_empty() {
        return Ok(None);
    }
    let candidate = resources.logo_path(path);
    if !candidate.exists() {
        log::warn!("找不到 Logo: {}", candidate.display());
        return Ok(None);
    }

    let cache = LOGO_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&candidate) {
            return Ok(Some(Arc::clone(cached)));
        }
    }

    let image = Arc::new(crate::engine::io::load_image(&candidate)?);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(candidate, Arc::clone(&image));
    }
    Ok(Some(image))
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
///
/// Only touches the four `r x r` corner squares (typically < 0.2% of pixels),
/// instead of allocating a full-frame mask and computing `sqrt` for every pixel.
pub fn rounded_corner(context: &mut PipelineContext) -> Result<(), String> {
    let radius = context.get_int("border_radius", 10);
    let buffer = context.get_buffer()?;

    let mut result: Buffer = Vec::new();
    for image in buffer {
        let mut canvas = (*image).clone();
        apply_rounded_corners(&mut canvas, radius as f32);
        result.push(Arc::new(canvas));
    }

    context.update_buffer(result);
    Ok(())
}

/// Applies anti-aliased rounded corners in-place by visiting only the 4 corner squares.
fn apply_rounded_corners(image: &mut Img, radius: f32) {
    let w = image.width;
    let h = image.height;
    let r = radius.max(0.0).min(w as f32).min(h as f32);
    if r <= 0.0 || w == 0 || h == 0 {
        return;
    }

    // Ensure interior pixels are opaque (matches Pillow replacing the alpha band with the mask).
    if !image.is_opaque() {
        image.data.par_chunks_exact_mut(4).for_each(|px| px[3] = 255);
    }

    let corner_span = (r.ceil() as u32 + 1).min(w).min(h);
    let stride = w as usize * 4;
    let wf = w as f32;
    let hf = h as f32;

    let set_corner = |data: &mut [u8], x: u32, y: u32| {
        let xf = x as f32;
        let yf = y as f32;
        let dx = if xf < r {
            r - xf
        } else if xf > wf - r {
            xf - (wf - r)
        } else {
            0.0
        };
        let dy = if yf < r {
            r - yf
        } else if yf > hf - r {
            yf - (hf - r)
        } else {
            0.0
        };
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let distance = (dx * dx + dy * dy).sqrt();
        let coverage = (r + 0.5 - distance).clamp(0.0, 1.0);
        data[y as usize * stride + x as usize * 4 + 3] = (coverage * 255.0).round() as u8;
    };

    // Top-left & top-right corners
    for y in 0..corner_span {
        for x in 0..corner_span {
            set_corner(&mut image.data, x, y);
        }
        let rx_start = w.saturating_sub(corner_span);
        for x in rx_start..w {
            set_corner(&mut image.data, x, y);
        }
    }
    // Bottom-left & bottom-right corners
    let by_start = h.saturating_sub(corner_span);
    for y in by_start..h {
        for x in 0..corner_span {
            set_corner(&mut image.data, x, y);
        }
        let rx_start = w.saturating_sub(corner_span);
        for x in rx_start..w {
            set_corner(&mut image.data, x, y);
        }
    }
}

/// Builds an anti-aliased rounded rectangle mask (kept for unit tests).
#[cfg(test)]
fn rounded_rect_mask(width: u32, height: u32, radius: f32) -> Vec<u8> {
    let mut img = Img::new(width, height, [255, 255, 255, 255]);
    apply_rounded_corners(&mut img, radius);
    img.data.chunks_exact(4).map(|px| px[3]).collect()
}

/// `shadow` — adds a drop shadow below the image.
///
/// Optimized to blur only the 1-channel alpha plane (4x less memory bandwidth,
/// multi-scale pyramid for large radii) and apply the `powf(1.5)` falloff via a
/// 256-entry lookup table in a single parallel pass.
pub fn shadow(context: &mut PipelineContext) -> Result<(), String> {
    let shadow_color = context.get_color("shadow_color", [0, 0, 0, 180])?;
    let shadow_radius = context.get_int("shadow_radius", 30);
    let falloff = 1.5f32;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();

    // Precompute 256-entry alpha falloff LUT (replaces 67M powf calls!)
    let mut falloff_lut = [0u8; 256];
    for i in 0..256 {
        let a = i as f32 / 255.0;
        let mut v = a.powf(falloff);
        if v < 0.01 {
            v = 0.0;
        }
        falloff_lut[i] = (v * 255.0) as u8;
    }

    for image in buffer {
        if shadow_radius <= 0 {
            result.push(image);
            continue;
        }

        let width = image.width as usize;
        let height = image.height as usize;
        let padding = (shadow_radius * 2) as usize;
        let full_w = width + padding * 2;
        let full_h = height + padding * 2;

        // Build 1-channel padded alpha plane directly from image's alpha channel
        let mut alpha_plane = vec![0u8; full_w * full_h];
        let src_stride = width * 4;
        alpha_plane[padding * full_w..(padding + height) * full_w]
            .par_chunks_exact_mut(full_w)
            .enumerate()
            .for_each(|(y, dst_row)| {
                let src_row = &image.data[y * src_stride..(y + 1) * src_stride];
                let dst_span = &mut dst_row[padding..padding + width];
                for (dst_a, src_px) in dst_span.iter_mut().zip(src_row.chunks_exact(4)) {
                    *dst_a = src_px[3];
                }
            });

        let blurred_alpha = blur_alpha_plane(
            &alpha_plane,
            full_w as u32,
            full_h as u32,
            shadow_radius as f32,
        );
        drop(alpha_plane);

        // Materialize shadow RGBA buffer in one parallel pass using the 256-entry LUT
        let mut blurred = Img::new(full_w as u32, full_h as u32, [0, 0, 0, 0]);
        let sc = shadow_color;
        blurred
            .data
            .par_chunks_exact_mut(full_w * 4)
            .zip(blurred_alpha.par_chunks_exact(full_w))
            .for_each(|(dst_row, alpha_row)| {
                for (px, &a) in dst_row.chunks_exact_mut(4).zip(alpha_row.iter()) {
                    let mapped = falloff_lut[a as usize];
                    if mapped != 0 {
                        px[0] = sc[0];
                        px[1] = sc[1];
                        px[2] = sc[2];
                        px[3] = mapped;
                    }
                }
            });

        blurred.paste_masked(&image, padding as i64, padding as i64);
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
pub(crate) fn parse_offset(value: Option<&str>) -> Result<(i64, i64), String> {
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

/// Parses a rational aspect ratio string such as `"3:4"`, `"4:5"`, `"1:1"`, `"16:9"`.
pub(crate) fn parse_aspect_ratio(raw: &str) -> Option<(u32, u32)> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "original" || trimmed == "none" {
        return None;
    }
    let (left, right) = trimmed.split_once(':')?;
    let rw = left.trim().parse::<u32>().ok()?;
    let rh = right.trim().parse::<u32>().ok()?;
    if rw == 0 || rh == 0 {
        return None;
    }
    Some((rw, rh))
}

/// Computes exact target canvas dimensions `(canvas_w, canvas_h)` for a foreground
/// of size `(fw, fh)` with minimum margin `pad` such that the foreground is NEVER
/// cropped and `canvas_w / canvas_h ≈ rw / rh`.
pub(crate) fn compute_canvas_fit_size(
    fw: u32,
    fh: u32,
    pad: u32,
    rw: u32,
    rh: u32,
) -> (u32, u32) {
    let min_w = fw.saturating_add(pad.saturating_mul(2)).max(1);
    let min_h = fh.saturating_add(pad.saturating_mul(2)).max(1);

    if (min_w as u64) * (rh as u64) >= (min_h as u64) * (rw as u64) {
        let canvas_w = min_w;
        let canvas_h = (((min_w as f64) * (rh as f64)) / (rw as f64))
            .round()
            .max(min_h as f64) as u32;
        (canvas_w, canvas_h)
    } else {
        let canvas_h = min_h;
        let canvas_w = (((min_h as f64) * (rw as f64)) / (rh as f64))
            .round()
            .max(min_w as f64) as u32;
        (canvas_w, canvas_h)
    }
}

/// `canvas_fit` — places the full uncropped image onto an exact aspect-ratio canvas
/// (e.g. `3:4` for Xiaohongshu, `4:5` for Instagram, `1:1` for square gallery).
///
/// Backdrop modes:
/// * `"solid"` (default) — fills with `color` (default `#FFFFFF`).
/// * `"adaptive"` — uses `color` if provided, else extracts OKLab adaptive paper tint.
/// * `"blur"` — cover-scales the original photo and applies Gaussian blur.
pub fn canvas_fit(context: &mut PipelineContext, original: &Buffer) -> Result<(), String> {
    let ratio_raw = context.get_str("ratio").unwrap_or_default();
    let Some((rw, rh)) = parse_aspect_ratio(&ratio_raw) else {
        return Ok(());
    };

    let padding_vh = context.get_float("padding_vh", 5.0).clamp(0.0, 35.0);
    let backdrop = context
        .get_str("backdrop")
        .unwrap_or_else(|| "solid".to_string())
        .to_ascii_lowercase();
    let anchor = context
        .get_str("anchor")
        .unwrap_or_else(|| "center".to_string())
        .to_ascii_lowercase();
    let blur_radius = context.get_float("blur_radius", 55.0).max(1.0);
    let has_explicit_color = context.get("color").is_some();
    let explicit_color = context.get_color("color", [255, 255, 255, 255])?;
    let enable_shadow = context.get_bool("enable_shadow", false);
    let shadow_radius = context.get_int("shadow_radius", 24).max(0) as usize;
    let corner_radius_vh = context.get_float("corner_radius_vh", 0.0).clamp(0.0, 10.0);
    let fit_inside = context.get_bool("fit_inside", false);

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::with_capacity(buffer.len());

    for (index, image) in buffer.into_iter().enumerate() {
        let fw = image.width;
        let fh = image.height;
        let (canvas_w, canvas_h, pad, resized) = if fit_inside {
            let long_edge = rw.max(rh);
            let units = (fw.max(fh) / long_edge).max(1);
            let (width, height) = (rw * units, rh * units);
            let pad = (f64::from(width.min(height)) * padding_vh / 100.0).round() as u32;
            let scale = (f64::from(width.saturating_sub(2 * pad).max(1)) / f64::from(fw))
                .min(f64::from(height.saturating_sub(2 * pad).max(1)) / f64::from(fh))
                .min(1.0);
            let resized = (scale < 1.0).then(|| image.resize(
                (f64::from(fw) * scale).round().max(1.0) as u32,
                (f64::from(fh) * scale).round().max(1.0) as u32,
            ));
            (width, height, pad, resized)
        } else {
            let pad = ((fw.max(fh) as f64) * padding_vh / 100.0).round() as u32;
            let (width, height) = compute_canvas_fit_size(fw, fh, pad, rw, rh);
            (width, height, pad, None)
        };
        let image = resized.as_ref().unwrap_or(&image);
        let (fw, fh) = (image.width, image.height);

        let mut canvas = match backdrop.as_str() {
            "blur" => {
                let source = original.get(index).or(original.first()).map(Arc::as_ref).unwrap_or(image);
                let scale_w = canvas_w as f64 / source.width.max(1) as f64;
                let scale_h = canvas_h as f64 / source.height.max(1) as f64;
                let cover_scale = scale_w.max(scale_h);
                let scaled_w = ((source.width as f64) * cover_scale).ceil().max(canvas_w as f64) as u32;
                let scaled_h = ((source.height as f64) * cover_scale).ceil().max(canvas_h as f64) as u32;
                let scaled = source.resize_bilinear(scaled_w, scaled_h);
                let crop_x = ((scaled_w - canvas_w) / 2) as i64;
                let crop_y = ((scaled_h - canvas_h) / 2) as i64;
                let cropped = scaled.crop_padded(
                    crop_x,
                    crop_y,
                    crop_x + canvas_w as i64,
                    crop_y + canvas_h as i64,
                );
                let mut blurred = cropped.gaussian_blur(blur_radius as f32);
                // Slight subtle dim (8% dark scrim) so foreground pops cleanly.
                let scrim = Img::new(canvas_w, canvas_h, [0, 0, 0, 22]);
                blurred.paste_masked(&scrim, 0, 0);
                blurred
            }
            "adaptive" => {
                let bg = if has_explicit_color {
                    explicit_color
                } else {
                    let p = crate::engine::palette::extract_palette(&image);
                    crate::engine::color::parse_color_str(&p.adaptive_bg)
                        .unwrap_or([246, 246, 244, 255])
                };
                Img::new(canvas_w, canvas_h, bg)
            }
            _ => Img::new(canvas_w, canvas_h, explicit_color),
        };

        let fg: Img = if corner_radius_vh > 0.0 {
            let mut copy = image.clone();
            let radius = (fh as f32) * (corner_radius_vh as f32) / 100.0;
            apply_rounded_corners(&mut copy, radius);
            copy
        } else {
            image.clone()
        };

        let paste_x = ((canvas_w.saturating_sub(fw)) / 2) as i64;
        let paste_y = match anchor.as_str() {
            "top" => pad.min(canvas_h.saturating_sub(fh)) as i64,
            "bottom" => canvas_h.saturating_sub(fh).saturating_sub(pad) as i64,
            _ => ((canvas_h.saturating_sub(fh)) / 2) as i64,
        };

        if enable_shadow && shadow_radius > 0 {
            let shadow_pad = shadow_radius * 2;
            let sw = fw as usize + shadow_pad * 2;
            let sh = fh as usize + shadow_pad * 2;
            let mut alpha_plane = vec![0u8; sw * sh];
            let src_stride = (fw as usize) * 4;
            alpha_plane[shadow_pad * sw..(shadow_pad + fh as usize) * sw]
                .par_chunks_exact_mut(sw)
                .enumerate()
                .for_each(|(y, dst_row)| {
                    let src_row = &fg.data[y * src_stride..(y + 1) * src_stride];
                    for (dst_a, src_px) in dst_row[shadow_pad..shadow_pad + fw as usize]
                        .iter_mut()
                        .zip(src_row.chunks_exact(4))
                    {
                        *dst_a = src_px[3];
                    }
                });
            let blurred_alpha =
                blur_alpha_plane(&alpha_plane, sw as u32, sh as u32, shadow_radius as f32);
            let mut shadow_img = Img::new(sw as u32, sh as u32, [0, 0, 0, 0]);
            shadow_img
                .data
                .par_chunks_exact_mut(4)
                .zip(blurred_alpha.par_iter())
                .for_each(|(px, &a)| {
                    let out_a = ((a as u32 * 95) / 255) as u8;
                    px[0] = 0;
                    px[1] = 0;
                    px[2] = 0;
                    px[3] = out_a;
                });
            canvas.paste_masked(
                &shadow_img,
                paste_x - shadow_pad as i64,
                paste_y - shadow_pad as i64 + (shadow_radius as i64 / 3),
            );
        }

        if corner_radius_vh > 0.0 {
            canvas.paste_masked(&fg, paste_x, paste_y);
        } else {
            canvas.paste(&fg, paste_x, paste_y);
        }

        result.push(Arc::new(canvas));
    }

    context.update_buffer(result);
    Ok(())
}

/// Renders a trimmed, height-scaled text image using the bundled font loader.
fn render_fitted_text(
    text: &str,
    font_path: Option<&str>,
    target_height: u32,
    color: [u8; 4],
    resources: &Resources,
) -> Result<Option<Img>, String> {
    let trimmed_text = text.trim();
    if trimmed_text.is_empty() || target_height == 0 {
        return Ok(None);
    }
    let font = crate::engine::fonts::load_font(font_path, &resources.fonts_dir)?;
    Ok(render_trimmed_text(trimmed_text, &font, target_height, color))
}

pub(crate) fn render_trimmed_text(
    text: &str,
    font: &crate::engine::fonts::LoadedFont,
    target_height: u32,
    color: [u8; 4],
) -> Option<Img> {
    let raw = crate::engine::fonts::render_text(text, font, color);
    let bbox = raw.foreground_bbox(10.0, true, true, true, true);
    let cropped = raw.crop(bbox.0, bbox.1, bbox.2, bbox.3);
    if cropped.width == 0 || cropped.height == 0 {
        return None;
    }
    let factor = target_height as f64 / cropped.height as f64;
    let new_w = ((cropped.width as f64) * factor).round().max(1.0) as u32;
    Some(cropped.resize(new_w, target_height))
}

fn render_composite_text(
    context: &PipelineContext,
    key: &str,
    text: &str,
    default_font: &str,
    default_height: u32,
    default_color: [u8; 4],
    resources: &Resources,
) -> Result<Option<Img>, String> {
    let font = context.get_str(&format!("{key}_font"));
    let size = context.get_float(&format!("{key}_size"), 100.0).clamp(25.0, 300.0);
    let color = context.get_color(&format!("{key}_color"), default_color)?;
    render_fitted_text(
        text,
        font.as_deref().or(Some(default_font)),
        (default_height as f64 * size / 100.0).round() as u32,
        color,
        resources,
    )
}

/// Adds an editorial caption area to the left of the uncropped photo.
pub fn magazine_sidebar(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let width_percent = context.get_float("sidebar_width", 32.0).clamp(15.0, 55.0);
    let paper = context.get_color("sidebar_color", [247, 242, 233, 255])?;
    let buffer = context.get_buffer()?;
    let mut result = Vec::with_capacity(buffer.len());
    for photo in buffer {
        let width = (f64::from(photo.width) * width_percent / 100.0).round().max(1.0) as u32;
        let canvas_width = photo.width.checked_add(width).ok_or("边栏画布过宽")?;
        let mut canvas = Img::new(canvas_width, photo.height, paper);
        canvas.paste_masked(&photo, i64::from(width), 0);
        let pad = (width / 9).max(1);
        let inner_width = width.saturating_sub(2 * pad).max(1);
        let mut y = photo.height / 5;
        let bottom = photo.height.saturating_sub(photo.height / 10);
        let title = context.get_str("title").unwrap_or_default();
        let subtitle = context.get_str("subtitle").unwrap_or_default();
        let subtitle_reserve = if subtitle.trim().is_empty() { 0 } else { photo.height / 6 };
        for (key, text, text_bottom, default_font, height_percent, default_color) in [
            ("title", &title, bottom - subtitle_reserve, "AlibabaPuHuiTi-2-85-Bold.otf", 4.2, [35, 31, 28, 255]),
            ("subtitle", &subtitle, bottom, "AlibabaPuHuiTi-2-45-Light.otf", 2.15, [105, 90, 75, 255]),
        ] {
            if text.trim().is_empty() || y >= text_bottom {
                continue;
            }
            let font = context.get_str(&format!("{key}_font"));
            let font = crate::engine::fonts::load_font(
                font.as_deref().or(Some(default_font)),
                &resources.fonts_dir,
            )?;
            let size = context.get_float(&format!("{key}_size"), 100.0).clamp(25.0, 300.0);
            let color = context.get_color(&format!("{key}_color"), default_color)?;
            let height = (f64::from(photo.height) * height_percent * size / 10_000.0)
                .round().max(1.0) as u32;
            let line_step = height + (height / 2).max(1);
            let max_lines = ((text_bottom - y + line_step - height) / line_step) as usize;
            if max_lines == 0 {
                continue;
            }
            let single_word = (!text.trim().contains(char::is_whitespace) && text.chars().count() <= 24)
                .then(|| render_trimmed_text(text.trim(), &font, height, color))
                .flatten()
                .filter(|line| line.width <= inner_width + inner_width / 4);
            let wrapped = if single_word.is_some() {
                Vec::new()
            } else {
                crate::engine::fonts::wrap_caption(text, &font, inner_width, height, max_lines)
            };
            let rendered_lines = single_word.into_iter().chain(
                wrapped.iter().filter_map(|line| render_trimmed_text(line, &font, height, color)),
            );
            for rendered in rendered_lines {
                let fitted = (rendered.width > inner_width).then(|| {
                    let scaled_height = (u64::from(height) * u64::from(inner_width)
                        / u64::from(rendered.width)).max(1) as u32;
                    rendered.resize(inner_width, scaled_height)
                });
                canvas.paste_masked(fitted.as_ref().unwrap_or(&rendered), i64::from(pad), i64::from(y));
                y += line_step;
            }
            y += photo.height / 40;
        }
        result.push(Arc::new(canvas));
    }
    context.update_buffer(result);
    Ok(())
}

/// Signed distance to a rounded box `[0, w] x [0, h]` with corner radius `r`.
fn film_rounded_box_sdf(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = w * 0.5;
    let cy = h * 0.5;
    let r = r.min(cx).min(cy);
    let qx = (x - cx).abs() - (cx - r);
    let qy = (y - cy).abs() - (cy - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - r
}

/// Draws an anti-aliased filled rounded rectangle into `canvas` at `(ox, oy)`.
fn draw_rounded_rect(
    canvas: &mut Img,
    ox: u32,
    oy: u32,
    rw: u32,
    rh: u32,
    radius: f32,
    color: [u8; 4],
) {
    let w = rw as f32;
    let h = rh as f32;
    for ly in 0..rh {
        let dy = oy + ly;
        if dy >= canvas.height {
            break;
        }
        for lx in 0..rw {
            let dx = ox + lx;
            if dx >= canvas.width {
                break;
            }
            let sdf = film_rounded_box_sdf(lx as f32 + 0.5, ly as f32 + 0.5, w, h, radius);
            if sdf > 0.5 {
                continue;
            }
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov >= 0.999 && color[3] == 255 {
                canvas.set_pixel(dx, dy, color);
            } else {
                let sa = (color[3] as f32 / 255.0) * cov;
                let dst = canvas.pixel(dx, dy);
                let out = [
                    ((color[0] as f32) * sa + (dst[0] as f32) * (1.0 - sa)).round().clamp(0.0, 255.0) as u8,
                    ((color[1] as f32) * sa + (dst[1] as f32) * (1.0 - sa)).round().clamp(0.0, 255.0) as u8,
                    ((color[2] as f32) * sa + (dst[2] as f32) * (1.0 - sa)).round().clamp(0.0, 255.0) as u8,
                    255,
                ];
                canvas.set_pixel(dx, dy, out);
            }
        }
    }
}

/// `film_frame` — wraps the photo in an authentic 135 35mm film negative strip
/// with top/bottom rounded sprocket holes and warm amber rebate edge markings.
pub fn film_frame(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let film_color = context.get_color("film_color", [18, 18, 17, 255])?;
    let hole_color = context.get_color("hole_color", [244, 243, 238, 255])?;
    let text_color = context.get_color("text_color", [232, 168, 72, 245])?;
    let top_left = context.get_str("top_left").unwrap_or_default();
    let top_right = context.get_str("top_right").unwrap_or_default();
    let bottom_left = context.get_str("bottom_left").unwrap_or_default();
    let bottom_right = context.get_str("bottom_right").unwrap_or_default();
    let strip_ratio = context.get_float("strip_ratio", 0.125).clamp(0.06, 0.25);
    let side_ratio = context.get_float("side_padding_ratio", 0.028).clamp(0.01, 0.12);

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::with_capacity(buffer.len());

    for image in buffer {
        let fw = image.width;
        let fh = image.height;
        let base_dim = fh.min(fw) as f64;
        let strip_h = (base_dim * strip_ratio).round().max(32.0) as u32;
        let side_w = (base_dim * side_ratio).round().max(8.0) as u32;

        let canvas_w = fw + side_w * 2;
        let canvas_h = fh + strip_h * 2;
        let mut canvas = Img::new(canvas_w, canvas_h, film_color);

        // Paste the photo cleanly in the center of the film strip.
        canvas.paste(&image, side_w as i64, strip_h as i64);

        // Subtle inner rebate hairline around the photo window.
        let rebate = [36, 36, 34, 255];
        let line_t = (base_dim * 0.002).round().max(1.0) as u32;
        for t in 0..line_t {
            let ty = strip_h.saturating_sub(1 + t);
            let by = (strip_h + fh + t).min(canvas_h - 1);
            for x in side_w.saturating_sub(line_t)..(side_w + fw + line_t).min(canvas_w) {
                canvas.set_pixel(x, ty, rebate);
                canvas.set_pixel(x, by, rebate);
            }
        }

        // Draw evenly spaced 135 sprocket holes on top and bottom strips.
        let hole_h = ((strip_h as f64) * 0.44).round().max(10.0) as u32;
        let hole_w = ((hole_h as f64) * 0.72).round().max(8.0) as u32;
        let pitch = ((hole_w as f64) * 2.05).round().max((hole_w + 6) as f64) as u32;
        let hole_r = (hole_w as f32) * 0.22;

        let top_hole_y = ((strip_h as f64) * 0.16).round() as u32;
        let bot_hole_y = canvas_h
            .saturating_sub(top_hole_y)
            .saturating_sub(hole_h);

        let count = (canvas_w / pitch).max(1);
        let total_span = (count - 1) * pitch + hole_w;
        let start_x = canvas_w.saturating_sub(total_span) / 2;

        for i in 0..if context.get_bool("show_sprockets", true) { count } else { 0 } {
            let hx = start_x + i * pitch;
            draw_rounded_rect(&mut canvas, hx, top_hole_y, hole_w, hole_h, hole_r, hole_color);
            draw_rounded_rect(&mut canvas, hx, bot_hole_y, hole_w, hole_h, hole_r, hole_color);
        }

        // Render film-edge rebate typography in the narrow band between sprockets and photo.
        let text_h = ((strip_h as f64) * 0.19).round().max(8.0) as u32;
        let top_text_y = (top_hole_y + hole_h) + (strip_h.saturating_sub(top_hole_y + hole_h).saturating_sub(text_h)) / 2;
        let bot_band_top = strip_h + fh;
        let bot_text_y = bot_band_top + (bot_hole_y.saturating_sub(bot_band_top).saturating_sub(text_h)) / 2;
        let inset_x = side_w + (fw as f64 * 0.015).round() as u32;

        if let Some(img) = render_composite_text(
            context,
            "top_left",
            &top_left,
            "AlibabaPuHuiTi-2-85-Bold.otf",
            text_h,
            text_color,
            resources,
        )? {
            canvas.paste_masked(&img, inset_x as i64, top_text_y as i64);
        }
        if let Some(img) = render_composite_text(
            context,
            "top_right",
            &top_right,
            "AlibabaPuHuiTi-2-85-Bold.otf",
            text_h,
            text_color,
            resources,
        )? {
            let rx = canvas_w.saturating_sub(inset_x).saturating_sub(img.width);
            canvas.paste_masked(&img, rx as i64, top_text_y as i64);
        }
        if let Some(img) = render_composite_text(
            context,
            "bottom_left",
            &bottom_left,
            "AlibabaPuHuiTi-2-85-Bold.otf",
            text_h,
            text_color,
            resources,
        )? {
            canvas.paste_masked(&img, inset_x as i64, bot_text_y as i64);
        }
        if let Some(img) = render_composite_text(
            context,
            "bottom_right",
            &bottom_right,
            "AlibabaPuHuiTi-2-85-Bold.otf",
            text_h,
            text_color,
            resources,
        )? {
            let rx = canvas_w.saturating_sub(inset_x).saturating_sub(img.width);
            canvas.paste_masked(&img, rx as i64, bot_text_y as i64);
        }

        result.push(Arc::new(canvas));
    }

    context.update_buffer(result);
    Ok(())
}

/// `glass_card` — overlays a modern frosted-glass / liquid-glass floating EXIF
/// card at the bottom of a full-bleed photo (local Gaussian blur + translucent
/// tint + deterministic micro-grain + luminous specular border + crisp EXIF).
pub fn glass_card(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let title = context.get_str("title").unwrap_or_default();
    let subtitle = context.get_str("subtitle").unwrap_or_default();
    let right_top = context.get_str("right_top").unwrap_or_default();
    let right_bottom = context.get_str("right_bottom").unwrap_or_default();
    let blur_radius = context.get_float("blur_radius", 34.0).clamp(4.0, 120.0) as f32;
    let tint = context.get_color("tint_color", [18, 20, 26, 118])?;
    let border_col = context.get_color("border_color", [255, 255, 255, 96])?;
    let text_col = context.get_color("text_color", [255, 255, 255, 248])?;
    let muted_col = context.get_color("muted_color", [228, 232, 240, 198])?;
    let margin_vh = context.get_float("margin_vh", 3.6).clamp(1.0, 12.0);
    let card_h_vh = context.get_float("card_height_vh", 10.5).clamp(6.0, 22.0);
    let corner_vh = context.get_float("corner_radius_vh", 2.2).clamp(0.4, 8.0);

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::with_capacity(buffer.len());

    for image in buffer {
        let mut out = (*image).clone();
        let fw = out.width;
        let fh = out.height;
        let base_dim = fh.min(fw) as f64;

        let margin = (base_dim * margin_vh / 100.0).round().max(12.0) as u32;
        let card_h = (base_dim * card_h_vh / 100.0).round().max(48.0) as u32;
        let card_w = fw.saturating_sub(margin * 2).max(120);
        let card_x = (fw.saturating_sub(card_w)) / 2;
        let card_y = fh.saturating_sub(margin).saturating_sub(card_h);
        let corner_r = ((base_dim * corner_vh / 100.0) as f32).min(card_h as f32 * 0.48);

        // 1. Sample ONLY the local region behind the card (+ blur margin) and blur it.
        let blur_pad = (blur_radius.ceil() as u32 * 2).min(96);
        let rx0 = card_x.saturating_sub(blur_pad);
        let ry0 = card_y.saturating_sub(blur_pad);
        let rx1 = (card_x + card_w + blur_pad).min(fw);
        let ry1 = (card_y + card_h + blur_pad).min(fh);
        let region = out.crop(rx0 as i64, ry0 as i64, rx1 as i64, ry1 as i64);
        let blurred_region = region.gaussian_blur(blur_radius);
        let local_x = card_x - rx0;
        let local_y = card_y - ry0;
        let mut glass = blurred_region.crop(
            local_x as i64,
            local_y as i64,
            (local_x + card_w) as i64,
            (local_y + card_h) as i64,
        );

        // 2. Apply translucent frosted tint, deterministic micro-grain, rounded mask, and luminous rim.
        let tint_a = context.get("tint_opacity")
            .and_then(|value| value.as_f64())
            .map(|value| value.clamp(0.0, 100.0) as f32 / 100.0)
            .unwrap_or(tint[3] as f32 / 255.0);
        let border_a = border_col[3] as f32 / 255.0;
        let rim_w = (base_dim * 0.0022).clamp(1.2, 3.0) as f32;
        let gw = card_w as f32;
        let gh = card_h as f32;

        glass
            .data
            .par_chunks_exact_mut((card_w as usize) * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let py = y as f32 + 0.5;
                for (x, px) in row.chunks_exact_mut(4).enumerate() {
                    let sdf = film_rounded_box_sdf(x as f32 + 0.5, py, gw, gh, corner_r);
                    if sdf > 0.5 {
                        px[3] = 0;
                        continue;
                    }
                    let cov = (0.5 - sdf).clamp(0.0, 1.0);
                    // Deterministic subtle frosted grain (±3 luma).
                    let hash = ((x as u32).wrapping_mul(374761393)
                        ^ (y as u32).wrapping_mul(668265263))
                        .wrapping_mul(1274126177);
                    let grain = ((hash >> 24) as i32 % 7) - 3;

                    let mut r = (px[0] as f32) * (1.0 - tint_a) + (tint[0] as f32) * tint_a + grain as f32;
                    let mut g = (px[1] as f32) * (1.0 - tint_a) + (tint[1] as f32) * tint_a + grain as f32;
                    let mut b = (px[2] as f32) * (1.0 - tint_a) + (tint[2] as f32) * tint_a + grain as f32;

                    // Luminous specular top/outer rim highlight.
                    if sdf > -rim_w {
                        let rim_factor = if py < gh * 0.5 { border_a } else { border_a * 0.55 };
                        r = r * (1.0 - rim_factor) + (border_col[0] as f32) * rim_factor;
                        g = g * (1.0 - rim_factor) + (border_col[1] as f32) * rim_factor;
                        b = b * (1.0 - rim_factor) + (border_col[2] as f32) * rim_factor;
                    }

                    px[0] = r.round().clamp(0.0, 255.0) as u8;
                    px[1] = g.round().clamp(0.0, 255.0) as u8;
                    px[2] = b.round().clamp(0.0, 255.0) as u8;
                    px[3] = (cov * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            });

        // 3. Soft elevation shadow underneath the glass pill.
        let shadow_r = (base_dim * 0.014).round().clamp(6.0, 32.0) as usize;
        let spad = shadow_r * 2;
        let sw = card_w as usize + spad * 2;
        let sh = card_h as usize + spad * 2;
        let mut alpha_plane = vec![0u8; sw * sh];
        for y in 0..card_h as usize {
            let src_row = &glass.data[y * (card_w as usize) * 4..(y + 1) * (card_w as usize) * 4];
            let dst_row = &mut alpha_plane[(y + spad) * sw + spad..(y + spad) * sw + spad + card_w as usize];
            for (d, s) in dst_row.iter_mut().zip(src_row.chunks_exact(4)) {
                *d = s[3];
            }
        }
        let blurred_alpha = blur_alpha_plane(&alpha_plane, sw as u32, sh as u32, shadow_r as f32);
        let mut shadow_img = Img::new(sw as u32, sh as u32, [0, 0, 0, 0]);
        shadow_img
            .data
            .par_chunks_exact_mut(4)
            .zip(blurred_alpha.par_iter())
            .for_each(|(px, &a)| {
                px[3] = ((a as u32 * 85) / 255) as u8;
            });
        out.paste_masked(
            &shadow_img,
            card_x as i64 - spad as i64,
            card_y as i64 - spad as i64 + (shadow_r as i64 / 3),
        );

        // 4. Composite frosted glass card onto photo.
        out.paste_masked(&glass, card_x as i64, card_y as i64);

        // 5. Render crisp two-column typography inside the glass card.
        let pad_x = ((card_h as f64) * 0.36).round().max(14.0) as u32;
        let top_h = ((card_h as f64) * 0.25).round().max(11.0) as u32;
        let bot_h = ((card_h as f64) * 0.19).round().max(9.0) as u32;
        let line_gap = ((card_h as f64) * 0.14).round().max(4.0) as u32;
        let block_h = top_h + line_gap + bot_h;
        let top_y = card_y + (card_h.saturating_sub(block_h)) / 2;
        let bot_y = top_y + top_h + line_gap;

        if let Some(img) = render_composite_text(
            context,
            "title",
            &title,
            "AlibabaPuHuiTi-2-85-Bold.otf",
            top_h,
            text_col,
            resources,
        )? {
            out.paste_masked(&img, (card_x + pad_x) as i64, top_y as i64);
        }
        if let Some(img) = render_composite_text(
            context,
            "subtitle",
            &subtitle,
            "AlibabaPuHuiTi-2-45-Light.otf",
            bot_h,
            muted_col,
            resources,
        )? {
            out.paste_masked(&img, (card_x + pad_x) as i64, bot_y as i64);
        }
        if let Some(img) = render_composite_text(
            context,
            "right_top",
            &right_top,
            "AlibabaPuHuiTi-2-85-Bold.otf",
            top_h,
            text_col,
            resources,
        )? {
            let rx = (card_x + card_w).saturating_sub(pad_x).saturating_sub(img.width);
            out.paste_masked(&img, rx as i64, top_y as i64);
        }
        if let Some(img) = render_composite_text(
            context,
            "right_bottom",
            &right_bottom,
            "AlibabaPuHuiTi-2-45-Light.otf",
            bot_h,
            muted_col,
            resources,
        )? {
            let rx = (card_x + card_w).saturating_sub(pad_x).saturating_sub(img.width);
            out.paste_masked(&img, rx as i64, bot_y as i64);
        }

        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

/// `signature` — stamps a transparent PNG signature onto the photo.
///
/// The signature is *independent* of the visual template: it is always the
/// last node of the pipeline, therefore it ends up on top of the watermark
/// block. A missing or broken signature never breaks the render — the photo
/// is simply exported without it.
///
/// The node carries either the complete spec (nested under `signature`) or
/// the flattened placement options next to the `signature_id`.
pub fn signature(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let buffer = context.get_buffer()?;
    if buffer.is_empty() {
        return Ok(());
    }

    // The inline object carries the placement options; the node itself is the
    // fallback for a flattened configuration.
    let inline = context
        .get("signature")
        .and_then(|value| value.as_object().cloned());

    let mut spec = match &inline {
        Some(object) => crate::engine::signature::SignatureSpec::from_json(&Json::Object(
            object.clone(),
        )),
        None => crate::engine::signature::SignatureSpec::from_json(&Json::Object(
            context.config().clone(),
        )),
    };

    if spec.id.trim().is_empty() {
        // No signature was selected — nothing to do.
        return Ok(());
    }

    // The stored signature provides the defaults; the node overrides every
    // field it actually carries.
    let stored = crate::engine::signature::read_sidecar(&resources.signatures_dir, spec.id.trim());
    if spec.name.trim().is_empty() {
        spec.name = stored.name;
    }
    if spec.png.trim().is_empty() {
        spec.png = stored.png;
    }
    // A node that only carries the identifier inherits the stored placement.
    if !carries_placement(&inline) {
        spec.anchor = stored.anchor;
        spec.size_mode = stored.size_mode;
        spec.width = stored.width;
        spec.opacity = stored.opacity;
        spec.margin_x = stored.margin_x;
        spec.margin_y = stored.margin_y;
        spec.offset_x = stored.offset_x;
        spec.offset_y = stored.offset_y;
    }

    // The placement options of the node override the stored ones — but only
    // when the node actually carries them.
    match &inline {
        Some(object) => crate::engine::signature::merge_inline(&mut spec, object),
        None => {
            let config = context.config().clone();
            crate::engine::signature::merge_inline(&mut spec, &config);
        }
    }

    let png_path = match crate::engine::signature::resolve_png(&spec, &resources.signatures_dir) {
        Ok(path) => path,
        Err(err) => {
            // A missing signature must not break the whole render — the photo
            // is exported without it.
            log::warn!("跳过签名: {err}");
            return Ok(());
        }
    };
    let png = match crate::engine::signature::load_signature_png(&png_path) {
        Ok(png) => png,
        Err(err) => {
            log::warn!("跳过签名: 无法读取 {}: {err}", png_path.display());
            return Ok(());
        }
    };
    if png.width == 0 || png.height == 0 {
        log::warn!("跳过签名: 图片为空 {}", png_path.display());
        return Ok(());
    }

    let mut result: Buffer = Vec::with_capacity(buffer.len());
    for image in buffer {
        let (x, y, width, height) = crate::engine::signature::signature_rect(&spec, &image, &png);
        if width == 0 || height == 0 {
            result.push(image);
            continue;
        }
        let scaled = if png.width == width && png.height == height {
            (*png).clone()
        } else {
            png.resize(width, height)
        };
        let faded = crate::engine::signature::with_opacity(&scaled, spec.opacity);

        let mut canvas = (*image).clone();
        canvas.paste_masked(&faded, x, y);
        result.push(Arc::new(canvas));
    }

    context.update_buffer(result);
    Ok(())
}

/// `true` when the node carries at least one placement option.
///
/// A node that only carries the identifier inherits the stored placement of
/// the signature.
fn carries_placement(inline: &Option<serde_json::Map<String, Json>>) -> bool {
    inline
        .as_ref()
        .map(|object| {
            object.keys().any(|key| {
                matches!(
                    key.as_str(),
                    "anchor"
                        | "size_mode"
                        | "size"
                        | "width"
                        | "opacity"
                        | "margin_x"
                        | "margin_y"
                        | "offset_x"
                        | "offset_y"
                )
            })
        })
        .unwrap_or(false)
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

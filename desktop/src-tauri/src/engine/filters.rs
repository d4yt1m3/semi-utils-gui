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

// ===========================================================================
// `camera_body` — the camera body / screen composite
// ===========================================================================
//
// The body images and the screen coordinates are bundled in
// `resources/camera_bodies` (see README for asset provenance).
// Each PNG depicts the back of a camera on a transparent background.
// The screen is punched out of the body
// and the photo is pasted underneath, so that it shows through the window.

/// One entry of `resources/camera_bodies/catalog.json`.
#[derive(Debug, Clone)]
pub struct CameraBodyProfile {
    /// The identifier used by the `body` parameter (`nikon_z9`).
    pub slug: String,
    /// The brand of the camera (`Nikon`).
    pub brand: String,
    /// The name shown to the user (`Nikon Z 9`).
    pub model: String,
    /// The file name of the PNG (relative to the catalogue directory).
    pub image: String,
    /// The width of the PNG.
    pub width: u32,
    /// The height of the PNG.
    pub height: u32,
    /// The four corners of the screen: top left, top right, bottom right and
    /// bottom left (in PNG pixels).
    pub quad: [(f64, f64); 4],
    /// The corner radius of the screen in PNG pixels.
    pub screen_radius: f64,
    /// The crop factor of the photo (1.0 keeps the framing of the screen).
    pub crop_factor: f64,
    /// The largest allowed `body_scale`.
    pub max_body_scale: f64,
    /// The `Make` patterns of the EXIF auto match.
    pub make_patterns: Vec<String>,
    /// The `Model` patterns of the EXIF auto match.
    pub model_patterns: Vec<String>,
}

impl CameraBodyProfile {
    /// Reads a profile out of one catalogue entry.
    fn from_json(value: &Json) -> Option<CameraBodyProfile> {
        let object = value.as_object()?;
        let quad_items = object.get("screen_quad")?.as_array()?;
        if quad_items.len() != 4 {
            return None;
        }
        let mut quad = [(0.0, 0.0); 4];
        for (index, item) in quad_items.iter().enumerate() {
            let pair = item.as_array()?;
            quad[index] = (
                pair.first()?.as_f64()?,
                pair.get(1)?.as_f64()?,
            );
        }
        let patterns = |key: &str| -> Vec<String> {
            object
                .get("exif")
                .and_then(|exif| exif.get(key))
                .and_then(|list| list.as_array())
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_str())
                        .map(|text| text.to_string())
                        .collect()
                })
                .unwrap_or_default()
        };
        let number = |key: &str, default: f64| -> f64 {
            object.get(key).and_then(|item| item.as_f64()).unwrap_or(default)
        };
        Some(CameraBodyProfile {
            slug: object.get("slug")?.as_str()?.to_string(),
            brand: object
                .get("brand")
                .and_then(|item| item.as_str())
                .unwrap_or_default()
                .to_string(),
            model: object
                .get("model")
                .and_then(|item| item.as_str())
                .unwrap_or_default()
                .to_string(),
            image: object.get("image")?.as_str()?.to_string(),
            width: number("width", 0.0) as u32,
            height: number("height", 0.0) as u32,
            quad,
            screen_radius: number("screen_radius", 0.0),
            crop_factor: number("crop_factor", 1.0),
            max_body_scale: number("max_body_scale", 1.0),
            make_patterns: patterns("make_patterns"),
            model_patterns: patterns("model_patterns"),
        })
    }

    /// The bounding box of the screen in PNG pixels: `(left, top, width, height)`.
    fn screen_rect(&self) -> (f64, f64, f64, f64) {
        let left = self.quad.iter().map(|corner| corner.0).fold(f64::INFINITY, f64::min);
        let top = self.quad.iter().map(|corner| corner.1).fold(f64::INFINITY, f64::min);
        let right = self
            .quad
            .iter()
            .map(|corner| corner.0)
            .fold(f64::NEG_INFINITY, f64::max);
        let bottom = self
            .quad
            .iter()
            .map(|corner| corner.1)
            .fold(f64::NEG_INFINITY, f64::max);
        (left, top, (right - left).max(0.0), (bottom - top).max(0.0))
    }
}

/// The folders that may contain the bundled `camera_bodies` resource.
///
/// In development the resources live next to `config/`; an installed build
/// places them next to the application (`camera_bodies/`).
pub fn camera_bodies_dir(resources: &Resources) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![resources.resource_dir.join("camera_bodies")];
    if let Some(parent) = resources.resource_dir.parent() {
        candidates.push(parent.join("camera_bodies"));
        candidates.push(
            parent
                .join("desktop")
                .join("src-tauri")
                .join("resources")
                .join("camera_bodies"),
        );
    }
    candidates.push(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("resources")
            .join("camera_bodies"),
    );
    candidates
        .into_iter()
        .find(|dir| dir.join("catalog.json").is_file())
}

/// The parsed catalogue, cached per directory (the pipeline runs this node
/// once per photo).
fn camera_catalog(dir: &std::path::Path) -> Result<Arc<Vec<CameraBodyProfile>>, String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<Vec<CameraBodyProfile>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok().and_then(|map| map.get(dir).cloned()) {
        return Ok(hit);
    }

    let path = dir.join("catalog.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|err| format!("无法读取机身清单 {}: {err}", path.display()))?;
    let parsed: Json = serde_json::from_str(&text)
        .map_err(|err| format!("机身清单不是合法的 JSON: {err}"))?;
    let items = parsed.as_array().ok_or("机身清单必须是数组")?;
    let profiles: Vec<CameraBodyProfile> = items
        .iter()
        .filter_map(CameraBodyProfile::from_json)
        .collect();
    if profiles.is_empty() {
        return Err(format!("机身清单为空: {}", path.display()));
    }

    let shared = Arc::new(profiles);
    if let Ok(mut map) = cache.lock() {
        map.insert(dir.to_path_buf(), Arc::clone(&shared));
    }
    Ok(shared)
}

/// The decoded body PNG, cached per file (a batch renders hundreds of photos
/// with the very same body).
fn camera_body_image(path: &std::path::Path) -> Result<Arc<Img>, String> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<Img>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(hit) = cache.lock().ok().and_then(|map| map.get(path).cloned()) {
        return Ok(hit);
    }
    let image = crate::engine::io::load_image(path)?;
    let shared = Arc::new(image);
    if let Ok(mut map) = cache.lock() {
        map.insert(path.to_path_buf(), Arc::clone(&shared));
    }
    Ok(shared)
}

/// Normalises an EXIF string (or a catalogue pattern) for the auto match.
///
/// The bundled patterns are the substring of the old regular expression
/// (`^NIKON Z 9$` → `NIKON Z 9`); underscores and repeated spaces are folded
/// so that `NIKON Z 6_2` and `NIKON Z6II` both compare equal to
/// `NIKON Z 6 2` / `NIKON Z6II`.
fn normalize_exif(text: &str) -> String {
    text.replace(['^', '$'], "")
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
}

/// `true` when the `Make` of the photo matches one of the patterns.
fn make_matches(profile: &CameraBodyProfile, make: &str) -> bool {
    if profile.make_patterns.is_empty() || make.trim().is_empty() {
        return true;
    }
    profile
        .make_patterns
        .iter()
        .any(|pattern| make.starts_with(&normalize_exif(pattern)))
}

/// Matches a photo (`Make` + `Model`) against the catalogue.
///
/// The catalogue only carries plain patterns (no regular expressions): a
/// pattern is the *prefix* of the EXIF string, therefore an exact match wins
/// over a prefix and the longest matching pattern wins among the prefixes
/// (`NIKON Z 6` must not swallow `NIKON Z 6_2`).
pub fn match_camera_body<'a>(
    profiles: &'a [CameraBodyProfile],
    make: &str,
    model: &str,
) -> Option<&'a CameraBodyProfile> {
    let make = normalize_exif(make);
    let model = normalize_exif(model);
    if model.is_empty() {
        return None;
    }

    best_model_match(profiles, &model, &make, true)
        .or_else(|| best_model_match(profiles, &model, &make, false))
        .or_else(|| {
            profiles
                .iter()
                .find(|profile| !make.is_empty() && normalize_exif(&profile.model) == model)
        })
}

/// The best catalogue entry for a normalised `Model` string.
fn best_model_match<'a>(
    profiles: &'a [CameraBodyProfile],
    model: &str,
    make: &str,
    require_make: bool,
) -> Option<&'a CameraBodyProfile> {
    let mut winner: Option<(&'a CameraBodyProfile, (u8, usize))> = None;
    for profile in profiles {
        if require_make && !make_matches(profile, make) {
            continue;
        }
        for pattern in &profile.model_patterns {
            let pattern = normalize_exif(pattern);
            if pattern.is_empty() {
                continue;
            }
            let score = if model == pattern {
                (2u8, pattern.len())
            } else if let Some(rest) = model.strip_prefix(&pattern) {
                // A prefix only matches on a word boundary: `NIKON Z 6` must
                // not swallow `NIKON Z 600`.
                let boundary = rest
                    .chars()
                    .next()
                    .map(|ch| !ch.is_alphanumeric())
                    .unwrap_or(true);
                if !boundary {
                    continue;
                }
                (1u8, pattern.len())
            } else {
                continue;
            };
            let better = match &winner {
                None => true,
                Some((_, current)) => score > *current,
            };
            if better {
                winner = Some((profile, score));
            }
        }
    }
    winner.map(|(profile, _)| profile)
}

/// Finds a body by its slug, its source slug or its model name.
fn find_camera_body<'a>(
    profiles: &'a [CameraBodyProfile],
    body: &str,
) -> Option<&'a CameraBodyProfile> {
    let wanted = normalize_exif(body);
    profiles.iter().find(|profile| {
        let slug = profile.slug.to_uppercase();
        let model = normalize_exif(&profile.model);
        slug == wanted || model == wanted || slug.replace('_', " ") == wanted
    })
}

/// Masks `image` with a rounded rectangle: everything outside the rectangle
/// becomes transparent (anti-aliased over one pixel).
fn mask_rounded_rect(
    image: &mut Img,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
    radius: f32,
    keep_inside: bool,
) {
    if width == 0 || height == 0 {
        return;
    }
    let w = width as f32;
    let h = height as f32;
    for local_y in 0..height {
        let y = top + local_y;
        if y >= image.height {
            break;
        }
        for local_x in 0..width {
            let x = left + local_x;
            if x >= image.width {
                break;
            }
            let coverage = if radius > 0.0 {
                let distance =
                    film_rounded_box_sdf(local_x as f32 + 0.5, local_y as f32 + 0.5, w, h, radius);
                (0.5 - distance).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let factor = if keep_inside { coverage } else { 1.0 - coverage };
            let index = (y as usize * image.width as usize + x as usize) * 4;
            image.data[index + 3] =
                ((image.data[index + 3] as f32) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// The source rectangle that `photo_fit: "cover"` crops out of a photo.
///
/// Returns `(left, top, width, height)` in **source** pixels: the largest
/// centred rectangle of the photo whose aspect ratio matches the screen
/// (`window_w` × `window_h`). A `crop_factor` above 1 tightens the crop (a zoom
/// in); values at or below 1 keep the whole photo available.
fn cover_crop(
    source_w: f64,
    source_h: f64,
    window_w: u32,
    window_h: u32,
    crop_factor: f64,
) -> (f64, f64, f64, f64) {
    let source_w = source_w.max(1.0);
    let source_h = source_h.max(1.0);
    let target_ratio = window_w.max(1) as f64 / window_h.max(1) as f64;
    let crop_scale = if crop_factor.is_finite() {
        crop_factor.max(0.01)
    } else {
        1.0
    };
    // The usable part of the photo: `crop_factor > 1` trims it down, values
    // below 1 cannot grow it past the photo itself.
    let usable_w = (source_w / crop_scale).clamp(1.0, source_w);
    let usable_h = (source_h / crop_scale).clamp(1.0, source_h);

    let (visible_w, visible_h) = if usable_w / usable_h > target_ratio {
        // The photo is wider than the screen: keep the full height.
        ((usable_h * target_ratio).min(source_w), usable_h)
    } else {
        // The photo is taller than the screen: keep the full width.
        (usable_w, (usable_w / target_ratio).min(source_h))
    };

    (
        (source_w - visible_w) / 2.0,
        (source_h - visible_h) / 2.0,
        visible_w,
        visible_h,
    )
}

/// `camera_body` — composites the photo into the screen of a camera body image.
///
/// | Parameter | Meaning |
/// |-----------|---------|
/// | `body` | The slug of the body (`nikon_z9`); empty reads the EXIF of the photo |
/// | `photo_fit` | `cover` (fill the screen) or `contain` (letterbox) |
/// | `background` | The paper colour of the card |
/// | `padding` | The margin around the body (% of the body width) |
/// | `body_scale` | The scale of the card (capped by the `max_body_scale` of the profile) |
/// | `screen_radius` | Overrides the corner radius of the screen (in PNG pixels) |
/// | `caption` | The caption under the body (Jinja is rendered by the template layer) |
/// | `compare` | Shows the original below for landscapes or on the right for portraits (on by default for portraits) |
/// | `aspect` | Pads the card to a poster ratio (`4:5`) |
pub fn camera_body(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let dir = camera_bodies_dir(resources).ok_or_else(|| {
        "找不到相机机身资源目录 (camera_bodies/catalog.json)".to_string()
    })?;
    let profiles = camera_catalog(&dir)?;

    let requested = context
        .get_str("body")
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty());

    let exif = context.get_exif();
    let exif_str = |key: &str| -> String {
        exif.get(key)
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string()
    };

    let profile = match requested {
        Some(body) => find_camera_body(&profiles, &body).ok_or_else(|| {
            format!("未知的相机机身: {body}（可用的机型见 camera_bodies/catalog.json）")
        })?,
        None => {
            let make = exif_str("Make");
            let model = {
                let camera = exif_str("CameraModelName");
                if camera.trim().is_empty() {
                    exif_str("Model")
                } else {
                    camera
                }
            };
            match_camera_body(&profiles, &make, &model).ok_or_else(|| {
                let shown = if model.trim().is_empty() {
                    "照片没有相机机型 EXIF".to_string()
                } else {
                    format!("照片的机型是 {model}")
                };
                format!("未识别到机型（{shown}），请在「调整」中选择相机机身")
            })?
        }
    };

    let background = context.get_color("background", [0xF4, 0xF2, 0xED, 255])?;
    let letterbox = context.get_color("letterbox", [0x00, 0x00, 0x00, 255])?;
    let photo_fit = context
        .get_str("photo_fit")
        .unwrap_or_else(|| "cover".to_string())
        .to_ascii_lowercase();
    let padding = context.get_float("padding", 8.0).clamp(0.0, 40.0);
    let scale = {
        let max_scale = profile.max_body_scale.max(1.0);
        context
            .get_float("body_scale", 1.0)
            .clamp(0.2, max_scale.min(4.0))
    };
    let radius = context
        .get("screen_radius")
        .and_then(|value| value.as_f64().or_else(|| value.as_str()?.trim().parse::<f64>().ok()))
        .unwrap_or(profile.screen_radius)
        .max(0.0);
    let caption = context.get_str("caption").unwrap_or_default();
    let caption = caption
        .replace("{model}", &profile.model)
        .replace("{brand}", &profile.brand)
        .trim()
        .to_string();
    let aspect = context.get_str("aspect").unwrap_or_default();

    let body_path = dir.join(&profile.image);
    let body_source = camera_body_image(&body_path)?;

    let body_width = ((profile.width as f64) * scale).round().max(1.0) as u32;
    let body_height = ((profile.height as f64) * scale).round().max(1.0) as u32;
    let body_image = if body_source.width == body_width && body_source.height == body_height {
        (*body_source).clone()
    } else {
        body_source.resize(body_width, body_height)
    };

    let margin = ((body_width as f64) * padding / 100.0).round().max(0.0) as u32;
    // The caption sits in the bottom margin of the card; a long caption grows
    // the margin instead of overlapping the camera.
    let caption_height = if caption.is_empty() {
        0
    } else {
        (context.get_float("caption_height", 2.6).clamp(1.0, 12.0)
            * (body_height as f64)
            / 100.0)
            .round()
            .max(8.0) as u32
    };
    let bottom_margin = if caption.is_empty() {
        margin
    } else {
        margin.max(caption_height + (caption_height / 2).max(4))
    };

    let (quad_left, quad_top, quad_width, quad_height) = profile.screen_rect();
    let left = (quad_left * scale).round() as u32;
    let top = (quad_top * scale).round() as u32;
    let width = (quad_width * scale).round().max(1.0) as u32;
    let height = (quad_height * scale).round().max(1.0) as u32;
    let screen_radius = (radius * scale) as f32;
    let bleed = 2u32;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::with_capacity(buffer.len());

    for photo in buffer {
        let portrait = photo.height > photo.width;
        // Rotate only the camera. Map the screen rectangle with the same
        // counterclockwise turn before fitting the upright photo.
        let (mut body_layer, x, y, screen_w, screen_h) = if portrait {
            let rotated = Img::from_rgba8(image::imageops::rotate270(&body_image.to_rgba8()));
            (rotated, top, body_width.saturating_sub(left + width), height, width)
        } else {
            (body_image.clone(), left, top, width, height)
        };
        let screen_x = margin + x;
        let screen_y = margin + y;
        // Bleed under the bezel to avoid seams.
        let window_w = screen_w + bleed * 2;
        let window_h = screen_h + bleed * 2;
        let card_width = body_layer.width + margin * 2;
        let card_height = body_layer.height + margin + bottom_margin;
        let mut canvas = Img::new(card_width, card_height, background);

        // 1. The window: the photo, fitted into the screen of the camera.
        let mut window = Img::new(window_w, window_h, letterbox);
        let crop = profile.crop_factor.max(0.01);
        let source_w = photo.width.max(1) as f64;
        let source_h = photo.height.max(1) as f64;

        if photo_fit == "contain" {
            // Contain: scale the whole photo until it fits the screen and
            // centre it, so the window shows the letterbox around it. A
            // `crop_factor` above 1 zooms the photo in (the window then clips
            // it) instead of squashing the aspect ratio.
            let fit = (screen_w as f64 / source_w).min(screen_h as f64 / source_h);
            let factor = (fit * crop).min(fit * 4.0);
            let fitted_w = (source_w * factor).round().max(1.0) as u32;
            let fitted_h = (source_h * factor).round().max(1.0) as u32;
            let fitted = photo.resize(fitted_w, fitted_h);
            window.paste(
                &fitted,
                (window_w as i64 - fitted_w as i64) / 2,
                (window_h as i64 - fitted_h as i64) / 2,
            );
        } else {
            // Cover: crop the largest source rectangle that matches the
            // aspect ratio of the window (centred on the photo) and scale it
            // to the window in a single pass, so the screen is filled without
            // stretching the photo.
            let (left, top, visible_w, visible_h) =
                cover_crop(source_w, source_h, window_w, window_h, crop);
            let fitted =
                photo.resize_crop_bilinear(left, top, visible_w, visible_h, window_w, window_h);
            window.paste(&fitted, 0, 0);
        }

        mask_rounded_rect(
            &mut window,
            0,
            0,
            window_w,
            window_h,
            screen_radius + bleed as f32,
            true,
        );

        // 2. The body, with the screen punched out at exactly the profile quad.
        mask_rounded_rect(
            &mut body_layer,
            x,
            y,
            screen_w,
            screen_h,
            screen_radius,
            false,
        );

        // 3. Sandwich: background → photo → body.
        canvas.paste_masked(&window, screen_x as i64 - bleed as i64, screen_y as i64 - bleed as i64);
        canvas.paste_masked(&body_layer, margin as i64, margin as i64);

        // 4. The caption, centred in the bottom margin of the card.
        if !caption.is_empty() {
            let font_path = context.get_str("caption_font");
            let font = crate::engine::fonts::load_font(
                font_path.as_deref(),
                &resources.fonts_dir,
            )?;
            let color = context.get_color("caption_color", [0x8A, 0x85, 0x80, 255])?;
            let size = context
                .get_float("caption_size", 100.0)
                .clamp(25.0, 300.0);
            let height = ((caption_height as f64) * size / 100.0)
                .round()
                .clamp(1.0, 4096.0) as u32;
            if let Some(text) = render_trimmed_text(&caption, &font, height, color) {
                let text = if text.width > card_width.saturating_sub(margin * 2).max(1) {
                    let width = card_width.saturating_sub(margin * 2).max(1);
                    let scaled = (u64::from(height) * u64::from(width)
                        / u64::from(text.width.max(1)))
                    .max(1) as u32;
                    text.resize(width, scaled)
                } else {
                    text
                };
                let x = (card_width as i64 - text.width as i64) / 2;
                let band_top = card_height - bottom_margin;
                let y = band_top as i64
                    + ((bottom_margin as i64 - text.height as i64) / 2).max(0);
                canvas.paste_masked(&text, x, y);
            }
        }

        // Match the long edge of the card without cropping the original.
        let compare = context.get_bool("compare", portrait);
        let card = if compare {
            let edge = if portrait { card_height } else { card_width };
            let gap = (edge as f64 * context.get_float("compare_gap", 3.0).clamp(0.0, 20.0)
                / 100.0).round() as u32;
            let (w, h, dx, dy) = if portrait {
                let w = (card_height as f64 * source_w / source_h).round().max(1.0) as u32;
                (w, card_height, card_width + gap, 0)
            } else {
                let h = (card_width as f64 * source_h / source_w).round().max(1.0) as u32;
                (card_width, h, 0, card_height + gap)
            };
            let mut pair = Img::new(dx + w, dy + h, background);
            pair.paste_masked(&canvas, 0, 0);
            pair.paste_masked(&photo.resize(w, h), dx as i64, dy as i64);
            pair
        } else {
            canvas
        };

        // A side-by-side pair must not inherit the single card's 4:5 padding.
        let card = if aspect.is_empty() || (portrait && compare) {
            card
        } else {
            let target = aspect.split_once(':').and_then(|(width, height)| {
                let width = width.trim().parse::<f64>().ok()?;
                let height = height.trim().parse::<f64>().ok()?;
                (width > 0.0 && height > 0.0).then(|| {
                    ((card.width as f64) * height / width).round() as u32
                })
            });
            match target {
                Some(target) if target > card.height => {
                    let mut poster = Img::new(card.width, target, background);
                    poster.paste_masked(&card, 0, ((target - card.height) / 2) as i64);
                    poster
                }
                _ => card,
            }
        };

        result.push(Arc::new(card));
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

// ---------------------------------------------------------------------------
// Pixel-level visual effects.
// ---------------------------------------------------------------------------

/// A tiny deterministic xorshift64 PRNG (no external crate).
///
/// The seed is scrambled in the constructor so that `seed = 0` does not
/// collapse into xorshift's fixed point.
struct XorShift64(u64);

impl XorShift64 {
    fn new(seed: u64) -> Self {
        XorShift64(
            seed.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(0xD1B5_4A32_D192_ED03),
        )
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        (x >> 32) as u32
    }

    /// Uniform float in `[0, 1)`.
    #[inline]
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
}

#[inline]
fn clamp_u8(value: f32) -> u8 {
    value.clamp(0.0, 255.0).round() as u8
}

#[inline]
fn luma709(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// `monochrome` — converts the image to grayscale, sepia or a tinted tone.
pub fn monochrome(context: &mut PipelineContext) -> Result<(), String> {
    let mode = context
        .get_str("mode")
        .unwrap_or_else(|| "luma".to_string())
        .to_ascii_lowercase();
    let amount = context.get_float("amount", 1.0).clamp(0.0, 1.0) as f32;
    let has_tint = context.get("tint_color").is_some();
    let tint = context.get_color("tint_color", [0, 0, 0, 0])?;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let mut out = (*image).clone();
        out.data.par_chunks_exact_mut(4).for_each(|px| {
            let r = px[0] as f32;
            let g = px[1] as f32;
            let b = px[2] as f32;
            let (tr, tg, tb) = match mode.as_str() {
                "desaturate" => {
                    // HSL lightness: keeps the perceived brightness of the pixel.
                    let max = r.max(g).max(b);
                    let min = r.min(g).min(b);
                    let l = (max + min) * 0.5;
                    (l, l, l)
                }
                "sepia" => (
                    0.393 * r + 0.769 * g + 0.189 * b,
                    0.349 * r + 0.686 * g + 0.168 * b,
                    0.272 * r + 0.534 * g + 0.131 * b,
                ),
                _ => {
                    let l = luma709(r, g, b);
                    (l, l, l)
                }
            };
            let mut nr = r + (tr - r) * amount;
            let mut ng = g + (tg - g) * amount;
            let mut nb = b + (tb - b) * amount;
            if has_tint {
                // Multiply blend ("正片叠底") so a dark tint cools the shadows.
                nr *= tint[0] as f32 / 255.0;
                ng *= tint[1] as f32 / 255.0;
                nb *= tint[2] as f32 / 255.0;
            }
            px[0] = clamp_u8(nr);
            px[1] = clamp_u8(ng);
            px[2] = clamp_u8(nb);
        });
        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

/// `scanlines` — darkens every `spacing`-th row (or column).
pub fn scanlines(context: &mut PipelineContext) -> Result<(), String> {
    let spacing = context.get_int("spacing", 3).max(1) as usize;
    let opacity = context.get_float("opacity", 0.18).clamp(0.0, 1.0) as f32;
    let vertical = context
        .get_str("direction")
        .map(|direction| direction.eq_ignore_ascii_case("vertical"))
        .unwrap_or(false);
    let factor = 1.0 - opacity;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let width = image.width as usize;
        if width == 0 || image.height == 0 {
            result.push(image);
            continue;
        }
        let mut out = (*image).clone();
        out.data
            .par_chunks_exact_mut(4)
            .enumerate()
            .for_each(|(idx, px)| {
                let line = if vertical { idx % width } else { idx / width };
                if line % spacing == 0 {
                    px[0] = clamp_u8(px[0] as f32 * factor);
                    px[1] = clamp_u8(px[1] as f32 * factor);
                    px[2] = clamp_u8(px[2] as f32 * factor);
                }
            });
        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

/// `glitch` — shifts random horizontal bands, with per-channel offsets.
pub fn glitch(context: &mut PipelineContext) -> Result<(), String> {
    let intensity = context.get_float("intensity", 0.3).clamp(0.0, 1.0) as f32;
    let seed = context.get_int("seed", 0) as u64;
    let bands = context.get_int("bands", 6).clamp(1, 40) as usize;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let w = image.width as i64;
        let h = image.height as i64;
        if w == 0 || h == 0 {
            result.push(image);
            continue;
        }

        let mut rng = XorShift64::new(seed ^ 0xA5A5_5A5A);
        let mut offsets: Vec<[i64; 3]> = vec![[0; 3]; h as usize];
        let max_shift = (intensity * w as f32 * 0.25).round() as i64;
        let max_band = ((h as f32 / 6.0).round() as i64).max(1);
        let jitter = |rng: &mut XorShift64| -> i64 {
            if max_shift > 0 {
                ((rng.next_f32() * 2.0 - 1.0) * (max_shift as f32 * 0.35)).round() as i64
            } else {
                0
            }
        };

        for _ in 0..bands {
            let y0 = (rng.next_u32() as i64) % h;
            let band_h = 1 + (rng.next_u32() as i64) % max_band;
            let base = if max_shift > 0 {
                ((rng.next_f32() * 2.0 - 1.0) * max_shift as f32).round() as i64
            } else {
                0
            };
            // Different offsets per channel give the chromatic-aberration look.
            let shift = [base + jitter(&mut rng), base + jitter(&mut rng), base + jitter(&mut rng)];
            let end = (y0 + band_h).min(h);
            for row in y0..end {
                offsets[row as usize] = shift;
            }
        }

        let src = &image.data;
        let stride = (w as usize) * 4;
        let mut out = (*image).clone();
        out.data
            .par_chunks_exact_mut(stride)
            .enumerate()
            .for_each(|(y, row)| {
                let shift = offsets[y];
                if shift == [0, 0, 0] {
                    return;
                }
                for x in 0..(w as usize) {
                    let dst = x * 4;
                    for channel in 0..3 {
                        let src_x = (x as i64 - shift[channel]).clamp(0, w - 1) as usize;
                        row[dst + channel] = src[y * stride + src_x * 4 + channel];
                    }
                }
            });
        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

/// `grain` — adds deterministic film-like noise.
pub fn grain(context: &mut PipelineContext) -> Result<(), String> {
    let amount = context.get_float("amount", 0.12).clamp(0.0, 1.0) as f32;
    let seed = context.get_int("seed", 0) as u64;
    let monochrome_noise = context.get_bool("monochrome_noise", true);
    let amplitude = amount * 255.0;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let width = image.width as usize;
        let height = image.height as usize;
        if width == 0 || height == 0 {
            result.push(image);
            continue;
        }
        let stride = width * 4;
        let mut out = (*image).clone();
        // One RNG per row keeps the result identical regardless of thread count.
        out.data
            .par_chunks_exact_mut(stride)
            .enumerate()
            .for_each(|(y, row)| {
                let mut rng = XorShift64::new(seed ^ (y as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                for x in 0..width {
                    let dst = x * 4;
                    if monochrome_noise {
                        let delta = (rng.next_f32() - 0.5) * 2.0 * amplitude;
                        row[dst] = clamp_u8(row[dst] as f32 + delta);
                        row[dst + 1] = clamp_u8(row[dst + 1] as f32 + delta);
                        row[dst + 2] = clamp_u8(row[dst + 2] as f32 + delta);
                    } else {
                        for channel in 0..3 {
                            let delta = (rng.next_f32() - 0.5) * 2.0 * amplitude;
                            row[dst + channel] = clamp_u8(row[dst + channel] as f32 + delta);
                        }
                    }
                }
            });
        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

/// `glow` — blooms the bright areas of the image.
pub fn glow(context: &mut PipelineContext) -> Result<(), String> {
    let radius = context.get_int("radius", 20).clamp(1, 100) as f32;
    let intensity = context.get_float("intensity", 0.5).clamp(0.0, 1.0) as f32;
    let has_color = context.get("color").is_some();
    let color = context.get_color("color", [255, 255, 255, 255])?;
    let threshold = 0.6 * 255.0;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let width = image.width;
        let height = image.height;
        if width == 0 || height == 0 {
            result.push(image);
            continue;
        }

        // Bright-pass: keep only pixels above the luminance threshold.
        let mut bright = Img::new(width, height, [0, 0, 0, 0]);
        bright
            .data
            .par_chunks_exact_mut(4)
            .enumerate()
            .for_each(|(idx, px)| {
                let base = idx * 4;
                let l = luma709(
                    image.data[base] as f32,
                    image.data[base + 1] as f32,
                    image.data[base + 2] as f32,
                );
                if l >= threshold {
                    if has_color {
                        px[0] = color[0];
                        px[1] = color[1];
                        px[2] = color[2];
                    } else {
                        px[0] = image.data[base];
                        px[1] = image.data[base + 1];
                        px[2] = image.data[base + 2];
                    }
                    px[3] = 255;
                }
            });
        let blurred = bright.gaussian_blur(radius);

        let mut out = (*image).clone();
        out.data
            .par_chunks_exact_mut(4)
            .enumerate()
            .for_each(|(idx, px)| {
                let base = idx * 4;
                px[0] = clamp_u8(px[0] as f32 + blurred.data[base] as f32 * intensity);
                px[1] = clamp_u8(px[1] as f32 + blurred.data[base + 1] as f32 * intensity);
                px[2] = clamp_u8(px[2] as f32 + blurred.data[base + 2] as f32 * intensity);
            });
        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

/// FNV-1a hash used to derive a per-side seed.
fn hash_side(side: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in side.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// `torn_edge` — carves a ragged paper edge with a transparent border.
pub fn torn_edge(context: &mut PipelineContext) -> Result<(), String> {
    let side = context
        .get_str("side")
        .unwrap_or_else(|| "bottom".to_string())
        .to_ascii_lowercase();
    let depth = context.get_float("depth", 0.03).clamp(0.005, 0.15) as f32;
    let seed = context.get_int("seed", 0) as u64;
    let paper = context.get_color("paper_color", [0xFC, 0xFA, 0xF3, 255])?;

    let sides: Vec<&str> = match side.as_str() {
        "all" => vec!["top", "bottom", "left", "right"],
        "top" | "bottom" | "left" | "right" => vec![side.as_str()],
        _ => vec!["bottom"],
    };

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let w = image.width as i64;
        let h = image.height as i64;
        if w == 0 || h == 0 {
            result.push(image);
            continue;
        }
        let mut out = (*image).clone();

        for &current in &sides {
            let horizontal = current == "top" || current == "bottom";
            let edge_len = if horizontal { w } else { h };
            let depth_px = ((depth * edge_len as f32).round() as i64).max(1);

            // Seed-driven multi-frequency sine profile: a deterministic ragged edge.
            let mut rng = XorShift64::new(seed ^ hash_side(current));
            let f1 = 2.0 + rng.next_f32() * 4.0;
            let f2 = 6.0 + rng.next_f32() * 6.0;
            let f3 = 13.0 + rng.next_f32() * 10.0;
            let p1 = rng.next_f32() * std::f32::consts::TAU;
            let p2 = rng.next_f32() * std::f32::consts::TAU;
            let p3 = rng.next_f32() * std::f32::consts::TAU;
            let inv_len = 1.0 / edge_len.max(1) as f32;

            let profile = |pos: i64| -> (i64, i64) {
                let t = pos as f32 * inv_len;
                let noise = (0.5
                    + 0.28 * (t * f1 * std::f32::consts::TAU + p1).sin()
                    + 0.16 * (t * f2 * std::f32::consts::TAU + p2).sin()
                    + 0.08 * (t * f3 * std::f32::consts::TAU + p3).sin())
                .clamp(0.0, 1.0);
                // `outer` is the ragged transparent boundary, `inner` the paper/image seam.
                let outer = (depth_px as f32 * (0.15 + 0.55 * noise)).round() as i64;
                let inner = (depth_px as f32 * (0.85 + 0.15 * noise)).round() as i64;
                (outer.clamp(0, depth_px), inner.clamp(0, depth_px))
            };

            for pos in 0..edge_len {
                let (outer, inner) = profile(pos);
                for t in 0..=inner {
                    let (x, y) = match current {
                        "bottom" => (pos, h - 1 - t),
                        "top" => (pos, t),
                        "left" => (t, pos),
                        _ => (w - 1 - t, pos), // right
                    };
                    if x < 0 || y < 0 || x >= w || y >= h {
                        continue;
                    }
                    let idx = ((y * w + x) * 4) as usize;
                    if t < outer {
                        out.data[idx + 3] = 0;
                    } else {
                        out.data[idx] = paper[0];
                        out.data[idx + 1] = paper[1];
                        out.data[idx + 2] = paper[2];
                        out.data[idx + 3] = 255;
                    }
                }
            }
        }
        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

/// `vignette` — darkens the corners with a smooth falloff.
pub fn vignette(context: &mut PipelineContext) -> Result<(), String> {
    let amount = context.get_float("amount", 0.3).clamp(0.0, 1.0) as f32;
    let radius = context.get_float("radius", 0.7).clamp(0.1, 1.5) as f32;
    let outer_edge = 1.2f32;

    let buffer = context.get_buffer()?;
    let mut result: Buffer = Vec::new();
    for image in buffer {
        let width = image.width;
        let height = image.height;
        if width == 0 || height == 0 {
            result.push(image);
            continue;
        }
        let cx = (width as f32 - 1.0) * 0.5;
        let cy = (height as f32 - 1.0) * 0.5;
        let max_distance = (cx * cx + cy * cy).sqrt().max(1e-6);
        let denom = outer_edge - radius;
        let width_usize = width as usize;

        let mut out = (*image).clone();
        out.data
            .par_chunks_exact_mut(4)
            .enumerate()
            .for_each(|(idx, px)| {
                let x = (idx % width_usize) as f32;
                let y = (idx / width_usize) as f32;
                let dx = x - cx;
                let dy = y - cy;
                let distance = (dx * dx + dy * dy).sqrt() / max_distance;
                let t = if denom.abs() < 1e-6 {
                    if distance >= radius {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    ((distance - radius) / denom).clamp(0.0, 1.0)
                };
                // smoothstep(radius, 1.2, d)
                let smooth = t * t * (3.0 - 2.0 * t);
                let factor = 1.0 - amount * smooth;
                px[0] = clamp_u8(px[0] as f32 * factor);
                px[1] = clamp_u8(px[1] as f32 * factor);
                px[2] = clamp_u8(px[2] as f32 * factor);
            });
        result.push(Arc::new(out));
    }

    context.update_buffer(result);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    fn test_image(width: u32, height: u32) -> Img {
        let mut image = Img::new(width, height, [0, 0, 0, 255]);
        let w = width.max(1);
        let h = height.max(1);
        for y in 0..height {
            for x in 0..width {
                let idx = ((y * width + x) * 4) as usize;
                image.data[idx] = (x * 255 / (w - 1).max(1)) as u8;
                image.data[idx + 1] = (y * 255 / (h - 1).max(1)) as u8;
                image.data[idx + 2] = ((x * 7 + y * 13) % 256) as u8;
                image.data[idx + 3] = 255;
            }
        }
        image
    }

    fn run_effect(
        config: serde_json::Value,
        image: Img,
        effect: fn(&mut PipelineContext) -> Result<(), String>,
    ) -> Img {
        let mut context = PipelineContext::new(config.as_object().cloned().unwrap_or_default());
        context.update_buffer(vec![Arc::new(image)]);
        effect(&mut context).unwrap();
        let buffer = context.get_buffer().unwrap();
        (*buffer[0]).clone()
    }

    #[test]
    fn monochrome_luma_produces_equal_channels() {
        let out = run_effect(json!({"mode": "luma", "amount": 1.0}), test_image(16, 12), monochrome);
        assert_eq!((out.width, out.height), (16, 12));
        for px in out.data.chunks_exact(4) {
            assert_eq!(px[0], px[1]);
            assert_eq!(px[1], px[2]);
        }
    }

    #[test]
    fn monochrome_amount_zero_is_identity_and_modes_run() {
        let original = test_image(10, 8);
        let out = run_effect(json!({"mode": "luma", "amount": 0.0}), original.clone(), monochrome);
        assert_eq!(out.data, original.data);
        let sepia = run_effect(json!({"mode": "sepia", "amount": 1.0}), original.clone(), monochrome);
        assert_eq!((sepia.width, sepia.height), (10, 8));
        let desaturated = run_effect(
            json!({"mode": "desaturate", "amount": 1.0, "tint_color": "#14141A"}),
            original,
            monochrome,
        );
        assert_eq!((desaturated.width, desaturated.height), (10, 8));
    }

    #[test]
    fn scanlines_keep_size_and_handle_extremes() {
        let original = test_image(8, 8);
        let out = run_effect(json!({"spacing": 1, "opacity": 1.0}), original.clone(), scanlines);
        assert_eq!((out.width, out.height), (8, 8));
        for px in out.data.chunks_exact(4) {
            assert_eq!([px[0], px[1], px[2]], [0, 0, 0]);
        }
        let vertical = run_effect(
            json!({"spacing": 2, "opacity": 0.5, "direction": "vertical"}),
            original,
            scanlines,
        );
        assert_eq!((vertical.width, vertical.height), (8, 8));
    }

    #[test]
    fn glitch_is_reproducible_and_size_stable() {
        let original = test_image(24, 16);
        let config = || json!({"intensity": 0.6, "seed": 7, "bands": 10});
        let first = run_effect(config(), original.clone(), glitch);
        let second = run_effect(config(), original.clone(), glitch);
        assert_eq!(first.data, second.data);
        assert_eq!((first.width, first.height), (24, 16));
        let zero = run_effect(json!({"intensity": 0.0, "seed": 1}), original.clone(), glitch);
        assert_eq!(zero.data, original.data);
    }

    #[test]
    fn grain_is_reproducible_and_zero_amount_is_identity() {
        let original = test_image(20, 14);
        let config = || json!({"amount": 0.4, "seed": 42});
        let first = run_effect(config(), original.clone(), grain);
        let second = run_effect(config(), original.clone(), grain);
        assert_eq!(first.data, second.data);
        assert_eq!((first.width, first.height), (20, 14));
        let zero = run_effect(json!({"amount": 0.0}), original.clone(), grain);
        assert_eq!(zero.data, original.data);
        let coloured = run_effect(
            json!({"amount": 0.2, "monochrome_noise": false}),
            original,
            grain,
        );
        assert_eq!((coloured.width, coloured.height), (20, 14));
    }

    #[test]
    fn glow_zero_intensity_is_identity_and_size_stable() {
        let original = test_image(16, 16);
        let out = run_effect(json!({"radius": 1, "intensity": 0.0}), original.clone(), glow);
        assert_eq!(out.data, original.data);
        let bright = run_effect(
            json!({"radius": 100, "intensity": 1.0, "color": "#FFDD88"}),
            original,
            glow,
        );
        assert_eq!((bright.width, bright.height), (16, 16));
    }

    #[test]
    fn torn_edge_makes_transparent_and_paper_pixels() {
        let out = run_effect(
            json!({"side": "all", "depth": 0.15, "seed": 3}),
            test_image(40, 40),
            torn_edge,
        );
        assert_eq!((out.width, out.height), (40, 40));
        assert!(
            out.data.chunks_exact(4).any(|px| px[3] == 0),
            "expected some transparent pixels"
        );
        let paper = [0xFCu8, 0xFA, 0xF3];
        assert!(
            out.data
                .chunks_exact(4)
                .any(|px| [px[0], px[1], px[2]] == paper && px[3] == 255),
            "expected some paper-coloured pixels"
        );
    }

    #[test]
    fn vignette_zero_amount_is_identity_and_corners_darken() {
        let original = test_image(32, 32);
        let zero = run_effect(json!({"amount": 0.0, "radius": 0.0}), original.clone(), vignette);
        assert_eq!(zero.data, original.data);
        let out = run_effect(json!({"amount": 1.0, "radius": 0.1}), original.clone(), vignette);
        assert_eq!((out.width, out.height), (32, 32));
        let centre = out.pixel(16, 16)[0] as i32;
        let corner = out.pixel(0, 0)[0] as i32;
        assert!(centre > corner, "centre {centre} should be brighter than corner {corner}");
    }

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

    /// The bundled `camera_bodies` resource plus the bundled fonts.
    fn camera_resources() -> Resources {
        let resources = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources");
        let mut resources = Resources::new(&resources, &resources, &resources);
        resources.fonts_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("config")
            .join("fonts");
        resources
    }

    fn catalogue() -> Arc<Vec<CameraBodyProfile>> {
        let resources = camera_resources();
        let dir = camera_bodies_dir(&resources).expect("the bundle ships a camera_bodies folder");
        camera_catalog(&dir).unwrap()
    }

    #[test]
    fn camera_catalogue_is_complete() {
        let profiles = catalogue();
        assert!(profiles.len() >= 40, "only {} bodies", profiles.len());
        let dir = camera_bodies_dir(&camera_resources()).unwrap();
        for profile in profiles.iter() {
            assert!(profile.width > 0 && profile.height > 0, "{}", profile.slug);
            assert!(profile.screen_rect().2 > 4.0, "{}", profile.slug);
            assert!(dir.join(&profile.image).is_file(), "{}", profile.image);
            // Every body except the Lego easter egg can be matched by EXIF.
            if profile.slug != "lego" {
                assert!(
                    !profile.model_patterns.is_empty(),
                    "{} has no EXIF pattern",
                    profile.slug
                );
            }
        }
        let image = ::image::open(dir.join("nikon_z9.png")).unwrap();
        assert_eq!((image.width(), image.height()), (718, 610));
    }

    #[test]
    fn camera_body_matches_the_exif_of_the_photo() {
        let profiles = catalogue();
        let matched = |make: &str, model: &str| -> String {
            match_camera_body(&profiles, make, model)
                .map(|profile| profile.slug.clone())
                .unwrap_or_default()
        };
        for model in ["X-T3", "XT3", "FUJIFILM X-T3", "x-t3"] {
            assert_eq!(matched("FUJIFILM", model), "fujifilm_x_t3");
        }
        assert_eq!(matched("FUJIFILM", "X-T30"), "");
        assert_eq!(matched("NIKON CORPORATION", "NIKON Z 9"), "nikon_z9");
        assert_eq!(matched("NIKON CORPORATION", "NIKON Z 6_2"), "nikon_z6_ii");
        assert_eq!(matched("NIKON CORPORATION", "NIKON Z 6"), "nikon_z6");
        assert_eq!(matched("Canon", "Canon EOS 5D Mark IV"), "canon_5d_mark_iv");
        assert_eq!(matched("SONY", "ILCE-7M3"), "sony_a7_iii");
        assert_eq!(matched("SONY", "ILCE-6400"), "sony_a6400");
        assert_eq!(matched("HASSELBLAD", "X2D 100C"), "hasselblad_x2d_100c");
        assert_eq!(matched("LEICA CAMERA AG", "LEICA Q3"), "leica_q3");
        assert_eq!(matched("RICOH IMAGING COMPANY, LTD.", "RICOH GR III"), "ricoh_gr_iii");
        assert_eq!(matched("RICOH IMAGING COMPANY, LTD.", "RICOH GR IIIx"), "ricoh_gr_iii_x");
        // The matching tolerates a case difference and an unknown make.
        assert_eq!(matched("", "nikon z 8"), "nikon_z8");
        // A body the catalogue does not know stays unmatched.
        assert_eq!(matched("NIKON CORPORATION", "NIKON Z 900"), "");
    }

    #[test]
    fn camera_body_finds_a_body_by_slug() {
        let profiles = catalogue();
        assert_eq!(
            find_camera_body(&profiles, "nikon_z9").map(|profile| profile.slug.as_str()),
            Some("nikon_z9")
        );
        assert_eq!(
            find_camera_body(&profiles, "Leica Q3").map(|profile| profile.slug.as_str()),
            Some("leica_q3")
        );
        assert!(find_camera_body(&profiles, "not_a_camera").is_none());
    }

    fn render_camera_body(config: Json, image: Img) -> Result<Img, String> {
        let resources = camera_resources();
        let mut context = PipelineContext::new(config.as_object().cloned().unwrap_or_default());
        context.update_buffer(vec![Arc::new(image)]);
        camera_body(&mut context, &resources)?;
        let buffer = context.get_buffer()?;
        Ok((*buffer[0]).clone())
    }

    #[test]
    fn fujifilm_x_t3_fits_both_orientations_from_exif() {
        let ink = [12, 163, 211, 255];
        let paper = [244, 242, 237, 255];
        let config = json!({"exif":{"Make":"FUJIFILM","Model":"X-T3"}, "padding":0, "compare_gap":0});
        let landscape = render_camera_body(config.clone(), Img::new(600, 400, ink)).unwrap();
        assert_eq!((landscape.width, landscape.height), (1536, 1024));
        assert_eq!(landscape.pixel(0, 0), paper);
        // The active LCD sits inside the black glass, with a wider left bezel.
        assert_ne!(landscape.pixel(230, 682), ink);
        assert_eq!(landscape.pixel(600, 682), ink);
        assert_ne!(landscape.pixel(960, 682), ink);
        assert_ne!(landscape.pixel(1100, 682), ink);
        let portrait = render_camera_body(config, Img::new(400, 600, ink)).unwrap();
        assert_eq!((portrait.width, portrait.height), (2048, 1536));
        assert_ne!(portrait.pixel(682, 575), ink);
        assert_eq!(portrait.pixel(682, 935), ink);
        assert_ne!(portrait.pixel(682, 1305), ink);
        assert_ne!(portrait.pixel(682, 436), ink);
        assert_eq!(portrait.pixel(2047, 1535), ink);
    }

    #[test]
    fn camera_body_pastes_the_photo_into_the_screen() {
        let photo = Img::new(900, 600, [0xE0, 0x30, 0x30, 255]);
        let out = render_camera_body(json!({"body": "nikon_z9", "background": "#F4F2ED"}), photo)
            .unwrap();
        // 718x610 body, 8% (57 px) margin on every side.
        assert_eq!((out.width, out.height), (718 + 114, 610 + 57 + 57));
        // The centre of the screen shows the photo.
        assert_eq!(out.pixel(332, 395), [0xE0, 0x30, 0x30, 255]);
        // The paper around the body keeps the card colour.
        assert_eq!(out.pixel(2, 2), [0xF4, 0xF2, 0xED, 255]);
        // The body itself stays on top of the photo.
        assert_ne!(out.pixel(430, 620), [0xE0, 0x30, 0x30, 255]);
    }

    #[test]
    fn camera_body_reads_the_exif_when_the_body_is_empty() {
        let photo = Img::new(640, 480, [0x20, 0x40, 0x60, 255]);
        let out = render_camera_body(
            json!({
                "body": "",
                "exif": {"Make": "NIKON CORPORATION", "CameraModelName": "NIKON Z 8"},
            }),
            photo,
        )
        .unwrap();
        assert_eq!((out.width, out.height), (832, 724));
        assert_eq!(out.pixel(332, 395), [0x20, 0x40, 0x60, 255]);
    }

    #[test]
    fn camera_body_supports_contain_captions_and_the_comparison_photo() {
        let photo = Img::new(1200, 900, [0x10, 0x80, 0x40, 255]);
        let out = render_camera_body(
            json!({
                "body": "leica_q3",
                "photo_fit": "contain",
                "caption": "LEICA Q3 · 28mm f/1.7",
                "compare": true,
                "padding": 5,
            }),
            photo,
        )
        .unwrap();
        // 1600x940 body, 5% (80 px) margin, 3% gap and the 1200x900 photo below.
        assert_eq!(out.width, 1600 + 160);
        assert!(out.height > 940 + 80 + 80);
        // The comparison photo sits under the card.
        assert_eq!(out.pixel(10, out.height - 10), [0x10, 0x80, 0x40, 255]);
        // The card itself keeps its paper.
        assert_eq!(out.pixel(2, 2), [0xF4, 0xF2, 0xED, 255]);
    }

    #[test]
    fn camera_body_rejects_an_unknown_or_missing_body() {
        let photo = Img::new(64, 64, [0, 0, 0, 255]);
        let unknown = render_camera_body(json!({"body": "nikon_z900"}), photo.clone()).unwrap_err();
        assert!(unknown.contains("未知的相机机身"), "{unknown}");
        let missing = render_camera_body(json!({"body": "", "exif": {}}), photo).unwrap_err();
        assert!(missing.contains("未识别到机型"), "{missing}");
        assert!(missing.contains("请在「调整」中选择相机机身"), "{missing}");
    }

    #[test]
    fn cover_crop_uses_the_whole_photo_along_the_tight_axis() {
        // A 100x200 portrait photo into a 1.5:1 screen. Cover must keep the
        // full width of the photo (100 px) and only trim the height, so the
        // screen shows a portrait band instead of a tiny magnified centre.
        let (left, top, width, height) = cover_crop(100.0, 200.0, 300, 200, 1.0);
        assert!((width - 100.0).abs() < 1e-6, "width {width}");
        assert!((height - 100.0 / 1.5).abs() < 1e-6, "height {height}");
        assert!(left.abs() < 1e-6, "left {left}");
        assert!((top - (200.0 - height) / 2.0).abs() < 1e-6, "top {top}");

        // A landscape photo into the same screen keeps its full height.
        let (_, _, width, height) = cover_crop(200.0, 100.0, 300, 200, 1.0);
        assert!((height - 100.0).abs() < 1e-6, "height {height}");
        assert!((width - 150.0).abs() < 1e-6, "width {width}");
    }

    #[test]
    fn cover_crop_never_crops_more_than_the_screen_ratio_needs() {
        // The regression: `visible_w` used to be taken from the screen width
        // (~330 px), which cropped a 1600x2400 photo down to 330x219 and blew
        // it up. The crop must scale with the photo, not with the screen.
        let (_, _, width, height) = cover_crop(1600.0, 2400.0, 332, 222, 1.0);
        assert!(width > 1500.0, "the crop should keep most of the width: {width}");
        assert!(height > 1000.0, "the crop should keep a tall band: {height}");
        // The crop always matches the screen aspect ratio, so no stretching.
        let ratio = width / height;
        assert!((ratio - 332.0 / 222.0).abs() < 1e-6, "ratio {ratio}");

        // A `crop_factor` above 1 tightens the crop without breaking the ratio.
        let (_, _, zoomed_w, zoomed_h) = cover_crop(1600.0, 2400.0, 332, 222, 2.0);
        assert!(zoomed_w < width && zoomed_h < height, "crop_factor must zoom in");
        assert!((zoomed_w / zoomed_h - ratio).abs() < 1e-6);
        // A nonsense crop factor stays finite and keeps the framing.
        let (_, _, safe_w, safe_h) = cover_crop(1600.0, 2400.0, 332, 222, 0.0);
        assert!(safe_w.is_finite() && safe_h.is_finite() && safe_w > 0.0 && safe_h > 0.0);
    }

    #[test]
    fn portrait_rotates_only_the_camera_and_keeps_the_full_photo_on_the_right() {
        let red = [220, 30, 20, 255];
        let blue = [20, 50, 210, 255];
        let mut photo = Img::new(400, 600, red);
        photo.paste(&Img::new(400, 300, blue), 0, 300);
        for config in [
            json!({"body":"nikon_z9", "padding":0, "compare_gap":0, "aspect":"4:5"}),
            json!({"body":"nikon_z9", "padding":0, "compare_gap":0, "compare":true, "photo_fit":"contain"}),
        ] {
            let out = render_camera_body(config, photo.clone()).unwrap();
            assert_eq!((out.width, out.height), (610 + 479, 718));
            assert_eq!(out.pixel(338, 350), red);
            assert_eq!(out.pixel(338, 530), blue);
            assert_eq!(out.pixel(610, 0), red);
            assert_eq!(out.pixel(out.width - 1, out.height - 1), blue);
        }
    }

    #[test]
    fn camera_body_cover_fills_the_screen_of_a_portrait_photo() {
        // A portrait photo with a 60 px border on each side and a flat centre.
        // Cover must keep the whole width of the photo, so the screen shows the
        // border along its left edge. The old code cropped 330x219 out of the
        // centre, which threw that border away and magnified the middle.
        let border = [0xF0, 0xD0, 0x20, 255];
        let centre = [0x20, 0x60, 0xC0, 255];
        let mut photo = Img::new(400, 800, centre);
        for y in 0..800 {
            for x in 0..400 {
                if x < 60 || x >= 340 {
                    photo.set_pixel(x, y, border);
                }
            }
        }
        // `padding: 0` keeps the card exactly the size of the body, so the
        // rotated Nikon Z 9 screen starts at (257, 718 - 153 - 245).
        let out = render_camera_body(
            json!({"body": "nikon_z9", "padding": 0, "background": "#F4F2ED"}),
            photo,
        )
        .unwrap();
        let (left, top, width, height) = (257u32, 320u32, 163u32, 245u32);
        // 1/8 into the screen still lands inside the 60 px border of the photo
        // (source x = 400/8 = 50) when the crop keeps the full width.
        let probe = out.pixel(left + width / 8, top + 20);
        assert_eq!(
            probe, border,
            "cover cropped the photo instead of keeping its full width"
        );
        // The centre of the screen shows the centre of the photo.
        assert_eq!(out.pixel(left + width / 2, top + 20), centre);
        // The screen is fully covered: no letterbox bar in the middle column.
        assert_eq!(out.pixel(left + width / 2, top + height - 1), centre);
    }
}

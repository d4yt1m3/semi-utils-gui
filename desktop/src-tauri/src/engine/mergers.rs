//! The mergers — the Rust port of `processor/mergers.py`.

use std::sync::Arc;

use serde_json::Value as Json;

use crate::engine::filters::{get_alignment, Alignment};
use crate::engine::generators::Direction;
use crate::engine::image::Img;
use crate::engine::pipeline::PipelineContext;

/// `alignment` — places all images on a common canvas.
pub fn alignment(context: &mut PipelineContext) -> Result<(), String> {
    let buffer = context.get_buffer()?;
    if buffer.is_empty() {
        return Ok(());
    }

    let horizontal = get_alignment(context, "horizontal_alignment", Alignment::Center);
    let vertical = get_alignment(context, "vertical_alignment", Alignment::Center);
    let background = context.get_color("background", [255, 255, 255, 0])?;
    let offsets = parse_pairs(context.get_str("offsets").as_deref())?;
    let weights = parse_numbers(context.get_str("weights").as_deref())?;

    let max_width = buffer.iter().map(|image| image.width as i64).max().unwrap_or(0);
    let max_height = buffer.iter().map(|image| image.height as i64).max().unwrap_or(0);

    let mut canvas = Img::new(max_width.max(0) as u32, max_height.max(0) as u32, background);

    // The images are sorted by their weight (a stable sort, like Python's).
    let mut buffer = buffer;
    if !weights.is_empty() {
        let mut pairs: Vec<(f64, Arc<Img>)> = Vec::new();
        for (index, image) in buffer.into_iter().enumerate() {
            let weight = weights.get(index).copied().unwrap_or(0.0);
            pairs.push((weight, image));
        }
        pairs.sort_by(|left, right| left.0.partial_cmp(&right.0).unwrap_or(std::cmp::Ordering::Equal));
        buffer = pairs.into_iter().map(|(_, image)| image).collect();
    }

    for (index, image) in buffer.iter().enumerate() {
        let (offset_x, offset_y) = offsets.get(index).copied().unwrap_or((0, 0));
        let offset_x = -offset_x;
        let offset_y = -offset_y;

        let mut x = horizontal.offset(image.width as i64, max_width) + offset_x;
        let mut y = vertical.offset(image.height as i64, max_height) + offset_y;

        x = x.clamp(-(image.width as i64), max_width);
        y = y.clamp(-(image.height as i64), max_height);

        canvas.paste_masked(image, x, y);
    }

    context.update_buffer(vec![Arc::new(canvas)]);
    Ok(())
}

/// `concat` — places the images next to each other.
pub fn concat(context: &mut PipelineContext) -> Result<(), String> {
    let buffer = context.get_buffer()?;
    let alignment = get_alignment(context, "alignment", Alignment::End);
    let direction = context
        .get_str("direction")
        .and_then(|name| Direction::from_name(&name))
        .unwrap_or(Direction::Horizontal);
    let spacing = context.get_int("spacing", 10);
    let background = context.get_color("background", [255, 255, 255, 0])?;

    if buffer.is_empty() {
        let canvas = Img::new(0, 0, background);
        context.update_buffer(vec![Arc::new(canvas)]);
        return Ok(());
    }

    let max_width = buffer.iter().map(|image| image.width as i64).max().unwrap_or(0);
    let max_height = buffer.iter().map(|image| image.height as i64).max().unwrap_or(0);

    let (canvas_width, canvas_height) = if direction == Direction::Horizontal {
        let total: i64 = buffer.iter().map(|image| image.width as i64).sum();
        (
            total + spacing * (buffer.len() as i64 - 1),
            max_height,
        )
    } else {
        let total: i64 = buffer.iter().map(|image| image.height as i64).sum();
        (max_width, total + spacing * (buffer.len() as i64 - 1))
    };

    let mut canvas = Img::new(
        canvas_width.max(0) as u32,
        canvas_height.max(0) as u32,
        background,
    );

    let mut position = 0i64;
    for image in &buffer {
        if direction == Direction::Horizontal {
            let y = alignment.offset(image.height as i64, max_height);
            canvas.paste_masked(image, position, y);
            position += image.width as i64 + spacing;
        } else {
            let x = alignment.offset(image.width as i64, max_width);
            canvas.paste_masked(image, x, position);
            position += image.height as i64 + spacing;
        }
    }

    context.update_buffer(vec![Arc::new(canvas)]);
    Ok(())
}

/// Parses a JSON list of numbers.
fn parse_numbers(value: Option<&str>) -> Result<Vec<f64>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let parsed: Json =
        serde_json::from_str(trimmed).map_err(|err| format!("无法解析数字列表: {err}"))?;
    let items = parsed
        .as_array()
        .ok_or_else(|| "数字列表必须是数组".to_string())?;
    let mut numbers = Vec::new();
    for item in items {
        let number = item
            .as_f64()
            .or_else(|| item.as_str().and_then(|text| text.trim().parse::<f64>().ok()))
            .ok_or_else(|| format!("无效的数字: {item}"))?;
        numbers.push(number);
    }
    Ok(numbers)
}

/// Parses a JSON list of `[x, y]` pairs.
fn parse_pairs(value: Option<&str>) -> Result<Vec<(i64, i64)>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let parsed: Json =
        serde_json::from_str(trimmed).map_err(|err| format!("无法解析偏移列表: {err}"))?;
    let items = parsed
        .as_array()
        .ok_or_else(|| "偏移列表必须是数组".to_string())?;
    let mut pairs = Vec::new();
    for item in items {
        let entry = item
            .as_array()
            .ok_or_else(|| format!("无效的偏移: {item}"))?;
        let x = entry.first().and_then(|value| value.as_i64()).unwrap_or(0);
        let y = entry.get(1).and_then(|value| value.as_i64()).unwrap_or(0);
        pairs.push((x, y));
    }
    Ok(pairs)
}

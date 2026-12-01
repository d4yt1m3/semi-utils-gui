//! The generators — the Rust port of `processor/generators.py`.

use std::sync::Arc;

use serde_json::Value as Json;

use crate::engine::color::{parse_color, Rgba};
use crate::engine::image::Img;
use crate::engine::pipeline::{start_process, Buffer, PipelineContext};
use crate::engine::Resources;

/// The direction of a gradient (the `Direction` enum of `processor.core`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Horizontal,
    Vertical,
    Diagonal,
    Radial,
}

impl Direction {
    /// Parses a direction out of its enum name.
    pub fn from_name(name: &str) -> Option<Direction> {
        match name.to_ascii_uppercase().as_str() {
            "HORIZONTAL" => Some(Direction::Horizontal),
            "VERTICAL" => Some(Direction::Vertical),
            "DIAGONAL" => Some(Direction::Diagonal),
            "RADIAL" => Some(Direction::Radial),
            _ => None,
        }
    }
}

/// The interpolation of a gradient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterpolateMethod {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl InterpolateMethod {
    /// Parses an interpolation method out of its enum name.
    pub fn from_name(name: &str) -> Option<InterpolateMethod> {
        match name.to_ascii_uppercase().as_str() {
            "LINEAR" => Some(InterpolateMethod::Linear),
            "EASE_IN" => Some(InterpolateMethod::EaseIn),
            "EASE_OUT" => Some(InterpolateMethod::EaseOut),
            "EASE_IN_OUT" => Some(InterpolateMethod::EaseInOut),
            _ => None,
        }
    }

    /// Applies the easing curve to a value.
    fn apply(self, value: f64) -> f64 {
        match self {
            InterpolateMethod::Linear => value,
            InterpolateMethod::EaseIn => value * value,
            InterpolateMethod::EaseOut => 1.0 - (1.0 - value).powi(2),
            InterpolateMethod::EaseInOut => {
                if value < 0.5 {
                    2.0 * value * value
                } else {
                    1.0 - (-2.0 * value + 2.0).powi(2) / 2.0
                }
            }
        }
    }
}

/// A segment of text (the `TextSegment` dataclass).
#[derive(Debug, Clone)]
pub struct TextSegment {
    pub text: Option<String>,
    pub font_path: Option<String>,
    pub height: i64,
    pub is_bold: bool,
    pub color: Json,
    pub trim: bool,
    pub image_path: Option<String>,
}

impl TextSegment {
    /// Reads a segment out of a JSON object.
    pub fn from_json(value: &Json) -> TextSegment {
        let object = value.as_object();
        let get_str = |key: &str| -> Option<String> {
            object
                .and_then(|object| object.get(key))
                .and_then(|value| value.as_str().map(|text| text.to_string()))
        };
        TextSegment {
            text: get_str("text"),
            font_path: get_str("font_path"),
            height: object
                .and_then(|object| object.get("height"))
                .and_then(|value| {
                    value.as_i64().or_else(|| {
                        value
                            .as_str()
                            .and_then(|text| text.trim().parse::<i64>().ok())
                    })
                })
                .unwrap_or(100),
            is_bold: object
                .and_then(|object| object.get("is_bold"))
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            color: object
                .and_then(|object| object.get("color"))
                .cloned()
                .unwrap_or(Json::String("black".to_string())),
            trim: object
                .and_then(|object| object.get("trim"))
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
            image_path: get_str("image_path"),
        }
    }
}

/// `solid_color` — creates a rectangle of a single colour.
pub fn solid_color(context: &mut PipelineContext) -> Result<(), String> {
    let width = context.get_int("width", 0);
    let height = context.get_int("height", 0);
    let color = match context.get("color") {
        Some(value) => parse_color(value)?,
        None => [0, 0, 0, 255],
    };

    let image = Img::new(width.max(0) as u32, height.max(0) as u32, color);
    context.update_buffer(vec![Arc::new(image)]);
    Ok(())
}

/// `gradient_color` — creates a gradient.
pub fn gradient_color(context: &mut PipelineContext) -> Result<(), String> {
    let width = context.get_int("width", 0).max(0) as u32;
    let height = context.get_int("height", 0).max(0) as u32;
    let start = match context.get("start_color") {
        Some(value) => parse_color(value)?,
        None => [0, 0, 0, 255],
    };
    let end = match context.get("end_color") {
        Some(value) => parse_color(value)?,
        None => [255, 255, 255, 255],
    };
    let direction = context
        .get_str("direction")
        .and_then(|name| Direction::from_name(&name))
        .unwrap_or(Direction::Horizontal);
    let method = context
        .get_str("interpolate_method")
        .and_then(|name| InterpolateMethod::from_name(&name))
        .unwrap_or(InterpolateMethod::Linear);

    let image = draw_gradient(width, height, start, end, direction, method);
    context.update_buffer(vec![Arc::new(image)]);
    Ok(())
}

/// Draws a gradient.
fn draw_gradient(
    width: u32,
    height: u32,
    start: Rgba,
    end: Rgba,
    direction: Direction,
    method: InterpolateMethod,
) -> Img {
    let mut image = Img::new(width, height, [0, 0, 0, 0]);
    if width == 0 || height == 0 {
        return image;
    }

    let cx = width as f64 / 2.0;
    let cy = height as f64 / 2.0;
    let max_distance = (cx * cx + cy * cy).sqrt();

    for y in 0..height {
        for x in 0..width {
            let t = match direction {
                Direction::Horizontal => {
                    if width > 1 {
                        x as f64 / (width - 1) as f64
                    } else {
                        0.0
                    }
                }
                Direction::Vertical => {
                    if height > 1 {
                        y as f64 / (height - 1) as f64
                    } else {
                        0.0
                    }
                }
                Direction::Diagonal => {
                    if width + height > 2 {
                        (x as f64 + y as f64) / (width + height - 2) as f64
                    } else {
                        0.0
                    }
                }
                Direction::Radial => {
                    let dx = x as f64 - cx;
                    let dy = y as f64 - cy;
                    (dx * dx + dy * dy).sqrt() / max_distance
                }
            };
            let t = method.apply(t.clamp(0.0, 1.0));

            let index = ((y as usize) * (width as usize) + x as usize) * 4;
            for channel in 0..4 {
                let value = start[channel] as f64 + (end[channel] as f64 - start[channel] as f64) * t;
                image.data[index + channel] = value.clamp(0.0, 255.0) as u8;
            }
        }
    }

    image
}

/// `rich_text` — renders a single text (or logo).
pub fn rich_text(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let segment = TextSegment::from_json(&Json::Object(context_config(context)));
    let image = render_segment(&segment, resources)?;
    context.update_buffer(vec![Arc::new(image)]);
    Ok(())
}

/// The configuration of a context as a JSON object.
fn context_config(context: &PipelineContext) -> serde_json::Map<String, Json> {
    context.config().clone()
}

/// Renders a text segment (trim + resize).
fn render_segment(segment: &TextSegment, resources: &Resources) -> Result<Img, String> {
    let image = match &segment.image_path {
        Some(path) if !path.trim().is_empty() => {
            let mut candidate = std::path::PathBuf::from(path);
            if !candidate.is_absolute() {
                candidate = resources.logos_dir.join(path);
            }
            if candidate.exists() {
                crate::engine::io::load_image(&candidate)?
            } else {
                log::warn!("找不到 Logo: {}", candidate.display());
                render_text_segment(segment, resources)?
            }
        }
        _ => render_text_segment(segment, resources)?,
    };

    // The `trim` step of the pipeline.
    let bbox = image.foreground_bbox(10.0, true, true, segment.trim, segment.trim);
    let trimmed = image.crop(bbox.0, bbox.1, bbox.2, bbox.3);

    // The `resize` step of the pipeline.
    let height = if segment.is_bold {
        (segment.height as f64 * 1.13) as i64
    } else {
        segment.height
    };
    if height <= 0 || trimmed.height == 0 {
        return Ok(trimmed);
    }
    let factor = height as f64 / trimmed.height as f64;
    let width = (trimmed.width as f64 * factor) as u32;
    if width == 0 {
        return Ok(trimmed);
    }
    Ok(trimmed.resize(width, height as u32))
}

/// Renders the text of a segment.
fn render_text_segment(segment: &TextSegment, resources: &Resources) -> Result<Img, String> {
    let font = crate::engine::fonts::load_font(segment.font_path.as_deref(), &resources.fonts_dir)?;
    let color = parse_color(&segment.color)?;
    let text = match &segment.text {
        Some(text) if !text.is_empty() => text.clone(),
        _ => " ".to_string(),
    };
    Ok(crate::engine::fonts::render_text(&text, &font, color))
}

/// `multi_rich_text` — renders several text blocks and concatenates them.
pub fn multi_rich_text(context: &mut PipelineContext, resources: &Resources) -> Result<(), String> {
    let segments = context
        .get("text_segments")
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();
    let text_alignment = context.get_str("text_alignment");
    let text_spacing = context.get_int("text_spacing", 0);
    let height = context.get_int("height", 100);

    let mut images: Buffer = Vec::new();
    for value in &segments {
        let mut segment = TextSegment::from_json(value);
        segment.height = height;
        let image = render_segment(&segment, resources)?;
        images.push(Arc::new(image));
    }

    // The `concat` merger of the pipeline.
    let mut node = serde_json::Map::new();
    node.insert(
        "processor_name".to_string(),
        Json::String("concat".to_string()),
    );
    if let Some(alignment) = text_alignment {
        node.insert("alignment".to_string(), Json::String(alignment));
    }
    node.insert("spacing".to_string(), Json::from(text_spacing));

    let result = start_process(
        vec![Json::Object(node)],
        None,
        None,
        Some(images),
        Some(90),
        Some(2),
        resources,
    )?;

    context.update_buffer(vec![Arc::new(result)]);
    Ok(())
}

/// `image` — loads one or more images from the disk.
pub fn image(context: &mut PipelineContext) -> Result<(), String> {
    let buffer: Buffer = match context.get("path") {
        Some(Json::String(path)) => vec![Arc::new(crate::engine::io::load_image(std::path::Path::new(
            path,
        ))?)],
        Some(Json::Array(paths)) => {
            let mut buffer: Buffer = Vec::new();
            for path in paths {
                if let Some(path) = path.as_str() {
                    buffer.push(Arc::new(crate::engine::io::load_image(std::path::Path::new(
                        path,
                    ))?));
                }
            }
            buffer
        }
        _ => Vec::new(),
    };
    context.update_buffer(buffer);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn draws_a_horizontal_gradient() {
        let image = draw_gradient(
            4,
            1,
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            Direction::Horizontal,
            InterpolateMethod::Linear,
        );
        assert_eq!(image.pixel(0, 0), [0, 0, 0, 255]);
        assert_eq!(image.pixel(3, 0), [255, 255, 255, 255]);
    }

    #[test]
    fn reads_segments() {
        let segment = TextSegment::from_json(&json!({
            "text": "hello",
            "height": 42,
            "is_bold": true,
            "trim": true,
        }));
        assert_eq!(segment.text.as_deref(), Some("hello"));
        assert_eq!(segment.height, 42);
        assert!(segment.is_bold);
        assert!(segment.trim);
    }
}

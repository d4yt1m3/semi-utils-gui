//! The mergers — the Rust port of `processor/mergers.py`.

use std::sync::Arc;

use serde_json::Value as Json;

use crate::engine::color::Rgba;
use crate::engine::filters::{get_alignment, Alignment};
use crate::engine::generators::Direction;
use crate::engine::image::Img;
use crate::engine::pipeline::PipelineContext;

/// The smallest image (in pixels) that is rendered on the GPU.
///
/// Smaller images are faster on the CPU — the transfer to the GPU and back
/// would dominate the runtime.
pub const MIN_GPU_PIXELS: u64 = 2_000_000;

/// A layer passed into the fused `alignment + crop` merger.
#[derive(Clone)]
pub enum AlignedLayer {
    Concrete(Arc<Img>),
    /// Represents a deferred `resize(scale)` layer that has not yet been materialized
    /// into an 800MB intermediate buffer.
    VirtualScaled {
        src: Arc<Img>,
        scale: f64,
        virtual_width: u32,
        virtual_height: u32,
    },
}

/// The plan of the fused `alignment + crop` step.
///
/// The plan is shared by the CPU engine and the GPU backend, therefore both
/// produce exactly the same picture.
#[derive(Clone)]
pub struct AlignmentPlan {
    /// The width of the canvas.
    pub out_w: u32,
    /// The height of the canvas.
    pub out_h: u32,
    /// The colour of the canvas (only used when a layer does not cover it).
    pub background: Rgba,
    /// The layers (sorted by their weight).
    pub layers: Vec<AlignedLayer>,
    /// The position of every layer inside the canvas.
    pub positions: Vec<(i64, i64)>,
}

impl AlignedLayer {
    pub fn width(&self) -> u32 {
        match self {
            AlignedLayer::Concrete(img) => img.width,
            AlignedLayer::VirtualScaled { virtual_width, .. } => *virtual_width,
        }
    }

    pub fn height(&self) -> u32 {
        match self {
            AlignedLayer::Concrete(img) => img.height,
            AlignedLayer::VirtualScaled { virtual_height, .. } => *virtual_height,
        }
    }
}

/// Fused execution of `[optional virtual resize] -> alignment -> crop`.
///
/// Allocates ONLY the final cropped canvas (`crop_w x crop_h`) and renders
/// virtual scaled background layers directly into the crop viewport using
/// `fast_image_resize::ResizeOptions::crop`, completely eliminating the
/// 814 MB intermediate resize & alignment buffers.
///
/// When the GPU acceleration is switched on the very same plan is executed
/// by the compute shaders of [`crate::engine::gpu`]; the GPU produces the
/// same pixels as the CPU engine.
pub fn alignment_fused_with_crop(
    layers: Vec<AlignedLayer>,
    align_ctx: &PipelineContext,
    crop_ctx: &PipelineContext,
) -> Result<Img, String> {
    if layers.is_empty() {
        return Ok(Img::new(0, 0, [0, 0, 0, 0]));
    }

    let plan = build_alignment_plan(layers, align_ctx, crop_ctx)?;

    if plan.out_w == 0 || plan.out_h == 0 {
        return Ok(Img::new(plan.out_w, plan.out_h, [0, 0, 0, 0]));
    }

    // The GPU path (the CPU engine is used when the GPU cannot do the job).
    // Small images are faster on the CPU — the transfer to the GPU and back
    // would dominate the runtime.
    let pixels = u64::from(plan.out_w) * u64::from(plan.out_h);
    if crate::engine::gpu::is_gpu_enabled() && pixels >= MIN_GPU_PIXELS {
        if let Some(image) = crate::engine::gpu::fused_alignment_crop(&plan) {
            return Ok(image);
        }
        crate::engine::gpu::count_fallback();
        log::info!("GPU 无法处理该图层组合, 回退到 CPU 引擎");
    }

    Ok(render_alignment_plan(&plan))
}

/// Computes the layout of the fused `alignment + crop` step.
fn build_alignment_plan(
    layers: Vec<AlignedLayer>,
    align_ctx: &PipelineContext,
    crop_ctx: &PipelineContext,
) -> Result<AlignmentPlan, String> {
    let horizontal = get_alignment(align_ctx, "horizontal_alignment", Alignment::Center);
    let vertical = get_alignment(align_ctx, "vertical_alignment", Alignment::Center);
    let background = align_ctx.get_color("background", [255, 255, 255, 0])?;
    let offsets = parse_pairs(align_ctx.get_str("offsets").as_deref())?;
    let weights = parse_numbers(align_ctx.get_str("weights").as_deref())?;

    let max_width = layers.iter().map(|l| l.width() as i64).max().unwrap_or(0);
    let max_height = layers.iter().map(|l| l.height() as i64).max().unwrap_or(0);

    // Compute exact crop viewport on the virtual (max_width x max_height) alignment canvas.
    let mut crop_w = crop_ctx.get_int("width", 0);
    let mut crop_h = crop_ctx.get_int("height", 0);
    let crop_offset = crate::engine::filters::parse_offset(crop_ctx.get_str("offset").as_deref())?;

    if crop_w <= 0 {
        crop_w = max_width;
    }
    if crop_h <= 0 {
        crop_h = max_height;
    }

    let mut crop_left = (max_width - crop_w) / 2 + crop_offset.0;
    let mut crop_top = (max_height - crop_h) / 2 + crop_offset.1;
    crop_left = crop_left.max(0).min(max_width - crop_w);
    crop_top = crop_top.max(0).min(max_height - crop_h);

    let out_w = crop_w.max(0) as u32;
    let out_h = crop_h.max(0) as u32;

    // Sort layers by weight (the offsets are indexed AFTER the sorting!).
    let mut sorted = layers;
    if !weights.is_empty() {
        let mut pairs: Vec<(f64, AlignedLayer)> = sorted
            .into_iter()
            .enumerate()
            .map(|(index, layer)| (weights.get(index).copied().unwrap_or(0.0), layer))
            .collect();
        pairs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        sorted = pairs.into_iter().map(|(_, layer)| layer).collect();
    }

    // The position of every layer inside the crop viewport.
    let mut positions = Vec::with_capacity(sorted.len());
    for (index, layer) in sorted.iter().enumerate() {
        let (offset_x, offset_y) = offsets.get(index).copied().unwrap_or((0, 0));
        let lw = layer.width() as i64;
        let lh = layer.height() as i64;

        let mut x = horizontal.offset(lw, max_width) - offset_x;
        let mut y = vertical.offset(lh, max_height) - offset_y;
        x = x.clamp(-lw, max_width);
        y = y.clamp(-lh, max_height);

        positions.push((x - crop_left, y - crop_top));
    }

    Ok(AlignmentPlan {
        out_w,
        out_h,
        background,
        layers: sorted,
        positions,
    })
}

/// Renders the plan with the pure CPU engine.
fn render_alignment_plan(plan: &AlignmentPlan) -> Img {
    let out_w = plan.out_w;
    let out_h = plan.out_h;
    let crop_w = out_w as i64;
    let crop_h = out_h as i64;

    let mut canvas: Option<Img> = None;

    for (index, layer) in plan.layers.iter().enumerate() {
        let (rel_x, rel_y) = plan.positions[index];

        match layer {
            AlignedLayer::VirtualScaled {
                src,
                scale,
                virtual_width,
                virtual_height,
            } => {
                // Check if this scaled layer completely covers the crop viewport (the 99% case
                // for background blur templates!) so we can materialize it directly AS the canvas!
                let covers_viewport = rel_x <= 0
                    && rel_y <= 0
                    && rel_x + (*virtual_width as i64) >= crop_w
                    && rel_y + (*virtual_height as i64) >= crop_h;

                if canvas.is_none() && covers_viewport && src.is_opaque() {
                    let src_l = (-rel_x) as f64 / *scale;
                    let src_t = (-rel_y) as f64 / *scale;
                    let src_w = (crop_w as f64) / *scale;
                    let src_h = (crop_h as f64) / *scale;
                    canvas = Some(src.resize_crop_bilinear(src_l, src_t, src_w, src_h, out_w, out_h));
                } else {
                    // Intersect layer with crop viewport and materialize only the visible sub-region.
                    let ix0 = rel_x.max(0);
                    let iy0 = rel_y.max(0);
                    let ix1 = (rel_x + *virtual_width as i64).min(crop_w);
                    let iy1 = (rel_y + *virtual_height as i64).min(crop_h);
                    if ix0 < ix1 && iy0 < iy1 {
                        let vis_w = (ix1 - ix0) as u32;
                        let vis_h = (iy1 - iy0) as u32;
                        let src_l = (ix0 - rel_x) as f64 / *scale;
                        let src_t = (iy0 - rel_y) as f64 / *scale;
                        let src_w = (vis_w as f64) / *scale;
                        let src_h = (vis_h as f64) / *scale;
                        let sub = src.resize_crop_bilinear(src_l, src_t, src_w, src_h, vis_w, vis_h);
                        let target = canvas.get_or_insert_with(|| Img::new(out_w, out_h, plan.background));
                        if sub.is_opaque() {
                            target.paste(&sub, ix0, iy0);
                        } else {
                            target.paste_masked(&sub, ix0, iy0);
                        }
                    }
                }
            }
            AlignedLayer::Concrete(img) => {
                if canvas.is_none()
                    && rel_x == 0
                    && rel_y == 0
                    && img.width == out_w
                    && img.height == out_h
                    && img.is_opaque()
                {
                    canvas = Some((**img).clone());
                } else {
                    let target = canvas.get_or_insert_with(|| Img::new(out_w, out_h, plan.background));
                    if img.is_opaque() {
                        target.paste(img, rel_x, rel_y);
                    } else {
                        target.paste_masked(img, rel_x, rel_y);
                    }
                }
            }
        }
    }

    canvas.unwrap_or_else(|| Img::new(out_w, out_h, plan.background))
}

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

    let mut canvas: Option<Img> = None;

    for (index, image) in buffer.iter().enumerate() {
        let (offset_x, offset_y) = offsets.get(index).copied().unwrap_or((0, 0));
        let offset_x = -offset_x;
        let offset_y = -offset_y;

        let mut x = horizontal.offset(image.width as i64, max_width) + offset_x;
        let mut y = vertical.offset(image.height as i64, max_height) + offset_y;

        x = x.clamp(-(image.width as i64), max_width);
        y = y.clamp(-(image.height as i64), max_height);

        if canvas.is_none()
            && x == 0
            && y == 0
            && image.width as i64 == max_width
            && image.height as i64 == max_height
            && image.is_opaque()
        {
            canvas = Some((**image).clone());
        } else {
            let target = canvas.get_or_insert_with(|| {
                Img::new(max_width.max(0) as u32, max_height.max(0) as u32, background)
            });
            if image.is_opaque() {
                target.paste(image, x, y);
            } else {
                target.paste_masked(image, x, y);
            }
        }
    }

    let canvas = canvas.unwrap_or_else(|| {
        Img::new(max_width.max(0) as u32, max_height.max(0) as u32, background)
    });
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

//! The processor registry.
//!
//! Every processor of the Python implementation (`processor/filters.py`,
//! `processor/generators.py` and `processor/mergers.py`) is implemented here.

use crate::engine::pipeline::{Buffer, PipelineContext};
use crate::engine::Resources;

/// The category of a processor (`filter`, `generator` or `merger`).
pub fn category(name: &str) -> &'static str {
    match name {
        "blur" | "resize" | "trim" | "margin" | "margin_with_ratio" | "watermark"
        | "watermark_with_timestamp" | "rounded_corner" | "shadow" | "crop" | "canvas_fit"
        | "film_frame" | "glass_card" | "magazine_sidebar" | "signature" | "monochrome"
        | "scanlines" | "glitch" | "grain" | "glow" | "torn_edge" | "vignette"
        | "camera_body" => "filter",
        "solid_color" | "gradient_color" | "rich_text" | "multi_rich_text" | "image"
        | "color_palette" => "generator",
        "alignment" | "concat" => "merger",
        _ => "unknown",
    }
}

/// Runs a single processor.
pub fn run(
    name: &str,
    context: &mut PipelineContext,
    resources: &Resources,
    original: &Buffer,
) -> Result<(), String> {
    match name {
        "blur" => crate::engine::filters::blur(context),
        "resize" => crate::engine::filters::resize(context),
        "trim" => crate::engine::filters::trim(context),
        "margin" => crate::engine::filters::margin(context),
        "margin_with_ratio" => crate::engine::filters::margin_with_ratio(context),
        "watermark" => crate::engine::filters::watermark(context, resources),
        "watermark_with_timestamp" => {
            crate::engine::filters::watermark_with_timestamp(context, resources)
        }
        "rounded_corner" => crate::engine::filters::rounded_corner(context),
        "shadow" => crate::engine::filters::shadow(context),
        "crop" => crate::engine::filters::crop(context),
        "canvas_fit" => crate::engine::filters::canvas_fit(context, original),
        "film_frame" => crate::engine::filters::film_frame(context, resources),
        "glass_card" => crate::engine::filters::glass_card(context, resources),
        "magazine_sidebar" => crate::engine::filters::magazine_sidebar(context, resources),
        "signature" => crate::engine::filters::signature(context, resources),
        "monochrome" => crate::engine::filters::monochrome(context),
        "scanlines" => crate::engine::filters::scanlines(context),
        "glitch" => crate::engine::filters::glitch(context),
        "grain" => crate::engine::filters::grain(context),
        "glow" => crate::engine::filters::glow(context),
        "torn_edge" => crate::engine::filters::torn_edge(context),
        "vignette" => crate::engine::filters::vignette(context),
        "camera_body" => crate::engine::filters::camera_body(context, resources),
        "solid_color" => crate::engine::generators::solid_color(context),
        "gradient_color" => crate::engine::generators::gradient_color(context),
        "rich_text" => crate::engine::generators::rich_text(context, resources),
        "multi_rich_text" => crate::engine::generators::multi_rich_text(context, resources),
        "image" => crate::engine::generators::image(context),
        "color_palette" => crate::engine::generators::color_palette(context),
        "alignment" => crate::engine::mergers::alignment(context),
        "concat" => crate::engine::mergers::concat(context),
        _ => Err(format!("未知的处理器: {name}")),
    }
}

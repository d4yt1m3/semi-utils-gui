//! The processing pipeline — the Rust port of `processor.core`.
//!
//! A pipeline is a list of *nodes*; every node is a JSON object that
//! describes one processing step (`processor_name` plus its parameters).
//! The nodes are executed one after the other; the output of a node can be
//! selected explicitly with the `select` key, which references the outputs
//! of the previous steps (`0` is the input image, `k` is the output of the
//! `k - 1`th node).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Map, Value as Json};

use crate::engine::image::Img;
use crate::engine::Resources;

/// A list of images.
pub type Buffer = Vec<Arc<Img>>;

/// Per-pipeline cache of decoded input images (avoids re-decoding the same 45MP
/// JPEG when a blur background node references `buffer_path: ["{{file_path}}"]`).
type DecodeCache = Arc<std::sync::Mutex<HashMap<PathBuf, Arc<Img>>>>;

/// The state of a single processing step.
#[derive(Debug, Clone, Default)]
pub struct PipelineContext {
    config: Map<String, Json>,
    buffer: Buffer,
    buffer_loaded: bool,
    decode_cache: Option<DecodeCache>,
}

impl PipelineContext {
    /// Creates a context out of a JSON object.
    pub fn new(config: Map<String, Json>) -> PipelineContext {
        PipelineContext {
            config,
            buffer: Vec::new(),
            buffer_loaded: false,
            decode_cache: None,
        }
    }

    fn set_decode_cache(&mut self, cache: DecodeCache) {
        self.decode_cache = Some(cache);
    }

    /// Reads a value (`None` when the key is missing or the value is `null`).
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self.config.get(key) {
            None | Some(Json::Null) => None,
            Some(value) => Some(value),
        }
    }

    /// `true` when the key exists (even if the value is `null`).
    pub fn contains(&self, key: &str) -> bool {
        self.config.contains_key(key)
    }

    /// Reads a string value.
    pub fn get_str(&self, key: &str) -> Option<String> {
        match self.get(key)? {
            Json::String(text) => Some(text.clone()),
            Json::Number(number) => Some(number.to_string()),
            Json::Bool(value) => Some(value.to_string()),
            _ => None,
        }
    }

    /// Reads an integer value.
    pub fn get_int(&self, key: &str, default: i64) -> i64 {
        match self.get(key) {
            Some(Json::Number(number)) => number
                .as_i64()
                .or_else(|| number.as_f64().map(|value| value as i64))
                .unwrap_or(default),
            Some(Json::String(text)) => text
                .trim()
                .parse::<f64>()
                .map(|value| value as i64)
                .unwrap_or(default),
            Some(Json::Bool(value)) => i64::from(*value),
            _ => default,
        }
    }

    /// Reads a float value.
    pub fn get_float(&self, key: &str, default: f64) -> f64 {
        match self.get(key) {
            Some(Json::Number(number)) => number.as_f64().unwrap_or(default),
            Some(Json::String(text)) => text.trim().parse::<f64>().unwrap_or(default),
            _ => default,
        }
    }

    /// Reads a boolean value.
    pub fn get_bool(&self, key: &str, default: bool) -> bool {
        match self.get(key) {
            Some(Json::Bool(value)) => *value,
            Some(Json::Number(number)) => number.as_f64().map(|value| value != 0.0).unwrap_or(default),
            Some(Json::String(text)) => !text.is_empty() && text != "false" && text != "0",
            _ => default,
        }
    }

    /// Reads a colour.
    pub fn get_color(&self, key: &str, default: crate::engine::color::Rgba) -> Result<crate::engine::color::Rgba, String> {
        match self.get(key) {
            Some(value) => crate::engine::color::parse_color(value),
            None => Ok(default),
        }
    }

    /// Reads the EXIF data of the node.
    pub fn get_exif(&self) -> Json {
        self.get("exif").cloned().unwrap_or(Json::Object(Map::new()))
    }

    /// The name of the processor of the node.
    pub fn processor_name(&self) -> String {
        self.get_str("processor_name").unwrap_or_default()
    }

    /// Writes a value.
    pub fn set(&mut self, key: &str, value: Json) {
        self.config.insert(key.to_string(), value);
    }

    /// The raw configuration of the node.
    pub fn config(&self) -> &Map<String, Json> {
        &self.config
    }

    /// Replaces the buffer of the node.
    ///
    /// Like the Python implementation this does *not* mark the buffer as
    /// loaded: a node that references files (`buffer_path`) always loads them
    /// again.
    pub fn update_buffer(&mut self, buffer: Buffer) {
        self.buffer = buffer;
    }

    /// Marks the buffer as loaded (used for the initial buffer).
    pub fn set_buffer_loaded(&mut self) {
        self.buffer_loaded = true;
    }

    /// Returns the images of the node.
    ///
    /// When the node references files (`buffer_path`) they are loaded lazily
    /// (with per-pipeline deduplication so the same 45MP input photo is never
    /// decoded twice from disk).
    pub fn get_buffer(&mut self) -> Result<Buffer, String> {
        if !self.buffer_loaded {
            if let Some(paths) = self.buffer_paths() {
                let mut buffer: Buffer = Vec::new();
                for path in paths {
                    let key = std::fs::canonicalize(&path).unwrap_or_else(|_| PathBuf::from(&path));
                    let cached = self.decode_cache.as_ref().and_then(|c| {
                        c.lock().ok().and_then(|map| map.get(&key).cloned())
                    });
                    let img = if let Some(hit) = cached {
                        hit
                    } else {
                        let loaded = Arc::new(crate::engine::io::load_image(std::path::Path::new(&path))?);
                        if let Some(c) = &self.decode_cache {
                            if let Ok(mut map) = c.lock() {
                                map.insert(key, Arc::clone(&loaded));
                            }
                        }
                        loaded
                    };
                    buffer.push(img);
                }
                self.buffer = buffer;
                self.buffer_loaded = true;
            }
        }
        Ok(self.buffer.clone())
    }

    /// The list of files referenced by the node.
    fn buffer_paths(&self) -> Option<Vec<String>> {
        match self.get("buffer_path")? {
            Json::String(path) => Some(vec![path.clone()]),
            Json::Array(items) => {
                let mut paths = Vec::new();
                for item in items {
                    match item {
                        Json::String(path) => paths.push(path.clone()),
                        _ => return None,
                    }
                }
                if paths.is_empty() {
                    None
                } else {
                    Some(paths)
                }
            }
            _ => None,
        }
    }
}

/// Runs the pipeline.
///
/// The behaviour matches `processor.core.start_process`.
pub fn start_process(
    nodes: Vec<Json>,
    input_path: Option<&str>,
    output_path: Option<&str>,
    initial_buffer: Option<Buffer>,
    quality: Option<u8>,
    subsampling: Option<u8>,
    resources: &Resources,
) -> Result<Img, String> {
    if nodes.is_empty() {
        return Err("模板没有定义任何处理器".to_string());
    }

    let decode_cache: DecodeCache = Arc::new(std::sync::Mutex::new(HashMap::new()));
    let mut contexts: Vec<PipelineContext> = nodes
        .iter()
        .map(|node| {
            let config = node.as_object().cloned().unwrap_or_default();
            let mut ctx = PipelineContext::new(config);
            ctx.set_decode_cache(Arc::clone(&decode_cache));
            ctx
        })
        .collect();

    // The initial buffer.
    if let Some(buffer) = initial_buffer {
        contexts[0].update_buffer(buffer);
        contexts[0].set_buffer_loaded();
    } else if let Some(path) = input_path {
        contexts[0].set("buffer_path", Json::Array(vec![Json::String(path.to_string())]));
    }

    // Fill the EXIF data.
    if let Some(path) = input_path {
        let exif = crate::engine::exif::read_exif(std::path::Path::new(path));
        let exif = Json::Object(
            exif.into_iter()
                .map(|(key, value)| (key, Json::String(value)))
                .collect(),
        );
        for context in contexts.iter_mut() {
            if !context.contains("exif") {
                context.set("exif", exif.clone());
            }
        }
    }

    let mut output = contexts[0].get_buffer()?;
    let mut all_buffer: Vec<Buffer> = vec![output.clone()];
    let mut last_merger_idx: i64 = -1;

    // Precompute which `all_buffer[k]` slots are referenced by later `select` expressions
    // so peephole fusion only skips intermediates that are provably dead afterward.
    let select_refs: Vec<Option<Vec<i64>>> = contexts
        .iter()
        .map(|ctx| ctx.get("select").and_then(|raw| parse_select(raw).ok()))
        .collect();
    let is_selected_after = |buf_idx: i64, after_node: usize| -> bool {
        for j in (after_node + 1)..select_refs.len() {
            if let Some(refs) = &select_refs[j] {
                if refs.contains(&buf_idx) {
                    return true;
                }
            }
        }
        false
    };

    let mut index = 0usize;
    while index < contexts.len() {
        let name = contexts[index].processor_name();
        if name.is_empty() {
            return Err(format!("第 {} 个处理器缺少 processor_name", index + 1));
        }

        // Peephole Fusion B: `resize(scale > 1) -> alignment -> crop`
        // Eliminates the 814 MB intermediate resize buffer AND the 814 MB alignment canvas!
        if name == "resize"
            && index + 2 < contexts.len()
            && contexts[index + 1].processor_name() == "alignment"
            && !contexts[index + 1].contains("inset_vh")
            && contexts[index + 2].processor_name() == "crop"
            && !contexts[index].contains("select")
            && !contexts[index].contains("buffer_path")
            && !contexts[index + 2].contains("select")
            && !contexts[index + 2].contains("buffer_path")
            && output.len() == 1
            && !is_selected_after((index + 1) as i64, index + 1)
            && !is_selected_after((index + 2) as i64, index + 2)
        {
            let w_param = contexts[index].get_int("width", 0);
            let h_param = contexts[index].get_int("height", 0);
            let scale = parse_scale_param(contexts[index].get("scale"));
            if w_param == 0 && h_param == 0 && scale > 1.0 {
                let src_img = Arc::clone(&output[0]);
                let virtual_w = (src_img.width as f64 * scale) as u32;
                let virtual_h = (src_img.height as f64 * scale) as u32;
                let resize_buf_idx = (index + 1) as i64;

                let virtual_layer = crate::engine::mergers::AlignedLayer::VirtualScaled {
                    src: src_img,
                    scale,
                    virtual_width: virtual_w,
                    virtual_height: virtual_h,
                };

                // Collect layers for `alignment` at `index + 1`
                let layers = collect_aligned_layers(
                    &contexts[index + 1],
                    &all_buffer,
                    last_merger_idx,
                    index + 1,
                    Some((resize_buf_idx, virtual_layer)),
                )?;
                let fused = crate::engine::mergers::alignment_fused_with_crop(
                    layers,
                    &contexts[index + 1],
                    &contexts[index + 2],
                )?;
                let fused_buf = vec![Arc::new(fused)];
                all_buffer.push(Vec::new()); // placeholder for skipped resize
                all_buffer.push(Vec::new()); // placeholder for skipped alignment
                all_buffer.push(fused_buf.clone());
                output = fused_buf;
                last_merger_idx = (index + 1) as i64;
                index += 3;
                continue;
            }
        }

        // Peephole Fusion A: `alignment -> crop`
        if name == "alignment"
            && !contexts[index].contains("inset_vh")
            && index + 1 < contexts.len()
            && contexts[index + 1].processor_name() == "crop"
            && !contexts[index + 1].contains("select")
            && !contexts[index + 1].contains("buffer_path")
            && !is_selected_after((index + 1) as i64, index + 1)
        {
            let layers = collect_aligned_layers(
                &contexts[index],
                &all_buffer,
                last_merger_idx,
                index,
                None,
            )?;
            let fused = crate::engine::mergers::alignment_fused_with_crop(
                layers,
                &contexts[index],
                &contexts[index + 1],
            )?;
            let fused_buf = vec![Arc::new(fused)];
            all_buffer.push(Vec::new()); // placeholder for skipped alignment
            all_buffer.push(fused_buf.clone());
            output = fused_buf;
            last_merger_idx = index as i64;
            index += 2;
            continue;
        }

        let category = crate::engine::processors::category(&name);
        let context = &mut contexts[index];

        if let Some(raw) = context.get("select").cloned() {
            let indexes = parse_select(&raw)?;
            let mut flattened: Buffer = Vec::new();
            for sel_idx in indexes {
                let buffer = all_buffer.get(sel_idx as usize).ok_or_else(|| {
                    format!("select 索引 {sel_idx} 超出范围 (共 {} 个缓冲区)", all_buffer.len())
                })?;
                flattened.extend(buffer.iter().cloned());
            }
            context.update_buffer(flattened);
        } else if category != "merger" {
            context.update_buffer(output.clone());
        } else {
            let start = (last_merger_idx + 1) as usize;
            let end = (index + 1).min(all_buffer.len());
            let mut flattened: Buffer = Vec::new();
            if start <= end {
                for buffer in &all_buffer[start..end] {
                    flattened.extend(buffer.iter().cloned());
                }
            }
            context.update_buffer(flattened);
            last_merger_idx = index as i64;
        }

        crate::engine::processors::run(&name, context, resources, &all_buffer[0])?;
        output = context.get_buffer()?;
        all_buffer.push(output.clone());
        index += 1;
    }

    let result = output
        .first()
        .cloned()
        .ok_or_else(|| "处理管道没有产生任何图片".to_string())?;

    if let Some(path) = output_path {
        let bytes = result.encode_jpeg(quality.unwrap_or(90), subsampling.unwrap_or(2))?;
        crate::engine::io::write_atomic(std::path::Path::new(path), &bytes)?;
        log::info!("已生成新图片: {path}");
    }

    // Drop pipeline references so we can unwrap the final 92MP image with zero copy!
    drop(output);
    drop(all_buffer);
    drop(contexts);
    Ok(Arc::try_unwrap(result).unwrap_or_else(|arc| (*arc).clone()))
}

/// Parses the `scale` parameter of a `resize` node.
fn parse_scale_param(value: Option<&Json>) -> f64 {
    match value {
        Some(Json::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Json::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Collects concrete and optional virtual-scaled layers for a fused `alignment` node.
fn collect_aligned_layers(
    align_ctx: &PipelineContext,
    all_buffer: &[Buffer],
    last_merger_idx: i64,
    align_node_idx: usize,
    virtual_slot: Option<(i64, crate::engine::mergers::AlignedLayer)>,
) -> Result<Vec<crate::engine::mergers::AlignedLayer>, String> {
    use crate::engine::mergers::AlignedLayer;
    let mut layers = Vec::new();

    if let Some(raw) = align_ctx.get("select") {
        let indexes = parse_select(raw)?;
        for sel_idx in indexes {
            if let Some((v_idx, ref v_layer)) = virtual_slot {
                if sel_idx == v_idx {
                    layers.push(v_layer.clone());
                    continue;
                }
            }
            let buffer = all_buffer.get(sel_idx as usize).ok_or_else(|| {
                format!("select 索引 {sel_idx} 超出范围 (共 {} 个缓冲区)", all_buffer.len())
            })?;
            for img in buffer {
                layers.push(AlignedLayer::Concrete(Arc::clone(img)));
            }
        }
    } else {
        let start = (last_merger_idx + 1) as usize;
        let end = align_node_idx + 1;
        for buf_idx in start..end {
            if let Some((v_idx, ref v_layer)) = virtual_slot {
                if buf_idx as i64 == v_idx {
                    layers.push(v_layer.clone());
                    continue;
                }
            }
            if let Some(buffer) = all_buffer.get(buf_idx) {
                for img in buffer {
                    layers.push(AlignedLayer::Concrete(Arc::clone(img)));
                }
            }
        }
    }

    Ok(layers)
}

/// Parses the `select` value of a node.
fn parse_select(value: &Json) -> Result<Vec<i64>, String> {
    let parsed = match value {
        Json::Array(_) => value.clone(),
        Json::String(text) => serde_json::from_str::<Json>(text)
            .map_err(|err| format!("无法解析 select: {err}"))?,
        _ => return Err("select 必须是数组或 JSON 字符串".to_string()),
    };
    let array = parsed
        .as_array()
        .ok_or_else(|| "select 必须是数组".to_string())?;
    let mut indexes = Vec::new();
    for item in array {
        let value = item
            .as_i64()
            .or_else(|| item.as_str().and_then(|text| text.trim().parse::<i64>().ok()))
            .ok_or_else(|| format!("select 索引无效: {item}"))?;
        indexes.push(value);
    }
    Ok(indexes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn resources() -> Resources {
        Resources {
            data_dir: std::path::PathBuf::from("."),
            resource_dir: std::path::PathBuf::from("."),
            templates_dir: std::path::PathBuf::from("."),
            fonts_dir: std::path::PathBuf::from("."),
            logos_dir: std::path::PathBuf::from("."),
            signatures_dir: std::path::PathBuf::from("."),
            postcard_emblems_dir: std::path::PathBuf::from("."),
            cache_dir: std::path::PathBuf::from("."),
            config_path: std::path::PathBuf::from("config.ini"),
        }
    }

    #[test]
    fn reads_context_values() {
        let context = PipelineContext::new(
            json!({"width": "42", "color": null, "flag": true})
                .as_object()
                .cloned()
                .unwrap(),
        );
        assert_eq!(context.get_int("width", 0), 42);
        assert_eq!(context.get_int("color", 7), 7);
        assert!(context.get_bool("flag", false));
        assert!(context.get("color").is_none());
        assert!(context.contains("color"));
    }

    #[test]
    fn runs_a_solid_colour_pipeline() {
        let nodes = vec![json!({
            "processor_name": "solid_color",
            "width": 20,
            "height": 10,
            "color": "red",
        })];
        let image = start_process(nodes, None, None, None, Some(90), Some(2), &resources()).unwrap();
        assert_eq!((image.width, image.height), (20, 10));
        assert_eq!(image.pixel(0, 0), [255, 0, 0, 255]);
    }
}

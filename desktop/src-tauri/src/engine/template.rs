//! The Jinja2 compatible template engine.
//!
//! `minijinja` is used to render the templates; the three helpers of
//! `core.jinja2renders` (`vw`, `vh` and `auto_logo`) are registered as
//! globals and the Python string methods that `minijinja` does not implement
//! (`partition`, `replace`, `split`, ...) are added through
//! `set_unknown_method_callback`.
//!
//! This way the nine built-in templates work *unchanged*.

use std::path::Path;

pub use minijinja::Environment;

use minijinja::{Error, ErrorKind, State, Value};
use serde_json::Value as Json;

use crate::engine::Resources;

/// Builds the template environment.
pub fn build_environment(resources: &Resources) -> Environment<'static> {
    let mut environment = Environment::new();
    environment.set_unknown_method_callback(|_state, value, method, args| {
        python_string_method(value, method, args)
    });

    environment.add_function("vw", |state: &State, percent: f64| -> i64 {
        let width = exif_number(state, "ImageWidth");
        (width as f64 * percent / 100.0) as i64
    });
    environment.add_function("vh", |state: &State, percent: f64| -> i64 {
        let height = exif_number(state, "ImageHeight");
        (height as f64 * percent / 100.0) as i64
    });

    let logos_dir = resources.logos_dir.clone();
    environment.add_function("auto_logo", move |state: &State, brand: Option<String>| -> Value {
        match auto_logo(state, &logos_dir, brand.as_deref()) {
            Some(path) => Value::from(path),
            // Jinja2 would render `None` as "None"; an empty string keeps the
            // templates working when no logo matches the camera.
            None => Value::from(""),
        }
    });

    environment
}

/// Renders a template.
pub fn render(
    environment: &Environment<'_>,
    content: &str,
    context: &Json,
) -> Result<String, String> {
    let template = environment
        .template_from_str(content)
        .map_err(|err| format!("模板语法错误: {err}"))?;
    let context = json_to_minijinja(context);
    template
        .render(context)
        .map_err(|err| format!("模板渲染失败: {err}"))
}

/// Reads a numeric EXIF value out of the template context.
fn exif_number(state: &State, key: &str) -> i64 {
    let Some(exif) = state.lookup("exif") else {
        return 0;
    };
    if exif.is_undefined() {
        return 0;
    }
    let value = exif.get_attr(key).unwrap_or(Value::UNDEFINED);
    if value.is_undefined() {
        return 0;
    }
    match value.as_i64() {
        Some(number) => number,
        None => value
            .as_str()
            .and_then(|text| text.trim().parse::<f64>().ok())
            .map(|number| number as i64)
            .unwrap_or(0),
    }
}

/// The `auto_logo()` helper of `core.jinja2renders`.
fn auto_logo(state: &State, logos_dir: &Path, brand: Option<&str>) -> Option<String> {
    let make = state
        .lookup("exif")
        .and_then(|exif| exif.get_attr("Make").ok())
        .filter(|value| !value.is_undefined())
        .and_then(|value| value.as_str().map(|text| text.to_string()));

    let brand = brand
        .map(|value| value.to_string())
        .or(make)
        .unwrap_or_else(|| "default".to_string())
        .to_lowercase();

    if !logos_dir.is_dir() {
        return None;
    }

    let mut entries: Vec<_> = std::fs::read_dir(logos_dir)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    // The Python implementation relies on the (arbitrary) order of
    // `iterdir()`; sorting keeps the result reproducible.
    entries.sort();

    for path in entries {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(extension.as_str(), "png" | "jpg" | "jpeg") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if brand.contains(&stem) {
            let absolute = std::fs::canonicalize(&path).unwrap_or(path);
            return Some(absolute.to_string_lossy().replace('\\', "/"));
        }
    }

    None
}

/// Implements the Python string methods that `minijinja` does not know.
fn python_string_method(value: &Value, method: &str, args: &[Value]) -> Result<Value, Error> {
    let Some(text) = value.as_str() else {
        return Err(Error::new(
            ErrorKind::UnknownMethod,
            format!("{} has no method named {method}", value.kind()),
        ));
    };

    let first_arg = args.first().and_then(|value| value.as_str()).unwrap_or("");

    let result: Value = match method {
        "partition" => {
            let (before, after) = match text.find(first_arg) {
                Some(position) => (
                    &text[..position],
                    &text[position + first_arg.len()..],
                ),
                None => ("", text),
            };
            Value::from(vec![
                Value::from(before),
                Value::from(first_arg),
                Value::from(after),
            ])
        }
        "rpartition" => {
            let (before, after) = match text.rfind(first_arg) {
                Some(position) => (
                    &text[..position],
                    &text[position + first_arg.len()..],
                ),
                None => (text, ""),
            };
            Value::from(vec![
                Value::from(before),
                Value::from(first_arg),
                Value::from(after),
            ])
        }
        "replace" => {
            let second = args.get(1).and_then(|value| value.as_str()).unwrap_or("");
            Value::from(text.replace(first_arg, second))
        }
        "split" => {
            let parts: Vec<Value> = if first_arg.is_empty() {
                text.chars().map(|c| Value::from(c.to_string())).collect()
            } else {
                text.split(first_arg).map(Value::from).collect()
            };
            Value::from(parts)
        }
        "rsplit" => {
            let parts: Vec<Value> = if first_arg.is_empty() {
                text.chars().map(|c| Value::from(c.to_string())).collect()
            } else {
                text.rsplit(first_arg).map(Value::from).collect()
            };
            Value::from(parts)
        }
        "splitlines" => {
            let parts: Vec<Value> = text.lines().map(Value::from).collect();
            Value::from(parts)
        }
        "startswith" => Value::from(text.starts_with(first_arg)),
        "endswith" => Value::from(text.ends_with(first_arg)),
        "upper" => Value::from(text.to_uppercase()),
        "lower" => Value::from(text.to_lowercase()),
        "title" => Value::from(title_case(text)),
        "capitalize" => {
            let mut characters = text.chars();
            match characters.next() {
                Some(first) => Value::from(format!(
                    "{}{}",
                    first.to_uppercase(),
                    characters.as_str().to_lowercase()
                )),
                None => Value::from(""),
            }
        }
        "strip" => Value::from(text.trim().to_string()),
        "lstrip" => Value::from(text.trim_start().to_string()),
        "rstrip" => Value::from(text.trim_end().to_string()),
        "zfill" => {
            let width = args.first().and_then(|value| value.as_i64()).unwrap_or(0) as usize;
            let padding = width.saturating_sub(text.chars().count());
            Value::from(format!("{}{}", "0".repeat(padding), text))
        }
        "count" => Value::from(
            text.matches(first_arg)
                .count() as i64,
        ),
        "find" => Value::from(
            text.find(first_arg)
                .map(|position| position as i64)
                .unwrap_or(-1),
        ),
        "rfind" => Value::from(
            text.rfind(first_arg)
                .map(|position| position as i64)
                .unwrap_or(-1),
        ),
        _ => {
            return Err(Error::new(
                ErrorKind::UnknownMethod,
                format!("{} has no method named {method}", value.kind()),
            ))
        }
    };

    Ok(result)
}

/// `str.title()` of Python.
fn title_case(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut previous_is_alphanumeric = false;
    for character in text.chars() {
        if character.is_alphanumeric() {
            if previous_is_alphanumeric {
                result.extend(character.to_lowercase());
            } else {
                result.extend(character.to_uppercase());
            }
            previous_is_alphanumeric = true;
        } else {
            result.push(character);
            previous_is_alphanumeric = false;
        }
    }
    result
}

/// Converts a JSON value into a `minijinja` value.
pub fn json_to_minijinja(value: &Json) -> Value {
    match value {
        Json::Null => Value::from(()),
        Json::Bool(value) => Value::from(*value),
        Json::Number(number) => {
            if let Some(value) = number.as_i64() {
                Value::from(value)
            } else if let Some(value) = number.as_u64() {
                Value::from(value)
            } else {
                Value::from(number.as_f64().unwrap_or(0.0))
            }
        }
        Json::String(text) => Value::from(text.clone()),
        Json::Array(items) => Value::from_object(
            items
                .iter()
                .map(json_to_minijinja)
                .collect::<Vec<Value>>(),
        ),
        Json::Object(entries) => Value::from_pairs(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), json_to_minijinja(value))),
        ),
    }
}

// ===========================================================================
// Style overrides (`worker.apply_style_overrides`)
// ===========================================================================

/// The processor name of the rounded corner filter.
const ROUNDED_CORNER: &str = "rounded_corner";
/// The processor name of the shadow filter.
const SHADOW: &str = "shadow";
/// The processor name of the blur filter.
const BLUR: &str = "blur";

/// Applies the style overrides to a rendered node list.
pub fn apply_style_overrides(
    nodes: &[Json],
    overrides: Option<&Json>,
    img_width: Option<u32>,
    img_height: Option<u32>,
) -> Vec<Json> {
    let mut result: Vec<Json> = nodes
        .iter()
        .filter(|node| node.is_object())
        .cloned()
        .collect();

    let Some(overrides) = overrides else {
        return result;
    };
    let Some(overrides) = overrides.as_object() else {
        return result;
    };
    if result.is_empty() || overrides.is_empty() {
        return result;
    }

    let width = img_width.unwrap_or(0) as i64;
    let height = img_height.unwrap_or(0) as i64;
    let radius_px = resolve_radius_px(overrides, width, height);

    // ---------- 圆角 ----------
    match flag(overrides, "enable_rounded_corner") {
        Some(false) => remove_processors(&mut result, ROUNDED_CORNER),
        Some(true) => {
            let existing = find_processors(&result, ROUNDED_CORNER);
            if existing.is_empty() {
                insert_node(
                    &mut result,
                    0,
                    json_object(&[
                        ("processor_name", Json::String(ROUNDED_CORNER.to_string())),
                        (
                            "border_radius",
                            Json::String(
                                radius_px
                                    .unwrap_or_else(|| default_radius_px(width, height))
                                    .to_string(),
                            ),
                        ),
                    ]),
                );
            } else if let Some(radius_px) = radius_px {
                for index in existing {
                    set_field(&mut result[index], "border_radius", Json::String(radius_px.to_string()));
                }
            }
        }
        None => {
            if let Some(radius_px) = radius_px {
                for index in find_processors(&result, ROUNDED_CORNER) {
                    set_field(&mut result[index], "border_radius", Json::String(radius_px.to_string()));
                }
            }
        }
    }

    // ---------- 阴影 ----------
    match flag(overrides, "enable_shadow") {
        Some(false) => remove_processors(&mut result, SHADOW),
        Some(true) if find_processors(&result, SHADOW).is_empty() => {
            let rounded = find_processors(&result, ROUNDED_CORNER);
            let insert_at = rounded.first().map(|index| index + 1).unwrap_or(0);
            insert_node(
                &mut result,
                insert_at,
                json_object(&[
                    ("processor_name", Json::String(SHADOW.to_string())),
                    ("shadow_color", Json::String("black".to_string())),
                    (
                        "shadow_radius",
                        Json::String(default_shadow_radius(width, height).to_string()),
                    ),
                ]),
            );
        }
        _ => {}
    }

    // ---------- 背景模糊 ----------
    let blur_nodes = find_processors(&result, BLUR);
    match flag(overrides, "enable_blur_bg") {
        Some(false) => {
            // The node can not be removed (the `select` indices of the other
            // nodes depend on it) — a radius of zero turns it into a no-op.
            for index in blur_nodes {
                set_field(&mut result[index], "blur_radius", Json::String("0".to_string()));
            }
        }
        Some(true) => {
            if blur_nodes.is_empty() {
                append_blur_background(&mut result, width, height);
            } else {
                for index in blur_nodes {
                    let current = result[index]
                        .get("blur_radius")
                        .and_then(|value| coerce_int(Some(value)));
                    if let Some(current) = current {
                        if current <= 0 {
                            set_field(
                                &mut result[index],
                                "blur_radius",
                                Json::String(default_blur_radius(width, height).to_string()),
                            );
                        }
                    }
                }
            }
        }
        None => {}
    }

    // ---------- 自定义文案 ----------
    if let Some(custom_text) = overrides.get("custom_text").and_then(|value| value.as_str()) {
        if !custom_text.trim().is_empty() {
            apply_custom_text(&mut result, custom_text.trim());
        }
    }

    // ---------- 社交画幅无裁切适配 (canvas_fit) ----------
    if let Some(ratio_str) = overrides.get("aspect_ratio").and_then(|value| value.as_str()) {
        let ratio_trimmed = ratio_str.trim();
        let backdrop = overrides
            .get("backdrop_mode")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        let padding_vh = overrides
            .get("canvas_padding_vh")
            .and_then(|v| v.as_f64());

        let existing_fit = find_processors(&result, "canvas_fit");
        if ratio_trimmed.is_empty() || ratio_trimmed.eq_ignore_ascii_case("original") {
            // If user explicitly chose "original" on a canvas_fit template, disable it.
            for idx in existing_fit {
                set_field(&mut result[idx], "ratio", Json::String("original".to_string()));
            }
        } else if !existing_fit.is_empty() {
            for idx in existing_fit {
                set_field(&mut result[idx], "ratio", Json::String(ratio_trimmed.to_string()));
                if let Some(ref mode) = backdrop {
                    set_field(&mut result[idx], "backdrop", Json::String(mode.clone()));
                }
                if let Some(pad) = padding_vh {
                    set_field(&mut result[idx], "padding_vh", serde_json::json!(pad));
                }
            }
        } else {
            let mode = backdrop.unwrap_or_else(|| "solid".to_string());
            let pad = padding_vh.unwrap_or(5.0);
            let mut node = json_object(&[
                ("processor_name", Json::String("canvas_fit".to_string())),
                ("ratio", Json::String(ratio_trimmed.to_string())),
                ("backdrop", Json::String(mode)),
                ("padding_vh", serde_json::json!(pad)),
            ]);
            if let Some(bg) = overrides.get("canvas_color").and_then(|v| v.as_str()) {
                set_field(&mut node, "color", Json::String(bg.to_string()));
            }
            result.push(node);
        }
    }

    result
}

/// Reads a boolean switch (`None` means "do not interfere").
fn flag(overrides: &serde_json::Map<String, Json>, key: &str) -> Option<bool> {
    match overrides.get(key) {
        None | Some(Json::Null) => None,
        Some(value) => Some(match value {
            Json::Bool(value) => *value,
            Json::Number(number) => number.as_f64().map(|value| value != 0.0).unwrap_or(false),
            Json::String(text) => !text.is_empty() && text != "false" && text != "0",
            _ => true,
        }),
    }
}

/// Converts a value into an integer (never fails).
fn coerce_int(value: Option<&Json>) -> Option<i64> {
    match value? {
        Json::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|value| value as i64)),
        Json::String(text) => text.trim().parse::<f64>().ok().map(|value| value as i64),
        Json::Bool(value) => Some(i64::from(*value)),
        _ => None,
    }
}

/// Resolves the corner radius in pixels.
fn resolve_radius_px(
    overrides: &serde_json::Map<String, Json>,
    _width: i64,
    height: i64,
) -> Option<i64> {
    if let Some(radius) = coerce_int(overrides.get("rounded_radius_px")) {
        return Some(radius.max(0));
    }
    let radius_vh = coerce_int(overrides.get("rounded_radius_vh"))? as f64;
    if height > 0 {
        Some((((height as f64) * radius_vh / 100.0) as i64).max(4))
    } else {
        Some(radius_vh.max(4.0) as i64)
    }
}

/// The default corner radius (1.5 % of the shorter edge).
fn default_radius_px(width: i64, height: i64) -> i64 {
    if width > 0 && height > 0 {
        (((width.min(height) as f64) * 0.015) as i64).max(4)
    } else {
        12
    }
}

/// The default shadow radius (3 % of the shorter edge).
fn default_shadow_radius(width: i64, height: i64) -> i64 {
    if width > 0 && height > 0 {
        (((width.min(height) as f64) * 0.03) as i64).max(12)
    } else {
        24
    }
}

/// The default blur radius (4 % of the shorter edge).
fn default_blur_radius(width: i64, height: i64) -> i64 {
    if width > 0 && height > 0 {
        (((width.min(height) as f64) * 0.04) as i64).max(6)
    } else {
        24
    }
}

/// All indices of the nodes that use the given processor.
fn find_processors(nodes: &[Json], processor_name: &str) -> Vec<usize> {
    nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            node.get("processor_name")
                .and_then(|value| value.as_str())
                .map(|value| value == processor_name)
                .unwrap_or(false)
        })
        .map(|(index, _)| index)
        .collect()
}

/// Removes every node that uses the given processor.
pub(crate) fn remove_processors(nodes: &mut Vec<Json>, processor_name: &str) {
    let mut index = 0;
    while index < nodes.len() {
        let matches = nodes[index]
            .get("processor_name")
            .and_then(|value| value.as_str())
            .map(|value| value == processor_name)
            .unwrap_or(false);
        if matches {
            remove_node(nodes, index);
            continue;
        }
        index += 1;
    }
}

/// Removes a node and fixes the `select` indices of the remaining nodes.
fn remove_node(nodes: &mut Vec<Json>, index: usize) {
    if index >= nodes.len() {
        return;
    }
    let removed = nodes.remove(index);
    let inputs = select_list(removed.get("select")).unwrap_or_else(|| vec![index as i64]);
    rewrite_selects(nodes, |value, mapped| {
        if value <= index as i64 {
            mapped.push(value);
        } else if value == index as i64 + 1 {
            // Bypass the disabled filter so consumers still receive the photo.
            mapped.extend(inputs.iter().copied());
        } else {
            mapped.push(value - 1);
        }
    });
}

/// Inserts a node and fixes the `select` indices of the existing nodes.
fn insert_node(nodes: &mut Vec<Json>, index: usize, node: Json) {
    let index = index.min(nodes.len());
    rewrite_selects(nodes, |value, mapped| {
        mapped.push(if value <= index as i64 { value } else { value + 1 });
    });
    nodes.insert(index, node);
}

/// Rewrites the `select` indices of every node.
fn rewrite_selects(nodes: &mut [Json], remap: impl Fn(i64, &mut Vec<i64>)) {
    for node in nodes.iter_mut() {
        let Some(indices) = select_list(node.get("select")) else {
            continue;
        };
        let mut mapped = Vec::new();
        for index in indices {
            remap(index, &mut mapped);
        }
        if mapped.is_empty() {
            mapped.push(0);
        }
        set_field(
            node,
            "select",
            Json::String(serde_json::to_string(&mapped).unwrap_or_else(|_| "[0]".to_string())),
        );
    }
}

/// Parses the `select` value of a node.
fn select_list(value: Option<&Json>) -> Option<Vec<i64>> {
    match value? {
        Json::Array(items) => {
            let mut values = Vec::new();
            for item in items {
                values.push(coerce_int(Some(item))?);
            }
            Some(values)
        }
        Json::String(text) => {
            let parsed: Json = serde_json::from_str(text).ok()?;
            let items = parsed.as_array()?;
            let mut values = Vec::new();
            for item in items {
                values.push(coerce_int(Some(item))?);
            }
            Some(values)
        }
        _ => None,
    }
}

/// Appends the "blurred background" tail to a node list.
fn append_blur_background(nodes: &mut Vec<Json>, width: i64, height: i64) {
    if nodes.is_empty() {
        return;
    }
    let current_output = nodes.len() as i64;
    let blur_output = current_output + 1;
    let scaled_output = current_output + 2;

    insert_node(
        nodes,
        nodes.len(),
        json_object(&[
            ("processor_name", Json::String(BLUR.to_string())),
            (
                "blur_radius",
                Json::String(default_blur_radius(width, height).to_string()),
            ),
        ]),
    );
    insert_node(
        nodes,
        nodes.len(),
        json_object(&[
            ("processor_name", Json::String("resize".to_string())),
            ("scale", Json::from(0.82)),
            ("select", Json::String(format!("[{current_output}]"))),
        ]),
    );
    insert_node(
        nodes,
        nodes.len(),
        json_object(&[
            ("processor_name", Json::String("alignment".to_string())),
            (
                "select",
                Json::String(format!("[{blur_output}, {scaled_output}]")),
            ),
        ]),
    );
}

/// Writes the custom text into the most suitable text node.
fn apply_custom_text(nodes: &mut [Json], text: &str) {
    // 1. `left_bottom.text` of a watermark node.
    for node in nodes.iter_mut() {
        let processor = node
            .get("processor_name")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        if processor != "watermark" && processor != "watermark_with_timestamp" {
            continue;
        }
        if let Some(left_bottom) = node.get_mut("left_bottom").and_then(|value| value.as_object_mut()) {
            if left_bottom.contains_key("text") {
                left_bottom.insert("text".to_string(), Json::String(text.to_string()));
                return;
            }
        }
    }

    // 2. The last `rich_text` node.
    for node in nodes.iter_mut().rev() {
        let processor = node
            .get("processor_name")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        if processor == "rich_text" && node.get("text").is_some() {
            set_field(node, "text", Json::String(text.to_string()));
            return;
        }
    }

    // 3. The first segment of a watermark node.
    for node in nodes.iter_mut() {
        let processor = node
            .get("processor_name")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        if processor != "watermark" && processor != "watermark_with_timestamp" {
            continue;
        }
        if let Some(segments) = node
            .get_mut("text_segments")
            .and_then(|value| value.as_array_mut())
        {
            for segment in segments.iter_mut() {
                if segment.get("text").is_some() {
                    set_field(segment, "text", Json::String(text.to_string()));
                    return;
                }
            }
        }
    }
}

/// Sets a field of a JSON object.
fn set_field(node: &mut Json, key: &str, value: Json) {
    if let Some(object) = node.as_object_mut() {
        object.insert(key.to_string(), value);
    }
}

/// Builds a JSON object from a list of key / value pairs.
fn json_object(entries: &[(&str, Json)]) -> Json {
    let mut map = serde_json::Map::new();
    for (key, value) in entries {
        map.insert((*key).to_string(), value.clone());
    }
    Json::Object(map)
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
    fn renders_the_builtins() {
        let environment = build_environment(&resources());
        let context = json!({
            "exif": {
                "CameraModelName": "NIKON Z 6_2",
                "ImageWidth": "8256",
                "ImageHeight": "6164",
                "Make": "NIKON CORPORATION",
            },
            "filename": "test",
            "file_dir": "/tmp/folder",
            "file_path": "/tmp/folder/test.jpg",
            "files": ["/tmp/folder/test.jpg"],
        });

        let rendered = render(
            &environment,
            "{{ (exif.CameraModelName|default('')).partition('Z')[0] }}",
            &context,
        )
        .unwrap();
        assert_eq!(rendered, "NIKON ");

        let rendered = render(
            &environment,
            "{{ (exif.CameraModelName|default('')).partition('Z')[2]|replace('_', '') }}",
            &context,
        )
        .unwrap();
        assert_eq!(rendered, " 62");

        let rendered = render(&environment, "{{vw(50)}}", &context).unwrap();
        assert_eq!(rendered, "4128");

        let rendered = render(&environment, "{{vh(50)}}", &context).unwrap();
        assert_eq!(rendered, "3082");

        let rendered = render(&environment, "{{[vh(2), vw(2)]|min}}", &context).unwrap();
        assert_eq!(rendered, "123");

        let rendered = render(
            &environment,
            "{{((exif.CameraModelName|default('')).partition('X')[2] if 'X' in (exif.CameraModelName|default('')) else (exif.CameraModelName|default('')))|replace('_', ' ')}}",
            &context,
        )
        .unwrap();
        assert_eq!(rendered, "NIKON Z 6 2");

        let rendered = render(
            &environment,
            "{{(exif.DateTimeOriginal or exif.CreateDate|default('0'))[:16]}}",
            &context,
        )
        .unwrap();
        assert_eq!(rendered, "0");
    }

    #[test]
    fn splits_paths_like_python() {
        let environment = build_environment(&resources());
        let context = json!({"file_dir": "/tmp/some/folder"});
        // The raw template file contains two backslashes (the JSON escape).
        let rendered = render(
            &environment,
            "{{file_dir.replace('\\\\', '/').split('/')[-1] }}",
            &context,
        )
        .unwrap();
        assert_eq!(rendered, "folder");
    }

    #[test]
    fn applies_style_overrides() {
        let nodes = vec![json!({"processor_name": "watermark"})];
        let overrides = json!({
            "enable_rounded_corner": true,
            "rounded_radius_vh": 2.0,
            "enable_shadow": true,
        });
        let result = apply_style_overrides(&nodes, Some(&overrides), Some(1000), Some(500));
        assert_eq!(result.len(), 3);
        assert_eq!(result[0]["processor_name"], "rounded_corner");
        assert_eq!(result[0]["border_radius"], "10");
        assert_eq!(result[1]["processor_name"], "shadow");
    }

    #[test]
    fn removes_rounded_corners() {
        let nodes = vec![
            json!({"processor_name": "rounded_corner", "border_radius": "10"}),
            json!({"processor_name": "watermark"}),
        ];
        let overrides = json!({"enable_rounded_corner": false});
        let result = apply_style_overrides(&nodes, Some(&overrides), Some(1000), Some(500));
        assert_eq!(result.len(), 1);
        assert_eq!(result[0]["processor_name"], "watermark");
    }

    #[test]
    fn disabling_shadow_and_rounded_corners_preserves_the_foreground_selection() {
        let nodes = vec![
            json!({"processor_name": "rounded_corner"}),
            json!({"processor_name": "shadow"}),
            json!({"processor_name": "rich_text"}),
            json!({"processor_name": "concat", "select": [2, 3]}),
        ];
        for (overrides, expected) in [
            (json!({"enable_shadow": false}), "[1,2]"),
            (json!({"enable_shadow": false, "enable_rounded_corner": false}), "[0,1]"),
        ] {
            let result = apply_style_overrides(&nodes, Some(&overrides), None, None);
            assert_eq!(result.last().unwrap()["select"], expected);
        }
    }

    #[test]
    fn rewrites_the_custom_text() {
        let nodes = vec![json!({
            "processor_name": "watermark",
            "left_bottom": {"processor_name": "rich_text", "text": "old"},
        })];
        let overrides = json!({"custom_text": "hello"});
        let result = apply_style_overrides(&nodes, Some(&overrides), Some(1000), Some(500));
        assert_eq!(result[0]["left_bottom"]["text"], "hello");
    }
}

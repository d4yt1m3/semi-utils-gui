//! Renders the built-in templates for a photo so that the layout can be
//! inspected without starting the app.
//!
//! ```text
//! cargo run --example render_check -- <photo> <output dir> [template ...]
//! ```
//!
//! Without a template name every template of `config/templates` is rendered.

use std::path::{Path, PathBuf};

use semi_utils_desktop_lib::engine::{Engine, Resources};

fn main() -> Result<(), String> {
    // The templates, the fonts and the logos live in `<repo>/config`.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("无法定位仓库根目录")?
        .to_path_buf();
    let config = root.join("config");

    let mut args = std::env::args().skip(1);
    let photo = PathBuf::from(args.next().ok_or("缺少照片路径")?);
    let out_dir = PathBuf::from(args.next().ok_or("缺少输出目录")?);
    let mut names: Vec<String> = args.collect();
    if names.is_empty() {
        let dir = config.join("templates");
        let mut found: Vec<String> = std::fs::read_dir(dir)
            .map_err(|err| format!("无法读取模板目录: {err}"))?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                (path.extension()?.to_str()? == "json")
                    .then(|| path.file_stem()?.to_str().map(str::to_owned))?
            })
            .collect();
        found.sort();
        names = found;
    }

    let resources = Resources::new(
        &config,
        &config,
        &root.join("tmp/render-check/cache"),
    );
    let engine = Engine::new(resources);
    std::fs::create_dir_all(&out_dir).map_err(|err| err.to_string())?;

    for name in names {
        // `<template>:back` renders the back of a postcard.
        let (name, side) = match name.split_once(":back") {
            Some((name, _)) => (name.to_owned(), Some("back")),
            None => (name.clone(), None),
        };
        let overrides = side.map(|side| {
            serde_json::json!({ "postcard_preview_side": side })
        });
        match engine.render_preview(&photo, Some(&name), None, overrides.as_ref(), 1440, 88) {
            Ok((path, width, height)) => {
                let target = out_dir.join(format!("{name}.jpeg"));
                std::fs::copy(&path, &target).map_err(|err| err.to_string())?;
                println!("{name}: {width}x{height} -> {}", target.display());
            }
            Err(error) => println!("{name}: 失败 — {error}"),
        }
    }
    Ok(())
}

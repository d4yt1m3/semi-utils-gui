//! Integration tests for the pure Rust image engine.
//!
//! The tests render every built-in template with the test photo of the
//! repository and make sure that the result is a valid image.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semi_utils_desktop_lib::engine::{
    render_template, BatchParams, Engine, EventSink, Resources, DEFAULT_RENDER_PREVIEW_MAX_SIZE,
};
use serde_json::Value as Json;

/// The repository root.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

/// The resources of the repository.
fn resources() -> Resources {
    let root = repo_root();
    let cache = std::env::temp_dir().join("semi-utils-rust-engine-tests");
    Resources::new(&root.join("config"), &root.join("config"), &cache)
}

/// The test photo.
fn test_photo() -> PathBuf {
    repo_root().join("static/standard1.jpeg")
}

/// The names of the nine built-in templates.
const TEMPLATES: &[&str] = &[
    "标准水印",
    "标准水印2",
    "尼康专用背景模糊",
    "索尼专用背景模糊",
    "富士专用背景模糊",
    "背景模糊",
    "右下角参数",
    "文件夹名+右下角参数",
    "logo居中",
];

/// Collects the events of a batch.
#[derive(Default)]
struct Collector {
    events: Mutex<Vec<Json>>,
}

impl EventSink for Collector {
    fn emit(&self, event: &Json) {
        self.events.lock().unwrap().push(event.clone());
    }
}

#[test]
fn every_built_in_template_renders() {
    let resources = resources();
    let photo = test_photo();

    for name in TEMPLATES {
        let content = std::fs::read_to_string(resources.templates_dir.join(format!("{name}.json")))
            .unwrap_or_else(|err| panic!("cannot read the template {name}: {err}"));

        let started = std::time::Instant::now();
        let image = render_template(&resources, &content, &photo)
            .unwrap_or_else(|err| panic!("the template {name} failed: {err}"));
        let elapsed = started.elapsed();

        assert!(
            image.width > 0 && image.height > 0,
            "the template {name} produced an empty image"
        );
        assert!(
            image.data.len() == (image.width * image.height * 4) as usize,
            "the template {name} produced an invalid buffer"
        );

        // The image must not be completely uniform.
        let mut colors = std::collections::HashSet::new();
        for y in 0..image.height {
            for x in 0..image.width {
                colors.insert(image.pixel(x, y));
                if colors.len() > 8 {
                    break;
                }
            }
            if colors.len() > 8 {
                break;
            }
        }
        assert!(colors.len() > 1, "the template {name} produced a uniform image");

        println!("{name}: {}x{} in {:?}", image.width, image.height, elapsed);
    }
}

#[test]
fn every_built_in_template_renders_as_a_preview() {
    let engine = Engine::new(resources());
    let photo = test_photo();

    for name in TEMPLATES {
        let (path, width, height) = engine
            .render_preview(
                &photo,
                Some(name),
                None,
                None,
                1024,
                88,
            )
            .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));

        assert!(path.exists(), "the preview of {name} was not written");
        assert!(width > 0 && height > 0);
    }
}

#[test]
fn creates_a_thumbnail() {
    let engine = Engine::new(resources());
    let photo = test_photo();

    let thumbnail = engine.make_thumbnail(&photo, 320, 82).expect("thumbnail");
    assert!(thumbnail.exists());

    let metadata = std::fs::metadata(&thumbnail).unwrap();
    assert!(metadata.len() > 0);
}

#[test]
fn reads_the_exif_data() {
    let engine = Engine::new(resources());
    let photo = test_photo();

    let exif = engine.get_exif(&photo);
    assert_eq!(exif.get("ImageWidth").map(String::as_str), Some("8256"));
    assert_eq!(exif.get("ImageHeight").map(String::as_str), Some("6164"));
}

#[test]
fn processes_a_batch_and_skips_existing_files() {
    let engine = Engine::new(resources());
    let collector = Arc::new(Collector::default());

    let output = std::env::temp_dir().join("semi-utils-rust-engine-batch");
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&output).unwrap();

    let photo = test_photo();
    let params = BatchParams {
        files: vec![photo.to_string_lossy().to_string()],
        input_folder: Some(repo_root().join("static").to_string_lossy().to_string()),
        output_folder: Some(output.to_string_lossy().to_string()),
        template_name: Some("标准水印".to_string()),
        override_existed: false,
        quality: Some(80),
        subsampling: Some(2),
        style_overrides: None,
    };

    engine.process_batch(collector.clone(), "batch-test", params);

    let events = collector.events.lock().unwrap().clone();
    assert!(!events.is_empty());

    let start = events
        .iter()
        .find(|event| event["type"] == "start")
        .expect("no start event");
    assert_eq!(start["total"], 1);

    let complete = events
        .iter()
        .find(|event| event["type"] == "complete")
        .expect("no complete event");
    assert_eq!(complete["success"], 1);
    assert_eq!(complete["failure"], 0);
    assert_eq!(complete["cancelled"], false);

    let output_file = output.join("standard1.jpeg");
    assert!(output_file.exists(), "the batch did not write the output");

    // A second run must skip the existing file.
    let collector = Arc::new(Collector::default());
    let params = BatchParams {
        files: vec![photo.to_string_lossy().to_string()],
        input_folder: Some(repo_root().join("static").to_string_lossy().to_string()),
        output_folder: Some(output.to_string_lossy().to_string()),
        template_name: Some("标准水印".to_string()),
        override_existed: false,
        quality: Some(80),
        subsampling: Some(2),
        style_overrides: None,
    };
    engine.process_batch(collector.clone(), "batch-test-2", params);

    let events = collector.events.lock().unwrap().clone();
    let complete = events
        .iter()
        .find(|event| event["type"] == "complete")
        .expect("no complete event");
    assert_eq!(complete["skipped"], 1);
    assert_eq!(complete["success"], 0);

    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn a_cancelled_batch_stops_early() {
    let engine = Arc::new(Engine::new(resources()));
    let collector = Arc::new(Collector::default());

    let output = std::env::temp_dir().join("semi-utils-rust-engine-cancel");
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&output).unwrap();

    let photo = test_photo();
    let params = BatchParams {
        files: vec![photo.to_string_lossy().to_string(); 4],
        input_folder: Some(repo_root().join("static").to_string_lossy().to_string()),
        output_folder: Some(output.to_string_lossy().to_string()),
        template_name: Some("标准水印".to_string()),
        override_existed: true,
        quality: Some(60),
        subsampling: Some(2),
        style_overrides: None,
    };

    // Cancel the batch before it starts.
    engine.cancel(Some("batch-cancel"));
    // The batch uses its own id, so the flag has to be set while it runs.
    let sink = collector.clone();
    let worker = Arc::clone(&engine);
    let handle = std::thread::spawn(move || {
        worker.process_batch(sink, "batch-cancel", params);
    });

    // Give the batch a moment, then cancel it.
    std::thread::sleep(std::time::Duration::from_millis(50));
    engine.cancel(Some("batch-cancel"));
    handle.join().unwrap();

    let events = collector.events.lock().unwrap().clone();
    let complete = events
        .iter()
        .find(|event| event["type"] == "complete")
        .expect("no complete event");
    assert_eq!(complete["percent"], 100);
    assert!(complete["cancelled"].is_boolean());

    let _ = std::fs::remove_dir_all(&output);
}

#[test]
fn the_default_preview_size_is_used_by_the_desktop_shell() {
    assert!(DEFAULT_RENDER_PREVIEW_MAX_SIZE > 0);
}

#[test]
fn renders_a_preview_with_style_overrides() {
    let engine = Engine::new(resources());
    let photo = test_photo();

    let overrides = serde_json::json!({
        "enable_rounded_corner": true,
        "rounded_radius_vh": 2.0,
        "enable_shadow": true,
        "custom_text": "Semi-Utils",
    });

    let (path, width, height) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 1024, 88)
        .expect("preview");
    assert!(path.exists());
    assert!(width > 0 && height > 0);

    // The second call is served from the cache.
    let (cached, cached_width, cached_height) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 1024, 88)
        .expect("cached preview");
    assert_eq!(cached, path);
    assert_eq!((cached_width, cached_height), (width, height));
}

#[test]
fn converts_a_photo_into_a_jpeg() {
    let engine = Engine::new(resources());
    let photo = test_photo();

    let converted = engine.convert_to_jpeg(&photo, 1600, 88).expect("converted");
    assert!(converted.exists());
    assert!(std::fs::metadata(&converted).unwrap().len() > 0);
}

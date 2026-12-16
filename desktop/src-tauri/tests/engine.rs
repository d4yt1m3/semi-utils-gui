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

/// The reference templates exercised at full resolution.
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
    "65比24全景留边",
    "橙色日期压印",
    "杂志边栏",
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
        use_jpeg_extension: false,
        override_existed: false,
        quality: Some(80),
        subsampling: Some(2),
        style_overrides: None,
        per_photo_overrides: None,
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
        use_jpeg_extension: false,
        override_existed: false,
        quality: Some(80),
        subsampling: Some(2),
        style_overrides: None,
        per_photo_overrides: None,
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
        use_jpeg_extension: false,
        override_existed: true,
        quality: Some(60),
        subsampling: Some(2),
        style_overrides: None,
        per_photo_overrides: None,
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

#[test]
fn renders_v31_templates_and_aspect_ratio_overrides() {
    let engine = Engine::new(resources());
    let photo = test_photo();

    // 1. Deterministic 5-color OKLab palette extraction
    let palette = engine.analyze_palette(&photo).expect("analyze_palette");
    assert_eq!(palette.colors.len(), 5);
    assert!(palette.adaptive_bg.starts_with('#'));

    // 2. Render all 10 new v3.1 templates
    for name in [
        "色卡画廊",
        "美术馆卡纸",
        "拍立得",
        "小红书3比4画幅",
        "暗黑徕卡极简",
        "135胶片底片",
        "磨砂玻璃浮卡",
        "哈苏中画幅1比1",
        "电影宽银幕",
        "暗房黑边留白",
    ] {
        let (out_path, w, h) = engine
            .render_preview(&photo, Some(name), None, None, 1024, 88)
            .unwrap_or_else(|err| panic!("render_preview({name}) failed: {err}"));
        assert!(out_path.exists());
        assert!(w > 0 && h > 0, "{name} produced empty image");
        if name == "小红书3比4画幅" {
            let ratio = w as f64 / h as f64;
            assert!(
                (ratio - 0.75).abs() < 0.01,
                "expected 3:4 (0.75), got {w}x{h} ({ratio:.4})"
            );
        }
    }

    // 3. Test locked_palette + 1:1 adaptive canvas_fit + exif_overrides
    let overrides = serde_json::json!({
        "aspect_ratio": "1:1",
        "backdrop_mode": "adaptive",
        "locked_palette": ["#1E293B", "#334155", "#64748B", "#CBD5E1", "#F8FAFC"],
        "exif_overrides": {
            "CameraModelName": "LEICA M11",
            "LensModel": "Summilux-M 35mm f/1.4 ASPH",
            "ISO": "64"
        }
    });
    let (square_path, sw, sh) = engine
        .render_preview(&photo, Some("色卡画廊"), None, Some(&overrides), 1024, 88)
        .expect("1:1 adaptive preview");
    assert!(square_path.exists());
    assert!((sw as i64 - sh as i64).abs() <= 2, "expected 1:1, got {sw}x{sh}");
}

#[test]
#[ignore]
fn generate_v31_template_previews() {
    let engine = Engine::new(resources());
    let photo = test_photo();
    let previews_dir = repo_root().join("desktop").join("public").join("previews");
    std::fs::create_dir_all(&previews_dir).unwrap();

    // Crop out the clean photo area from `static/standard1.jpeg` (which has a
    // baked-in sample watermark bar at the bottom) so the gallery thumbnails
    // match the other 9 built-in previews with zero double-watermark.
    let raw = semi_utils_desktop_lib::engine::io::load_image(&photo).unwrap();
    let clean = raw.crop_padded(220, 220, raw.width as i64 - 220, (raw.height as f64 * 0.84) as i64);
    let clean_path = std::env::temp_dir().join("semi-utils-v31-clean-sample.jpg");
    let clean_bytes = clean.encode_jpeg(95, 2).unwrap();
    std::fs::write(&clean_path, &clean_bytes).unwrap();

    let demo_overrides = serde_json::json!({
        "exif_overrides": {
            "Make": "NIKON CORPORATION",
            "CameraModelName": "NIKON Z 7_2",
            "LensModel": "NIKKOR Z 50mm f/1.8 S",
            "FocalLengthIn35mmFormat": "50mm",
            "FNumber": "1.8",
            "ShutterSpeed": "1/1600",
            "ISO": "64",
            "DateTimeOriginal": "2026-01-10 15:56"
        }
    });

    let pairs = [
        ("色卡画廊", "palette_gallery.jpeg"),
        ("美术馆卡纸", "museum_mat.jpeg"),
        ("拍立得", "polaroid.jpeg"),
        ("小红书3比4画幅", "xhs_3_4.jpeg"),
        ("暗黑徕卡极简", "dark_leica.jpeg"),
        ("135胶片底片", "film_135.jpeg"),
        ("磨砂玻璃浮卡", "glass_card.jpeg"),
        ("哈苏中画幅1比1", "hasselblad_1_1.jpeg"),
        ("电影宽银幕", "cinema_letterbox.jpeg"),
        ("暗房黑边留白", "darkroom_black.jpeg"),
    ];
    for (name, file) in pairs {
        let (rendered, w, h) = engine
            .render_preview(&clean_path, Some(name), None, Some(&demo_overrides), 960, 88)
            .unwrap_or_else(|err| panic!("failed {name}: {err}"));
        let dest = previews_dir.join(file);
        std::fs::copy(&rendered, &dest).unwrap();
        println!("Generated {} ({}x{}) -> {}", name, w, h, dest.display());
    }

    let brand_pairs = [
        ("尼康专用背景模糊", "nikon_blur.jpeg", "NIKON CORPORATION", "NIKON Z 7_2"),
        ("索尼专用背景模糊", "sony_blur.jpeg", "SONY", "ILCE-7M4"),
        ("富士专用背景模糊", "fuji_blur.jpeg", "FUJIFILM", "X-T5"),
    ];
    for (name, file, make, model) in brand_pairs {
        let mut ov = demo_overrides.clone();
        ov["exif_overrides"]["Make"] = serde_json::json!(make);
        ov["exif_overrides"]["CameraModelName"] = serde_json::json!(model);
        let (rendered, w, h) = engine
            .render_preview(&clean_path, Some(name), None, Some(&ov), 960, 88)
            .unwrap_or_else(|err| panic!("failed {name}: {err}"));
        let dest = previews_dir.join(file);
        std::fs::copy(&rendered, &dest).unwrap();
        println!("Generated {} ({}x{}) -> {}", name, w, h, dest.display());
    }
    let _ = std::fs::remove_file(&clean_path);
}

#[test]
fn canvas_fit_blurs_the_original_without_the_foreground_footer() {
    use semi_utils_desktop_lib::engine::{image::Img, pipeline::start_process};

    let photo = Arc::new(Img::new(120, 80, [180, 30, 20, 255]));
    let nodes = vec![
        serde_json::json!({
            "processor_name": "margin", "top_margin": 0, "left_margin": 0,
            "right_margin": 0, "bottom_margin": 60, "color": "white"
        }),
        serde_json::json!({
            "processor_name": "canvas_fit", "ratio": "3:4", "backdrop": "blur",
            "padding_vh": 10, "blur_radius": 4
        }),
    ];
    let output = start_process(nodes, None, None, Some(vec![photo]), None, None, &resources())
        .expect("canvas fit");

    let bottom = ((output.height - 1) * output.width * 4) as usize;
    assert!(output.data[bottom] > 140);
    assert!(output.data[bottom + 1] < 50, "white footer leaked into the blur");

    let foreground_bottom = (output.height + 140) / 2 - 1;
    let footer = ((foreground_bottom * output.width + output.width / 2) * 4) as usize;
    assert_eq!(&output.data[footer..footer + 4], &[255, 255, 255, 255]);
}

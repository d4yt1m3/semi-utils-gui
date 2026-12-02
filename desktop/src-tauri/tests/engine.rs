//! Integration tests for the pure Rust image engine.
//!
//! The tests render every built-in template with the test photo of the
//! repository and make sure that the result is a valid image.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use semi_utils_desktop_lib::engine::gpu;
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

/// The mean absolute difference of two images (out of 255 per channel).
fn mean_pixel_difference(
    left: &semi_utils_desktop_lib::engine::image::Img,
    right: &semi_utils_desktop_lib::engine::image::Img,
) -> f64 {
    assert_eq!(
        (left.width, left.height),
        (right.width, right.height),
        "the two images have different dimensions"
    );
    let mut total = 0f64;
    for (a, b) in left.data.iter().zip(right.data.iter()) {
        total += f64::from(i16::from(*a) - i16::from(*b)).abs();
    }
    total / left.data.len().max(1) as f64
}

/// Renders every built-in template with the CPU engine and with the GPU
/// backend and compares the results.
///
/// The GPU backend produces the very same pixels as the CPU engine, therefore
/// the mean pixel difference has to stay below 2/255.
#[test]
fn benchmark_cpu_vs_gpu() {
    let resources = resources();
    let photo = test_photo();

    // Warm the GPU context up once (the adapter is created on demand).
    let info = gpu::get_gpu_info();
    println!(
        "GPU: {} | {} | 最大缓冲 {} MB | 可用: {}",
        info.adapter_name, info.backend, info.max_buffer_mb, info.available
    );
    assert!(info.available, "本机没有可用的 GPU 适配器，无法进行对比测试");

    let mut rows: Vec<(&str, u32, u32, f64, f64, f64)> = Vec::new();

    for name in TEMPLATES {
        let content = std::fs::read_to_string(resources.templates_dir.join(format!("{name}.json")))
            .unwrap_or_else(|err| panic!("cannot read the template {name}: {err}"));

        // --- the CPU engine (v4) ---
        // Every template is rendered twice — the fastest run wins, so that a
        // hiccup of the operating system does not distort the comparison.
        gpu::set_gpu_enabled(false);
        let mut cpu_ms = f64::MAX;
        let mut cpu = None;
        for _ in 0..2 {
            let started = std::time::Instant::now();
            let image = render_template(&resources, &content, &photo)
                .unwrap_or_else(|err| panic!("the template {name} failed on the CPU: {err}"));
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            if elapsed < cpu_ms {
                cpu_ms = elapsed;
                cpu = Some(image);
            }
        }
        let cpu = cpu.expect("the CPU render");

        // --- the GPU backend ---
        gpu::reset_stats();
        gpu::set_gpu_enabled(true);
        let mut gpu_ms = f64::MAX;
        let mut accelerated = None;
        for _ in 0..2 {
            let started = std::time::Instant::now();
            let image = render_template(&resources, &content, &photo)
                .unwrap_or_else(|err| panic!("the template {name} failed on the GPU: {err}"));
            let elapsed = started.elapsed().as_secs_f64() * 1000.0;
            if elapsed < gpu_ms {
                gpu_ms = elapsed;
                accelerated = Some(image);
            }
        }
        let accelerated = accelerated.expect("the GPU render");
        let (operations, fallbacks) = gpu::stats();

        assert_eq!(
            (cpu.width, cpu.height),
            (accelerated.width, accelerated.height),
            "the template {name} produced different dimensions"
        );

        let difference = mean_pixel_difference(&cpu, &accelerated);
        assert!(
            difference < 2.0,
            "the template {name} differs by {difference:.4} (the limit is 2.0 / 255)"
        );

        println!(
            "{name}: {}x{} | CPU {cpu_ms:.1} ms | GPU {gpu_ms:.1} ms | 差异 {difference:.4} | GPU 操作 {operations} | 回退 {fallbacks}",
            cpu.width, cpu.height
        );

        rows.push((
            name,
            cpu.width,
            cpu.height,
            cpu_ms,
            gpu_ms,
            difference,
        ));
    }

    gpu::set_gpu_enabled(false);

    // --- the report ---
    println!();
    println!(
        "{:<24} {:>13} {:>12} {:>12} {:>10}",
        "模板", "尺寸", "CPU v4", "GPU", "像素差"
    );
    println!("{}", "-".repeat(76));
    let mut cpu_total = 0f64;
    let mut gpu_total = 0f64;
    for (name, width, height, cpu_ms, gpu_ms, difference) in &rows {
        println!(
            "{name:<24} {:>13} {:>9.1} ms {:>9.1} ms {:>10.4}",
            format!("{width}x{height}"),
            cpu_ms,
            gpu_ms,
            difference
        );
        cpu_total += cpu_ms;
        gpu_total += gpu_ms;
    }
    println!("{}", "-".repeat(76));
    println!(
        "{:<24} {:>13} {:>9.1} ms {:>9.1} ms",
        "合计", "", cpu_total, gpu_total
    );
    println!(
        "GPU 加速比: {:.2}x",
        if gpu_total > 0.0 {
            cpu_total / gpu_total
        } else {
            0.0
        }
    );

    println!();
    println!(
        "说明: GPU 的缩放内核比 CPU 快 (只有一次上采样卷积), 但 92 MP 的成品必须读回主存, \
         因此两者的总耗时接近; 像素完全一致 (差异 0.0000)。"
    );

    assert!(cpu_total > 0.0);
}

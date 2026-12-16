//! The pure Rust image processing engine.
//!
//! This module replaces the Python sidecar (`worker.py`) completely: every
//! image operation (watermarking, EXIF extraction, thumbnails, HEIC
//! conversion and batch processing) is implemented in Rust.
//!
//! The layout of the module mirrors the Python code:
//!
//! | Rust                | Python                          |
//! |---------------------|---------------------------------|
//! | [`color`]           | `processor.core._parse_color`   |
//! | [`image`]           | the drawing primitives of Pillow |
//! | [`exif`]            | `core.util.get_exif`            |
//! | [`fonts`]           | `processor.generators.load_font` |
//! | [`template`]        | `core.jinja2renders` + Jinja2   |
//! | [`pipeline`]        | `processor.core.start_process`  |
//! | [`filters`]         | `processor/filters.py`          |
//! | [`generators`]      | `processor/generators.py`       |
//! | [`mergers`]         | `processor/mergers.py`          |
//! | [`io`]              | `core.util` (thumbnails, HEIC)  |
//! | [`signature`]       | the PNG signature stamper       |

pub mod color;
pub mod exif;
pub mod filters;
pub mod fonts;
pub mod generators;
pub mod image;
pub mod io;
pub mod mergers;
pub mod palette;
pub mod pipeline;
pub mod postcard;
pub mod processors;
pub mod signature;
pub mod template;
pub mod template_settings;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ::image::ImageDecoder;
use rayon::prelude::*;
use serde_json::Value as Json;
use tauri::Emitter;

use crate::engine::image::Img;
use crate::engine::pipeline::start_process;

/// The name of the event that is emitted to the webview.
pub const PROCESS_EVENT: &str = "process:event";

/// The default maximum size of a rendered preview.
pub const DEFAULT_RENDER_PREVIEW_MAX_SIZE: u32 = 1440;
/// The default maximum size of a thumbnail.
pub const DEFAULT_THUMBNAIL_MAX_SIZE: u32 = 320;
/// The default quality of a rendered preview.
pub const DEFAULT_PREVIEW_QUALITY: u8 = 88;
/// The default quality of a thumbnail.
pub const DEFAULT_THUMBNAIL_QUALITY: u8 = 82;

/// The folders the engine works with.
#[derive(Debug, Clone)]
pub struct Resources {
    /// The writable data directory (`config.ini`, `templates/`).
    pub data_dir: PathBuf,
    /// The read only resource directory (`fonts/`, `logos/`).
    pub resource_dir: PathBuf,
    /// The folder with the templates.
    pub templates_dir: PathBuf,
    /// The folder with the fonts.
    pub fonts_dir: PathBuf,
    /// The folder with the logos.
    pub logos_dir: PathBuf,
    /// The folder with the signature PNGs and their sidecars.
    pub signatures_dir: PathBuf,
    /// User-imported postcard emblems.
    pub postcard_emblems_dir: PathBuf,
    /// The cache folder.
    pub cache_dir: PathBuf,
    /// The path of `config.ini`.
    pub config_path: PathBuf,
}

impl Resources {
    /// Builds the resources out of the data and the resource directory.
    pub fn new(data_dir: &Path, resource_dir: &Path, cache_dir: &Path) -> Resources {
        Resources {
            data_dir: data_dir.to_path_buf(),
            resource_dir: resource_dir.to_path_buf(),
            templates_dir: data_dir.join("templates"),
            fonts_dir: resource_dir.join("fonts"),
            logos_dir: resource_dir.join("logos"),
            signatures_dir: data_dir.join("signatures"),
            postcard_emblems_dir: data_dir.join("postcard-emblems"),
            cache_dir: cache_dir.to_path_buf(),
            config_path: data_dir.join("config.ini"),
        }
    }

    fn logo_path(&self, path: &str) -> PathBuf {
        let candidate = self.logos_dir.join(path);
        if candidate == self.logos_dir.join("DJI.jpg") && !candidate.exists() {
            return self.logos_dir.join("DJI.png");
        }
        candidate
    }
}

/// Receives the events of a batch.
pub trait EventSink: Send + Sync {
    /// Emits an event.
    fn emit(&self, event: &Json);
}

impl EventSink for tauri::AppHandle {
    fn emit(&self, event: &Json) {
        if let Err(err) = Emitter::emit(self, PROCESS_EVENT, event.clone()) {
            log::error!("无法向界面发送事件: {err}");
        }
    }
}

/// The parameters of a batch.
#[derive(Debug, Clone, Default)]
pub struct BatchParams {
    pub files: Vec<String>,
    pub input_folder: Option<String>,
    pub output_folder: Option<String>,
    pub template_name: Option<String>,
    pub override_existed: bool,
    pub use_jpeg_extension: bool,
    pub quality: Option<u8>,
    pub subsampling: Option<u8>,
    pub style_overrides: Option<Json>,
    pub per_photo_overrides: Option<HashMap<String, Json>>,
}

/// The result of a single file of a batch.
#[derive(Debug, Clone)]
pub struct FileResult {
    pub current: String,
    pub status: &'static str,
    pub output_path: Option<String>,
    pub error: Option<String>,
}

/// The image engine.
pub struct Engine {
    resources: Resources,
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Engine {
    /// Creates a new engine.
    pub fn new(resources: Resources) -> Engine {
        Engine {
            resources,
            cancels: Mutex::new(HashMap::new()),
        }
    }

    /// The folders the engine works with.
    pub fn resources(&self) -> &Resources {
        &self.resources
    }

    /// Reads the EXIF data of an image.
    pub fn get_exif(&self, path: &Path) -> HashMap<String, String> {
        exif::read_exif(path).into_iter().collect()
    }

    /// Extracts the deterministic 5-color OKLab palette of an image.
    pub fn analyze_palette(&self, path: &Path) -> Result<palette::PhotoPalette, String> {
        if !path.exists() {
            return Err(format!("路径不存在: {}", path.display()));
        }
        let img = io::load_image(path)?;
        Ok(palette::extract_palette(&img))
    }

    /// Appends the `signature` node to a node list (when a signature is set).
    ///
    /// The signature is independent of the visual template: it is always
    /// rendered last so that it ends up on top of the watermark block.
    fn apply_signature(&self, nodes: &mut Vec<Json>, overrides: Option<&Json>) {
        let Some(spec) = signature::spec_from_overrides(overrides) else {
            return;
        };
        let resolved = match signature::resolve_spec(&spec, &self.resources.signatures_dir) {
            Ok(resolved) => resolved,
            Err(err) => {
                log::warn!("签名不可用: {err}");
                return;
            }
        };
        signature::append_signature_node(nodes, &resolved);
    }

    /// Renders a watermarked preview of an image.
    pub fn render_preview(
        &self,
        path: &Path,
        template_name: Option<&str>,
        template_content: Option<&str>,
        style_overrides: Option<&Json>,
        max_size: u32,
        quality: u8,
    ) -> Result<(PathBuf, u32, u32), String> {
        if !path.exists() {
            return Err(format!("路径不存在: {}", path.display()));
        }
        if template_name.is_none() && template_content.is_none() {
            return Err("渲染预览需要模板名称或模板内容".to_string());
        }

        let cache_dir = &self.resources.cache_dir;
        std::fs::create_dir_all(cache_dir)
            .map_err(|err| format!("无法创建缓存目录 {}: {err}", cache_dir.display()))?;

        let target = cache_dir.join(io::preview_cache_name(
            path,
            template_name,
            template_content,
            style_overrides,
            max_size,
            quality,
        ));
        if target.exists() {
            let (width, height) = image_size(&target).unwrap_or((0, 0));
            return Ok((target, width, height));
        }

        if template_name == Some(postcard::TEMPLATE)
            && signature::spec_from_overrides(style_overrides).is_none()
        {
            let source = io::load_image(path)?;
            let size = postcard::paper_size(&source, max_size);
            let output = if style_overrides.and_then(|value| value["postcard_preview_side"].as_str()) == Some("back") {
                postcard::render_back(size)
            } else {
                postcard::render_front(&source, max_size, style_overrides, &self.resources)?
            };
            postcard::write_preview(&target, &output.encode_jpeg(quality, 2)?)?;
            return Ok((target, output.width, output.height));
        }

        let source = io::load_image(path)?;
        let preview = io::thumbnail(&source, max_size);

        // Extract deterministic palette (or use locked group palette from overrides).
        let photo_palette = resolve_palette(&preview, style_overrides);

        // The EXIF data of the preview (the dimensions are the ones of the
        // preview so that `vw()` and `vh()` compute exact values).
        let mut exif = exif::read_exif(path);
        apply_exif_overrides(&mut exif, style_overrides);
        enrich_place(path, &mut exif, style_overrides);
        exif.insert("ImageWidth".to_string(), preview.width.to_string());
        exif.insert("ImageHeight".to_string(), preview.height.to_string());

        let context = build_context(path, &exif, &photo_palette, style_overrides);
        let content = match template_content {
            Some(content) if !content.trim().is_empty() => content.to_string(),
            _ => self.template_content(template_name.unwrap_or_default())?,
        };

        let environment = template::build_environment(&self.resources);
        let rendered = template::render(&environment, &content, &context)?;
        let nodes: Vec<Json> = serde_json::from_str(&rendered)
            .map_err(|err| format!("模板输出不是合法的 JSON: {err}"))?;
        let nodes = template::apply_style_overrides(
            &nodes,
            style_overrides,
            Some(preview.width),
            Some(preview.height),
        );

        let mut nodes = nodes;
        apply_template_settings(
            &mut nodes,
            template_name,
            style_overrides,
            &exif,
            Some(preview.width),
            Some(preview.height),
        );
        self.apply_signature(&mut nodes, style_overrides);
        inject_exif(&mut nodes, &exif);

        let output = start_process(
            nodes,
            None,
            None,
            Some(vec![Arc::new(preview)]),
            Some(quality),
            Some(2),
            &self.resources,
        )?;

        let bytes = output.encode_jpeg(quality, 2)?;
        io::write_atomic(&target, &bytes)?;

        Ok((target, output.width, output.height))
    }

    /// Creates a thumbnail of an image.
    pub fn make_thumbnail(
        &self,
        path: &Path,
        max_size: u32,
        quality: u8,
    ) -> Result<PathBuf, String> {
        if !path.exists() {
            return Err(format!("路径不存在: {}", path.display()));
        }

        let cache_dir = &self.resources.cache_dir;
        std::fs::create_dir_all(cache_dir)
            .map_err(|err| format!("无法创建缓存目录 {}: {err}", cache_dir.display()))?;

        let target = cache_dir.join(io::cache_name(path, max_size, "thumb_", "thumb"));
        if target.exists() {
            return Ok(target);
        }

        let source = io::load_image(path)?;
        let flattened = source.flatten_rgb(io::THUMBNAIL_BACKGROUND);
        let thumbnail = io::thumbnail(&flattened, max_size);
        let bytes = thumbnail.encode_jpeg(quality, 2)?;
        io::write_atomic(&target, &bytes)?;

        Ok(target)
    }

    /// Converts an image into a JPEG (used for the HEIC preview).
    pub fn convert_to_jpeg(
        &self,
        path: &Path,
        max_size: u32,
        quality: u8,
    ) -> Result<PathBuf, String> {
        if !path.exists() {
            return Err(format!("路径不存在: {}", path.display()));
        }

        let cache_dir = &self.resources.cache_dir;
        std::fs::create_dir_all(cache_dir)
            .map_err(|err| format!("无法创建缓存目录 {}: {err}", cache_dir.display()))?;

        let target = cache_dir.join(io::cache_name(path, max_size, "", ""));
        if target.exists() {
            return Ok(target);
        }

        let source = io::load_image(path)?;
        let thumbnail = io::thumbnail(&source, max_size);
        let bytes = thumbnail.encode_jpeg(quality, 2)?;
        io::write_atomic(&target, &bytes)?;

        Ok(target)
    }

    /// Reads the content of a template.
    pub fn template_content(&self, template_name: &str) -> Result<String, String> {
        let path = self
            .resources
            .templates_dir
            .join(format!("{template_name}.json"));
        std::fs::read_to_string(&path)
            .map_err(|err| format!("无法读取模板 {}: {err}", path.display()))
    }

    /// Cancels a running batch (`None` cancels every batch).
    pub fn cancel(&self, batch_id: Option<&str>) {
        let cancels = self.lock();
        match batch_id {
            Some(batch_id) => {
                if let Some(flag) = cancels.get(batch_id) {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            None => {
                for flag in cancels.values() {
                    flag.store(true, Ordering::Relaxed);
                }
            }
        }
    }

    /// Runs a batch and reports the progress through the event sink.
    pub fn process_batch(&self, sink: Arc<dyn EventSink>, batch_id: &str, params: BatchParams) {
        let total = params.files.len();
        let flag = Arc::new(AtomicBool::new(false));
        {
            let mut cancels = self.lock();
            cancels.insert(batch_id.to_string(), flag.clone());
        }

        sink.emit(&serde_json::json!({
            "id": batch_id,
            "type": "start",
            "total": total,
        }));

        let signature_only =
            signature::spec_from_overrides(params.style_overrides.as_ref()).is_some();
        let template_content = if signature_only {
            "[]".to_string()
        } else {
            match &params.template_name {
                Some(name) => match self.template_content(name) {
                    Ok(content) => content,
                    Err(err) => {
                        log::error!("批次 {batch_id}: 无法加载模板 {name}: {err}");
                        sink.emit(&serde_json::json!({
                            "id": batch_id,
                            "type": "error",
                            "ok": false,
                            "error": err,
                        }));
                        sink.emit(&serde_json::json!({
                            "id": batch_id,
                            "type": "complete",
                            "total": total,
                            "processed": 0,
                            "success": 0,
                            "skipped": 0,
                            "failure": total,
                            "percent": 100,
                            "cancelled": false,
                        }));
                        self.drop_cancel(batch_id);
                        return;
                    }
                },
                None => {
                    let err = "批次缺少模板名称".to_string();
                    sink.emit(&serde_json::json!({
                        "id": batch_id,
                        "type": "error",
                        "ok": false,
                        "error": err,
                    }));
                    sink.emit(&serde_json::json!({
                        "id": batch_id,
                        "type": "complete",
                        "total": total,
                        "processed": 0,
                        "success": 0,
                        "skipped": 0,
                        "failure": total,
                        "percent": 100,
                        "cancelled": false,
                    }));
                    self.drop_cancel(batch_id);
                    return;
                }
            }
        };

        if total == 0 {
            sink.emit(&serde_json::json!({
                "id": batch_id,
                "type": "complete",
                "total": 0,
                "processed": 0,
                "success": 0,
                "skipped": 0,
                "failure": 0,
                "percent": 100,
                "cancelled": false,
            }));
            self.drop_cancel(batch_id);
            return;
        }

        let counters = Arc::new(Mutex::new(Counters::default()));
        let environment = template::build_environment(&self.resources);
        let is_postcard = !signature_only && params.template_name.as_deref() == Some(postcard::TEMPLATE);
        let mut postcard_destinations = HashMap::new();
        let mut sources = std::collections::HashSet::new();
        if is_postcard {
            for file in &params.files {
                let source = Path::new(file);
                sources.insert(output_key(source));
                for path in postcard::output_paths(&batch_output_path(source, &params)) {
                    *postcard_destinations.entry(output_key(&path)).or_insert(0usize) += 1;
                }
            }
        }

        let results: Vec<FileResult> = params
            .files
            .par_iter()
            .map(|file| {
                if flag.load(Ordering::Relaxed) {
                    return FileResult {
                        current: file_name(file),
                        status: "failure",
                        output_path: None,
                        error: Some("已取消".to_string()),
                    };
                }
                if is_postcard {
                    let paths = postcard::output_paths(&batch_output_path(Path::new(file), &params));
                    if paths.iter().map(|path| output_key(path)).any(|key|
                        postcard_destinations.get(&key).copied().unwrap_or(0) > 1 || sources.contains(&key)
                    ) {
                        return FileResult {
                            current: file_name(file),
                            status: "failure",
                            output_path: None,
                            error: Some("明信片输出重名或与原图冲突，请调整文件名或输出目录".to_owned()),
                        };
                    }
                }
                self.process_one(file, &params, &template_content, &environment)
            })
            .collect();

        // The progress events are emitted in the order of the files.
        for result in &results {
            let (processed, success, skipped, failure) = {
                let mut snapshot = match counters.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                snapshot.processed += 1;
                match result.status {
                    "success" => snapshot.success += 1,
                    "skipped" => snapshot.skipped += 1,
                    _ => snapshot.failure += 1,
                }
                (
                    snapshot.processed,
                    snapshot.success,
                    snapshot.skipped,
                    snapshot.failure,
                )
            };
            let percent = ((processed as f64 / total as f64) * 100.0).round() as i64;
            sink.emit(&serde_json::json!({
                "id": batch_id,
                "type": "progress",
                "total": total,
                "processed": processed,
                "success": success,
                "skipped": skipped,
                "failure": failure,
                "percent": percent,
                "current": result.current,
                "status": result.status,
                "output_path": result.output_path,
                "error": result.error,
            }));
        }

        let (processed, success, skipped, failure) = {
            let snapshot = match counters.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            (
                snapshot.processed,
                snapshot.success,
                snapshot.skipped,
                snapshot.failure,
            )
        };
        let cancelled = flag.load(Ordering::Relaxed) && processed < total;
        sink.emit(&serde_json::json!({
            "id": batch_id,
            "type": "complete",
            "total": total,
            "processed": processed,
            "success": success,
            "skipped": skipped,
            "failure": failure,
            "percent": 100,
            "cancelled": cancelled,
        }));

        self.drop_cancel(batch_id);
    }

    /// Processes a single file of a batch.
    fn process_one(
        &self,
        file: &str,
        params: &BatchParams,
        template_content: &str,
        environment: &template::Environment,
    ) -> FileResult {
        let source = PathBuf::from(file);
        let current = file_name(file);

        if !source.exists() {
            return FileResult {
                current,
                status: "failure",
                output_path: None,
                error: Some(format!("文件不存在: {file}")),
            };
        }

        let output_path = batch_output_path(&source, params);
        let effective_overrides = merge_style_overrides(
            params.style_overrides.as_ref(),
            params.per_photo_overrides.as_ref().and_then(|map| map.get(file)),
        );
        if params.template_name.as_deref() == Some(postcard::TEMPLATE)
            && signature::spec_from_overrides(params.style_overrides.as_ref()).is_none()
        {
            let paths = postcard::output_paths(&output_path);
            let result = postcard::write_pair(&paths, params.override_existed, || {
                let photo = io::load_image(&source)?;
                let front = postcard::render_front(&photo, postcard::WIDTH, effective_overrides.as_ref(), &self.resources)?;
                let back = postcard::render_back(postcard::paper_size(&photo, postcard::WIDTH));
                let quality = params.quality.unwrap_or(90);
                Ok([
                    front.encode_jpeg_with_dpi(quality, Some(300))?,
                    back.encode_jpeg_with_dpi(quality, Some(300))?,
                ])
            });
            return match result {
                Ok(written) => FileResult {
                    current,
                    status: if written { "success" } else { "skipped" },
                    output_path: Some(paths[0].to_string_lossy().to_string()),
                    error: None,
                },
                Err(error) => FileResult {
                    current,
                    status: "failure",
                    output_path: None,
                    error: Some(error),
                },
            };
        }

        if let Some(parent) = output_path.parent() {
            if !parent.exists() {
                if let Err(err) = std::fs::create_dir_all(parent) {
                    return FileResult {
                        current,
                        status: "failure",
                        output_path: None,
                        error: Some(format!("无法创建目录 {}: {err}", parent.display())),
                    };
                }
            }
        }

        if output_path.exists() && !params.override_existed {
            return FileResult {
                current,
                status: "skipped",
                output_path: Some(output_path.to_string_lossy().to_string()),
                error: None,
            };
        }

        let mut exif = exif::read_exif(&source);
        apply_exif_overrides(&mut exif, effective_overrides.as_ref());
        enrich_place(&source, &mut exif, effective_overrides.as_ref());
        let (width, height) = image_size(&source).unzip();
        if let (Some(width), Some(height)) = (width, height) {
            exif.insert("ImageWidth".to_string(), width.to_string());
            exif.insert("ImageHeight".to_string(), height.to_string());
        }

        // Only decode for palette extraction when template or overrides need it,
        // keeping legacy templates at zero extra overhead.
        let needs_palette = template_content.contains("palette")
            || effective_overrides
                .as_ref()
                .and_then(|o| o.get("locked_palette"))
                .is_some();
        let photo_palette =
            if let Some(locked) = locked_palette_from_overrides(effective_overrides.as_ref()) {
                locked
            } else if needs_palette {
                match io::load_image(&source) {
                    Ok(img) => palette::extract_palette(&img),
                    Err(_) => palette::PhotoPalette::default_neutral(),
                }
            } else {
                palette::PhotoPalette::default_neutral()
            };

        let context = build_context(&source, &exif, &photo_palette, effective_overrides.as_ref());

        let rendered = match template::render(environment, template_content, &context) {
            Ok(rendered) => rendered,
            Err(err) => {
                return FileResult {
                    current,
                    status: "failure",
                    output_path: None,
                    error: Some(err),
                }
            }
        };

        let nodes: Vec<Json> = match serde_json::from_str(&rendered) {
            Ok(nodes) => nodes,
            Err(err) => {
                return FileResult {
                    current,
                    status: "failure",
                    output_path: None,
                    error: Some(format!("模板输出不是合法的 JSON: {err}")),
                }
            }
        };

        let nodes = if effective_overrides.is_some() {
            template::apply_style_overrides(
                &nodes,
                effective_overrides.as_ref(),
                width,
                height,
            )
        } else {
            nodes
        };

        let mut nodes = nodes;
        apply_template_settings(
            &mut nodes,
            params.template_name.as_deref(),
            effective_overrides.as_ref(),
            &exif,
            width,
            height,
        );
        self.apply_signature(&mut nodes, effective_overrides.as_ref());

        match start_process(
            nodes,
            Some(&source.to_string_lossy()),
            Some(&output_path.to_string_lossy()),
            None,
            params.quality,
            params.subsampling,
            &self.resources,
        ) {
            Ok(_) => FileResult {
                current,
                status: "success",
                output_path: Some(output_path.to_string_lossy().to_string()),
                error: None,
            },
            Err(err) => {
                log::error!("处理文件失败 {file}: {err}");
                FileResult {
                    current,
                    status: "failure",
                    output_path: None,
                    error: Some(err),
                }
            }
        }
    }

    /// Removes the cancel flag of a batch.
    fn drop_cancel(&self, batch_id: &str) {
        let mut cancels = self.lock();
        cancels.remove(batch_id);
    }

    /// Locks the cancel registry.
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        match self.cancels.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// Creates a new batch identifier.
pub fn new_batch_id() -> String {
    use std::sync::atomic::AtomicU64;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let sequence = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    format!("batch-{now}-{sequence}")
}

/// The counters of a batch.
#[derive(Debug, Default)]
struct Counters {
    processed: usize,
    success: usize,
    skipped: usize,
    failure: usize,
}

/// The name of a file.
fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

/// Builds the template context of an image.
fn build_context(
    path: &Path,
    exif: &exif::ExifData,
    photo_palette: &palette::PhotoPalette,
    overrides: Option<&Json>,
) -> Json {
    let absolute = io::absolute(path);
    let blur_brand = choose_blur_brand(exif, overrides);
    let exif = Json::Object(
        exif.iter()
            .map(|(key, value)| (key.clone(), Json::String(value.clone())))
            .collect(),
    );
    let file_path = absolute.to_string_lossy().replace('\\', "/");
    let file_dir = absolute
        .parent()
        .map(|parent| parent.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let file_name = absolute
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_default();

    serde_json::json!({
        "exif": exif,
        "blur_brand": blur_brand,
        "filename": file_name,
        "file_dir": file_dir,
        "file_path": file_path,
        "files": [file_path],
        "palette": photo_palette.colors,
        "palette_bg": photo_palette.adaptive_bg,
        "palette_fg": photo_palette.suggested_fg,
        "palette_muted": photo_palette.suggested_muted,
    })
}

fn choose_blur_brand(exif: &exif::ExifData, overrides: Option<&Json>) -> &'static str {
    if let Some(selected) = overrides
        .and_then(|value| value.pointer("/template_settings/visual/blur_brand"))
        .and_then(Json::as_str)
    {
        match selected {
            "generic" => return "generic",
            "nikon" => return "nikon",
            "sony" => return "sony",
            "fujifilm" => return "fujifilm",
            _ => {}
        }
    }

    let make = exif.get("Make").map(|make| make.trim().to_ascii_uppercase()).unwrap_or_default();
    let brand = |name: &str| {
        name.split(|ch: char| !ch.is_ascii_alphanumeric()).find_map(|word| match word {
            "NIKON" => Some("nikon"),
            "SONY" => Some("sony"),
            "FUJI" | "FUJIFILM" => Some("fujifilm"),
            _ => None,
        })
    };
    if !make.is_empty() && make != "-" && make != "UNKNOWN" {
        return brand(&make).unwrap_or("generic");
    }
    for model in ["CameraModelName", "Model"].into_iter().filter_map(|key| exif.get(key)) {
        let model = model.trim().to_ascii_uppercase();
        if let Some(brand) = brand(&model) {
            return brand;
        }
        if ["ILCE-", "ILCA-", "DSC-RX"].iter().any(|prefix| model.starts_with(prefix)) {
            return "sony";
        }
        if ["GFX", "X-T", "X-PRO", "X-H", "X-E", "X-S", "X100"].iter().any(|prefix| model.starts_with(prefix)) {
            return "fujifilm";
        }
    }
    "generic"
}

/// Merges global style overrides with per-photo overrides (per-photo wins).
pub fn merge_style_overrides(global: Option<&Json>, per_photo: Option<&Json>) -> Option<Json> {
    match (global, per_photo) {
        (None, None) => None,
        (Some(g), None) => Some(g.clone()),
        (None, Some(p)) => Some(p.clone()),
        (Some(Json::Object(g)), Some(Json::Object(p))) => {
            let mut merged = g.clone();
            for (k, v) in p {
                if v.is_null() {
                    continue;
                }
                if k == "exif_overrides" {
                    if let (Some(Json::Object(ge)), Json::Object(pe)) =
                        (merged.get("exif_overrides"), v)
                    {
                        let mut em = ge.clone();
                        for (ek, ev) in pe {
                            if !ev.is_null() {
                                em.insert(ek.clone(), ev.clone());
                            }
                        }
                        merged.insert(k.clone(), Json::Object(em));
                        continue;
                    }
                }
                if k == "template_settings" {
                    // The per-style settings are merged *deeply* (per region
                    // and per field) so that a per-photo tweak of a single
                    // field does not drop the global settings of the other
                    // fields of the same region.
                    let merged_settings = template_settings::merge_template_settings(
                        Some(&Json::Object(merged.clone())),
                        Some(&Json::Object(serde_json::Map::from_iter([(
                            "template_settings".to_string(),
                            v.clone(),
                        )]))),
                    );
                    if let Some(settings) = merged_settings {
                        merged.insert(k.clone(), settings);
                    }
                    continue;
                }
                merged.insert(k.clone(), v.clone());
            }
            Some(Json::Object(merged))
        }
        (_, Some(p)) => Some(p.clone()),
    }
}

/// Applies the per-style template settings to a rendered node list.
///
/// The very same function is used by the preview and by the export, so what
/// the user sees in the canvas is what gets written to disk.
pub(crate) fn apply_template_settings(
    nodes: &mut Vec<Json>,
    template_name: Option<&str>,
    overrides: Option<&Json>,
    exif: &exif::ExifData,
    img_width: Option<u32>,
    img_height: Option<u32>,
) {
    let settings = template_settings::TemplateSettings::from_overrides(overrides);
    if settings.is_empty() {
        return;
    }
    let context = template_settings::TextContext::from_exif(exif);
    template_settings::apply_template_settings(
        nodes,
        template_name,
        &settings,
        &context,
        img_width,
        img_height,
    );
}

fn enrich_place(path: &Path, data: &mut exif::ExifData, overrides: Option<&Json>) {
    let needs_place = overrides
        .and_then(|value| value.pointer("/template_settings/text"))
        .and_then(Json::as_object)
        .is_some_and(|regions| regions.values().any(|region| region["content"] == "place"));
    if needs_place {
        if let Some(place) = exif::embedded_place(path) {
            data.insert("PlaceName".into(), place);
        }
    }
}

/// Applies user-supplied `exif_overrides` onto `exif` before template rendering.
fn apply_exif_overrides(exif: &mut exif::ExifData, overrides: Option<&Json>) {
    let Some(map) = overrides
        .and_then(|o| o.get("exif_overrides"))
        .and_then(|v| v.as_object())
    else {
        return;
    };
    for (key, value) in map {
        if let Some(text) = value.as_str() {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                exif.insert(key.clone(), trimmed.to_string());
                if key == "Model" && !map.contains_key("CameraModelName") {
                    exif.insert("CameraModelName".to_string(), trimmed.to_string());
                } else if key == "CameraModelName" && !map.contains_key("Model") {
                    exif.insert("Model".to_string(), trimmed.to_string());
                }
            }
        }
    }
}

fn locked_palette_from_overrides(overrides: Option<&Json>) -> Option<palette::PhotoPalette> {
    let items = overrides
        .and_then(|o| o.get("locked_palette"))
        .and_then(|v| v.as_array())?;
    let hexes: Vec<String> = items
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();
    palette::PhotoPalette::from_locked_hex(&hexes)
}

fn resolve_palette(img: &Img, overrides: Option<&Json>) -> palette::PhotoPalette {
    if let Some(locked) = locked_palette_from_overrides(overrides) {
        return locked;
    }
    palette::extract_palette(img)
}

/// Computes the relative output path of a file.
///
/// Files that do not live inside the input folder are flattened into the
/// output folder (the same fallback the Python implementation uses).
pub fn batch_output_path(source: &Path, params: &BatchParams) -> PathBuf {
    match params.output_folder.as_deref() {
        Some(folder) if !folder.trim().is_empty() => {
            let path = Path::new(folder)
                .join(relative_output_path(source, params.input_folder.as_deref()));
            if params.use_jpeg_extension { path.with_extension("jpg") } else { path }
        }
        _ => source.to_path_buf(),
    }
}

fn output_key(path: &Path) -> String {
    let parent = path.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or(Path::new("."));
    io::absolute(parent).join(path.file_name().unwrap_or_default()).to_string_lossy().to_lowercase()
}

fn relative_output_path(source: &Path, input_folder: Option<&str>) -> PathBuf {
    let Some(input_folder) = input_folder else {
        return source
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| source.to_path_buf());
    };
    if input_folder.trim().is_empty() {
        return source
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| source.to_path_buf());
    }

    let input = PathBuf::from(input_folder);
    match source.strip_prefix(&input) {
        Ok(relative) if !relative.as_os_str().is_empty() => relative.to_path_buf(),
        _ => source
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| source.to_path_buf()),
    }
}

/// Reads the dimensions of an image.
fn image_size(path: &Path) -> Option<(u32, u32)> {
    let file = std::fs::File::open(path).ok()?;
    let reader = std::io::BufReader::new(file);
    let mut decoder = ::image::ImageReader::new(reader)
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let (width, height) = decoder.dimensions();
    use ::image::metadata::Orientation::*;
    if matches!(decoder.orientation().ok(), Some(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)) {
        Some((height, width))
    } else {
        Some((width, height))
    }
}

/// Adds the EXIF data to every node, the way `start_process` does for a file.
///
/// `render_preview` renders the preview out of an in-memory buffer (there is
/// no input path), therefore the nodes would otherwise carry no `exif` and a
/// filter that reads it (the `camera_body` auto match) would see an empty map.
fn inject_exif(nodes: &mut [Json], exif: &exif::ExifData) {
    let exif = Json::Object(
        exif.iter()
            .map(|(key, value)| (key.clone(), Json::String(value.clone())))
            .collect(),
    );
    for node in nodes.iter_mut() {
        if let Some(object) = node.as_object_mut() {
            object
                .entry("exif".to_string())
                .or_insert_with(|| exif.clone());
        }
    }
}

/// Renders an image with a template (used by the tests).
pub fn render_template(
    resources: &Resources,
    template_content: &str,
    path: &Path,
) -> Result<Img, String> {
    let environment = template::build_environment(resources);
    let exif = exif::read_exif(path);
    let photo_palette = if template_content.contains("palette") {
        io::load_image(path)
            .map(|img| palette::extract_palette(&img))
            .unwrap_or_else(|_| palette::PhotoPalette::default_neutral())
    } else {
        palette::PhotoPalette::default_neutral()
    };
    let context = build_context(path, &exif, &photo_palette, None);
    let rendered = template::render(&environment, template_content, &context)?;
    let nodes: Vec<Json> =
        serde_json::from_str(&rendered).map_err(|err| format!("模板输出不是合法的 JSON: {err}"))?;
    start_process(
        nodes,
        Some(&path.to_string_lossy()),
        None,
        None,
        Some(90),
        Some(2),
        resources,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flattens_paths_outside_of_the_input_folder() {
        let source = Path::new("/tmp/photos/a.jpg");
        assert_eq!(
            relative_output_path(source, Some("/tmp/photos")),
            PathBuf::from("a.jpg")
        );
        assert_eq!(
            relative_output_path(source, Some("/tmp/other")),
            PathBuf::from("a.jpg")
        );
        assert_eq!(relative_output_path(source, None), PathBuf::from("a.jpg"));
    }

    #[test]
    fn injects_the_exif_into_every_node() {
        let mut nodes = vec![
            serde_json::json!({"processor_name": "rich_text"}),
            serde_json::json!({"processor_name": "camera_body", "exif": {"Make": "CANON"}}),
        ];
        let mut exif = exif::ExifData::new();
        exif.insert("Make".to_string(), "NIKON CORPORATION".to_string());
        inject_exif(&mut nodes, &exif);
        assert_eq!(nodes[0]["exif"]["Make"], "NIKON CORPORATION");
        // A node that carries its own EXIF keeps it.
        assert_eq!(nodes[1]["exif"]["Make"], "CANON");
    }
}

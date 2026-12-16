//! The Tauri commands that form the IPC contract with the React frontend.
//!
//! Every command uses snake_case arguments (`#[tauri::command(rename_all =
//! "snake_case")]`) so that the JavaScript side can use exactly the same
//! names as documented in `WORKER_PROTOCOL.md`.

pub mod config;
pub mod files;
pub mod paths;
pub mod signatures;
pub mod templates;

#[tauri::command]
pub async fn list_system_fonts() -> Result<Vec<crate::engine::fonts::SystemFont>, String> {
    tauri::async_runtime::spawn_blocking(crate::engine::fonts::list_system_fonts)
        .await
        .map_err(|err| err.to_string())
}

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::engine::{BatchParams, Engine, EventSink, DEFAULT_RENDER_PREVIEW_MAX_SIZE};
use config::{AppConfigResponse, RenderPreviewPayload, SaveConfigPayload, StartProcessPayload};
use files::{FileTreeNode, FileTreesResponse, PhotoEntry};

/// The response of the `preview_image` command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PreviewImageResponse {
    /// Absolute path of the image that should be displayed.
    pub resolved_path: String,
    /// `true` when the image had to be converted (HEIC -> JPEG).
    pub is_converted: bool,
}

/// Returns the current configuration of the application.
#[tauri::command]
pub fn get_config(app: AppHandle) -> Result<AppConfigResponse, String> {
    let paths = paths::resolve(&app)?;
    let config = config::read_config(&paths.config_path)?;
    let templates = templates::list_templates(&paths.templates_dir);
    let template = templates::get_template_content(&paths.templates_dir, &config.template_name)
        .unwrap_or_default();

    Ok(AppConfigResponse {
        input_folder: config.input_folder,
        output_folder: config.output_folder,
        override_existed: config.override_existed,
        quality: config.quality,
        subsampling: config.subsampling,
        supported_file_suffixes: config.supported_file_suffixes,
        template_name: config.template_name,
        template,
        templates,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

/// Saves the configuration and the selected template.
#[tauri::command(rename_all = "snake_case")]
pub fn save_config(
    app: AppHandle,
    payload: SaveConfigPayload,
) -> Result<(), String> {
    let paths = paths::resolve(&app)?;
    let mut config = config::read_config(&paths.config_path)?;

    config.input_folder = payload.input_folder;
    config.output_folder = payload.output_folder;
    config.override_existed = payload.override_existed;
    config.quality = payload.quality;

    if let Some(subsampling) = payload.subsampling {
        config.subsampling = subsampling as i64;
    }

    if !payload.template_name.trim().is_empty() {
        config.template_name = payload.template_name.clone();
    }

    config::write_config(&paths.config_path, &config)?;

    if !payload.template_name.trim().is_empty() {
        templates::save_template(&paths.templates_dir, &payload.template_name, &payload.template)?;
    }

    Ok(())
}

/// Lists the names of all available templates.
#[tauri::command]
pub fn list_templates(app: AppHandle) -> Result<Vec<String>, String> {
    let paths = paths::resolve(&app)?;
    Ok(templates::list_templates(&paths.templates_dir))
}

/// Returns the content of a template.
#[tauri::command(rename_all = "snake_case")]
pub fn get_template(app: AppHandle, template_name: String) -> Result<String, String> {
    let paths = paths::resolve(&app)?;
    templates::get_template_content(&paths.templates_dir, &template_name)
}

/// Creates a new template.
#[tauri::command(rename_all = "snake_case")]
pub fn create_template(
    app: AppHandle,
    template_name: String,
    content: String,
) -> Result<(), String> {
    let paths = paths::resolve(&app)?;
    templates::create_template(&paths.templates_dir, &template_name, &content)
}

/// Deletes a template (the last remaining template can not be deleted).
#[tauri::command(rename_all = "snake_case")]
pub fn delete_template(app: AppHandle, template_name: String) -> Result<(), String> {
    let paths = paths::resolve(&app)?;
    templates::delete_template(&paths.templates_dir, &template_name)
}

/// Scans the input and the output folder.
#[tauri::command(rename_all = "snake_case")]
pub async fn scan_file_trees(
    app: AppHandle,
    input_folder: String,
    output_folder: String,
    suffixes: Option<Vec<String>>,
) -> Result<FileTreesResponse, String> {
    let input_folder = paths::resolve_folder(&app, &input_folder);
    let output_folder = paths::resolve_folder(&app, &output_folder);

    // The scan runs on a blocking thread so that the UI never freezes.
    tauri::async_runtime::spawn_blocking(move || {
        let suffixes = files::parse_suffixes(suffixes.as_ref());

        let input_files = files::scan_tree(&input_folder, &suffixes);
        let output_files = files::scan_tree(&output_folder, &suffixes);

        FileTreesResponse {
            input_files,
            output_files,
        }
    })
    .await
    .map_err(|err| format!("扫描文件树失败: {err}"))
}

/// Opens the native folder picker.
#[tauri::command(rename_all = "snake_case")]
pub async fn pick_folder(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut builder = app.dialog().file();

        if let Some(default_path) = default_path {
            let path = PathBuf::from(default_path);
            if path.is_dir() {
                builder = builder.set_directory(path);
            }
        }

        builder
            .blocking_pick_folder()
            .and_then(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().to_string())
    })
    .await
    .map_err(|err| format!("打开文件夹选择器失败: {err}"))
}

/// Shows a file or a folder in the file manager of the operating system.
#[tauri::command(rename_all = "snake_case")]
pub fn reveal_in_file_manager(app: AppHandle, path: String) -> Result<(), String> {
    let resolved = resolve_existing_path(&app, &path)?;

    if resolved.is_dir() {
        app.opener()
            .open_path(resolved.to_string_lossy().to_string(), None::<String>)
            .map_err(|err| format!("无法打开目录 {}: {err}", resolved.display()))
    } else {
        app.opener()
            .reveal_item_in_dir(&resolved)
            .map_err(|err| format!("无法定位文件 {}: {err}", resolved.display()))
    }
}

/// Returns the path of the image that should be displayed by the frontend.
///
/// HEIC images are converted to JPEG by the native engine, every other format
/// is returned as an absolute path.
#[tauri::command(rename_all = "snake_case")]
pub async fn preview_image(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    path: String,
) -> Result<PreviewImageResponse, String> {
    let resolved = resolve_existing_path(&app, &path)?;
    let engine = engine.inner().clone();

    if crate::engine::io::is_heic(&resolved) {
        let converted = tauri::async_runtime::spawn_blocking(move || {
            engine.convert_to_jpeg(&resolved, 1600, 88)
        })
        .await
        .map_err(|err| format!("HEIC 转换失败: {err}"))??;

        return Ok(PreviewImageResponse {
            resolved_path: converted.to_string_lossy().to_string(),
            is_converted: true,
        });
    }

    Ok(PreviewImageResponse {
        resolved_path: resolved.to_string_lossy().to_string(),
        is_converted: false,
    })
}

/// Returns the EXIF data of an image.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_image_exif(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    path: String,
) -> Result<serde_json::Value, String> {
    let resolved = resolve_existing_path(&app, &path)?;
    let engine = engine.inner().clone();

    let exif = tauri::async_runtime::spawn_blocking(move || engine.get_exif(&resolved))
        .await
        .map_err(|err| format!("读取 EXIF 失败: {err}"))?;

    serde_json::to_value(exif).map_err(|err| format!("无法序列化 EXIF 数据: {err}"))
}

/// Extracts the deterministic 5-color OKLab palette of an image.
#[tauri::command(rename_all = "snake_case")]
pub async fn analyze_photo_palette(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    path: String,
) -> Result<crate::engine::palette::PhotoPalette, String> {
    let resolved = resolve_existing_path(&app, &path)?;
    let engine = engine.inner().clone();

    tauri::async_runtime::spawn_blocking(move || engine.analyze_palette(&resolved))
        .await
        .map_err(|err| format!("提取照片色板失败: {err}"))?
}

/// Lists every signature of the signature folder.
#[tauri::command]
pub fn list_signatures(app: AppHandle) -> Result<signatures::SignatureListResponse, String> {
    let paths = paths::resolve(&app)?;
    Ok(signatures::list_signatures(&paths.signatures_dir))
}

/// Returns the spec of a signature.
#[tauri::command(rename_all = "snake_case")]
pub fn get_signature(app: AppHandle, signature_id: String) -> Result<crate::engine::signature::SignatureSpec, String> {
    let paths = paths::resolve(&app)?;
    signatures::get_signature(&paths.signatures_dir, &signature_id)
}

/// Saves the spec of a signature.
#[tauri::command(rename_all = "snake_case")]
pub fn save_signature(
    app: AppHandle,
    signature_id: String,
    spec: crate::engine::signature::SignatureSpec,
) -> Result<crate::engine::signature::SignatureSpec, String> {
    let paths = paths::resolve(&app)?;
    signatures::save_signature(&paths.signatures_dir, &signature_id, &spec)
}

/// Deletes a signature.
#[tauri::command(rename_all = "snake_case")]
pub fn delete_signature(app: AppHandle, signature_id: String) -> Result<(), String> {
    let paths = paths::resolve(&app)?;
    signatures::delete_signature(&paths.signatures_dir, &signature_id)
}

/// Copies a PNG into the signature folder and creates the sidecar.
#[tauri::command(rename_all = "snake_case")]
pub fn import_signature_png(
    app: AppHandle,
    payload: signatures::ImportSignaturePayload,
) -> Result<crate::engine::signature::SignatureSpec, String> {
    let paths = paths::resolve(&app)?;
    let source = paths::resolve_user_path(&app, &payload.path)?;
    let payload = signatures::ImportSignaturePayload {
        path: source.to_string_lossy().to_string(),
        id: payload.id,
        name: payload.name,
    };
    signatures::import_signature_png(&paths.signatures_dir, &payload)
}

/// Opens the native file picker for a signature PNG.
#[tauri::command(rename_all = "snake_case")]
pub async fn pick_signature_image(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut builder = app
            .dialog()
            .file()
            .add_filter("PNG 图片", &["png"])
            .set_title("选择签名图片");

        if let Some(default_path) = default_path {
            let path = PathBuf::from(default_path);
            if path.is_dir() {
                builder = builder.set_directory(path);
            }
        }

        builder
            .blocking_pick_file()
            .and_then(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().to_string())
    })
    .await
    .map_err(|err| format!("打开文件选择器失败: {err}"))
}

/// Lists the emblems available in the local postcard asset library.
#[tauri::command]
pub fn list_postcard_emblems(engine: State<'_, Arc<Engine>>) -> Result<Vec<crate::engine::postcard::Emblem>, String> {
    crate::engine::postcard::list_emblems(&engine.resources().postcard_emblems_dir)
}

#[tauri::command]
pub async fn pick_postcard_emblem(app: AppHandle, engine: State<'_, Arc<Engine>>) -> Result<Option<crate::engine::postcard::Emblem>, String> {
    let dir = engine.resources().postcard_emblems_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let selected = app.dialog().file()
            .add_filter("PNG 或 JPEG 图片", &["png", "jpg", "jpeg"])
            .set_title("导入标志")
            .blocking_pick_file()
            .and_then(|file| file.into_path().ok());
        let Some(path) = selected else { return Ok(None) };
        crate::engine::postcard::import_emblem(&dir, &path).map(Some)
    })
    .await
    .map_err(|err| format!("导入标志失败: {err}"))?
}

/// Returns the absolute path of the PNG of a signature.
///
/// The frontend uses it to show the signature in the gallery.
#[tauri::command(rename_all = "snake_case")]
pub fn get_signature_png(app: AppHandle, signature_id: String) -> Result<String, String> {
    let paths = paths::resolve(&app)?;
    let path = signatures::signature_png_path(&paths.signatures_dir, &signature_id)?;
    if !path.is_file() {
        return Err(format!("找不到签名图片: {}", path.display()));
    }
    Ok(path.to_string_lossy().to_string())
}

/// Checks that the PNG of a signature exists and can be decoded.
#[tauri::command(rename_all = "snake_case")]
pub fn verify_signature(
    app: AppHandle,
    signature_id: String,
) -> Result<signatures::SignatureVerifyResponse, String> {
    let paths = paths::resolve(&app)?;
    Ok(signatures::verify_signature(&paths.signatures_dir, &signature_id))
}

/// Restores the default placement of a signature.
///
/// The PNG of the signature is never touched — only the placement options are
/// reset to their defaults.
#[tauri::command(rename_all = "snake_case")]
pub fn reset_signature(
    app: AppHandle,
    signature_id: String,
) -> Result<crate::engine::signature::SignatureSpec, String> {
    let paths = paths::resolve(&app)?;
    signatures::reset_signature(&paths.signatures_dir, &signature_id)
}

/// Opens the native file picker and returns the selected files.
#[tauri::command(rename_all = "snake_case")]
pub async fn pick_files(
    app: AppHandle,
    default_path: Option<String>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut builder = app
            .dialog()
            .file()
            .add_filter("图片文件", &["jpg", "jpeg", "png", "heic", "heif"]);

        if let Some(default_path) = default_path {
            let path = PathBuf::from(default_path);
            if path.is_dir() {
                builder = builder.set_directory(path);
            }
        }

        let Some(files) = builder.blocking_pick_files() else {
            // The user cancelled the dialog.
            return Vec::new();
        };

        files
            .into_iter()
            .filter_map(|file| file.into_path().ok())
            .map(|path| path.to_string_lossy().to_string())
            .collect::<Vec<String>>()
    })
    .await
    .map_err(|err| format!("打开文件选择器失败: {err}"))
}

/// Expands the given paths into a flat list of photos.
#[tauri::command(rename_all = "snake_case")]
pub async fn expand_import_paths(
    app: AppHandle,
    paths: Vec<String>,
    suffixes: Option<Vec<String>>,
) -> Result<Vec<PhotoEntry>, String> {
    let suffixes = files::parse_suffixes(suffixes.as_ref());

    // Relative paths are resolved against the very same base the worker uses.
    let paths: Vec<String> = paths
        .iter()
        .map(|path| {
            paths::resolve_user_path(&app, path)
                .map(|resolved| resolved.to_string_lossy().to_string())
                .unwrap_or_else(|_| path.clone())
        })
        .collect();

    // The scan runs on a blocking thread so that the UI never freezes.
    tauri::async_runtime::spawn_blocking(move || files::expand_paths(&paths, &suffixes))
        .await
        .map_err(|err| format!("展开导入路径失败: {err}"))
}

/// Renders a watermark preview for the given photo.
#[tauri::command(rename_all = "snake_case")]
pub async fn render_watermark_preview(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    payload: RenderPreviewPayload,
) -> Result<PreviewImageResponse, String> {
    let resolved = resolve_existing_path(&app, &payload.path)?;
    let engine = engine.inner().clone();

    let template_name = payload.template_name.clone();
    let template_content = payload.template_content.clone();
    let style_overrides = payload.style_overrides.clone();
    let max_size = payload.max_size.unwrap_or(DEFAULT_RENDER_PREVIEW_MAX_SIZE);

    let (converted, _width, _height) = tauri::async_runtime::spawn_blocking(move || {
        engine.render_preview(
            &resolved,
            template_name.as_deref(),
            template_content.as_deref(),
            style_overrides.as_ref(),
            max_size,
            88,
        )
    })
    .await
    .map_err(|err| format!("渲染预览失败: {err}"))??;

    Ok(PreviewImageResponse {
        resolved_path: converted.to_string_lossy().to_string(),
        is_converted: true,
    })
}

/// Creates a thumbnail of the given photo.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_thumbnail(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    path: String,
) -> Result<PreviewImageResponse, String> {
    let resolved = resolve_existing_path(&app, &path)?;
    let engine = engine.inner().clone();

    let converted = tauri::async_runtime::spawn_blocking(move || {
        engine.make_thumbnail(&resolved, 320, 82)
    })
    .await
    .map_err(|err| format!("生成缩略图失败: {err}"))??;

    Ok(PreviewImageResponse {
        resolved_path: converted.to_string_lossy().to_string(),
        is_converted: true,
    })
}

/// Starts a batch and returns its identifier.
#[tauri::command(rename_all = "snake_case")]
pub async fn start_process(
    app: AppHandle,
    engine: State<'_, Arc<Engine>>,
    payload: StartProcessPayload,
) -> Result<String, String> {
    let batch_id = crate::engine::new_batch_id();

    // The engine receives absolute folders so that it always writes to the
    // same place as the file tree that is shown in the UI. A drag & drop
    // import does not need an input folder at all.
    let input_folder = if payload.input_folder.trim().is_empty() {
        None
    } else {
        Some(
            paths::resolve_folder(&app, &payload.input_folder)
                .to_string_lossy()
                .to_string(),
        )
    };
    let output_folder = paths::resolve_folder(&app, &payload.output_folder);

    let params = BatchParams {
        files: payload.files.clone(),
        input_folder,
        output_folder: Some(output_folder.to_string_lossy().to_string()),
        template_name: Some(payload.template_name.clone()),
        use_jpeg_extension: false,
        override_existed: payload.override_existed,
        quality: Some(payload.quality.clamp(1, 100) as u8),
        subsampling: Some(payload.subsampling.clamp(0, 3) as u8),
        style_overrides: payload.style_overrides.clone(),
        per_photo_overrides: payload.per_photo_overrides.clone(),
    };

    let engine = engine.inner().clone();
    let sink: Arc<dyn EventSink> = Arc::new(app.clone());
    let batch = batch_id.clone();

    // The batch runs on a blocking thread; the progress is reported with the
    // `process:event` event.
    tauri::async_runtime::spawn_blocking(move || {
        engine.process_batch(sink, &batch, params);
    });

    Ok(batch_id)
}

/// Cancels a running batch.
#[tauri::command(rename_all = "snake_case")]
pub fn cancel_process(
    engine: State<'_, Arc<Engine>>,
    batch_id: Option<String>,
) -> Result<(), String> {
    engine.cancel(batch_id.as_deref());
    Ok(())
}

/// Resolves a path and makes sure that it exists.
fn resolve_existing_path(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    let candidate = paths::resolve_user_path(app, path)?;

    let resolved = if candidate.exists() {
        candidate
    } else {
        PathBuf::from(path)
    };

    if !resolved.exists() {
        return Err(format!("路径不存在: {path}"));
    }

    // Canonicalize the path so that the webview can load it with the asset
    // protocol (`convertFileSrc`).
    Ok(std::fs::canonicalize(&resolved).unwrap_or(resolved))
}

/// Helper that keeps the `FileTreeNode` type public for the frontend bindings.
pub type TreeNode = FileTreeNode;

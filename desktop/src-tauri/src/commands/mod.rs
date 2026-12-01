//! The Tauri commands that form the IPC contract with the React frontend.
//!
//! Every command uses snake_case arguments (`#[tauri::command(rename_all =
//! "snake_case")]`) so that the JavaScript side can use exactly the same
//! names as documented in `WORKER_PROTOCOL.md`.

pub mod config;
pub mod files;
pub mod paths;
pub mod templates;
pub mod worker;

use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use config::{AppConfigResponse, RenderPreviewPayload, SaveConfigPayload, StartProcessPayload};
use files::{FileTreeNode, FileTreesResponse, PhotoEntry};
use worker::WorkerManager;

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
/// HEIC images are converted to JPEG by the Python worker, every other format
/// is returned as an absolute path.
#[tauri::command(rename_all = "snake_case")]
pub async fn preview_image(
    app: AppHandle,
    worker: State<'_, Arc<WorkerManager>>,
    path: String,
) -> Result<PreviewImageResponse, String> {
    let resolved = resolve_existing_path(&app, &path)?;

    if worker::is_heic(&resolved) {
        let paths = paths::resolve(&app)?;
        let response = worker
            .call(
                "preview_heic",
                serde_json::json!({
                    "path": resolved.to_string_lossy(),
                    "cache_dir": paths.cache_dir.to_string_lossy(),
                }),
            )
            .await?;

        let converted = worker::extract_path(&response)
            .ok_or_else(|| "worker 未返回转换后的图片路径".to_string())?;

        return Ok(PreviewImageResponse {
            resolved_path: converted,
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
    worker: State<'_, Arc<WorkerManager>>,
    path: String,
) -> Result<serde_json::Value, String> {
    let resolved = resolve_existing_path(&app, &path)?;

    let response = worker
        .call(
            "get_exif",
            serde_json::json!({
                "path": resolved.to_string_lossy(),
            }),
        )
        .await?;

    Ok(response
        .get("exif")
        .cloned()
        .unwrap_or(response))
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
    worker: State<'_, Arc<WorkerManager>>,
    payload: RenderPreviewPayload,
) -> Result<PreviewImageResponse, String> {
    let resolved = resolve_existing_path(&app, &payload.path)?;
    let cache_dir = paths::resolve(&app)?.cache_dir;

    std::fs::create_dir_all(&cache_dir)
        .map_err(|err| format!("无法创建缓存目录 {}: {err}", cache_dir.display()))?;

    let response = worker
        .call(
            "render_preview",
            serde_json::json!({
                "path": resolved.to_string_lossy(),
                "template_name": payload.template_name,
                "template_content": payload.template_content,
                "style_overrides": payload.style_overrides,
                "cache_dir": cache_dir.to_string_lossy(),
                "max_size": payload.max_size.unwrap_or(1440),
            }),
        )
        .await?;

    let converted = worker::extract_path(&response)
        .ok_or_else(|| "worker 未返回预览图片路径".to_string())?;

    Ok(PreviewImageResponse {
        resolved_path: converted,
        is_converted: true,
    })
}

/// Creates a thumbnail of the given photo.
#[tauri::command(rename_all = "snake_case")]
pub async fn get_thumbnail(
    app: AppHandle,
    worker: State<'_, Arc<WorkerManager>>,
    path: String,
) -> Result<PreviewImageResponse, String> {
    let resolved = resolve_existing_path(&app, &path)?;
    let cache_dir = paths::resolve(&app)?.cache_dir;

    std::fs::create_dir_all(&cache_dir)
        .map_err(|err| format!("无法创建缓存目录 {}: {err}", cache_dir.display()))?;

    let response = worker
        .call(
            "make_thumbnail",
            serde_json::json!({
                "path": resolved.to_string_lossy(),
                "cache_dir": cache_dir.to_string_lossy(),
                "max_size": 320,
            }),
        )
        .await?;

    let converted = worker::extract_path(&response)
        .ok_or_else(|| "worker 未返回缩略图路径".to_string())?;

    Ok(PreviewImageResponse {
        resolved_path: converted,
        is_converted: true,
    })
}

/// Starts a batch and returns its identifier.
#[tauri::command(rename_all = "snake_case")]
pub async fn start_process(
    app: AppHandle,
    worker: State<'_, Arc<WorkerManager>>,
    payload: StartProcessPayload,
) -> Result<String, String> {
    let batch_id = worker::new_batch_id();

    // The worker receives absolute folders so that it always writes to the
    // same place as the file tree that is shown in the UI. A drag & drop
    // import does not need an input folder at all.
    let input_folder = if payload.input_folder.trim().is_empty() {
        String::new()
    } else {
        paths::resolve_folder(&app, &payload.input_folder)
            .to_string_lossy()
            .to_string()
    };
    let output_folder = paths::resolve_folder(&app, &payload.output_folder);

    worker
        .send_with_id(
            &batch_id,
            "process_batch",
            serde_json::json!({
                "files": payload.files,
                "input_folder": input_folder,
                "output_folder": output_folder.to_string_lossy(),
                "template_name": payload.template_name,
                "override_existed": payload.override_existed,
                "quality": payload.quality,
                "subsampling": payload.subsampling,
                "style_overrides": payload.style_overrides,
            }),
        )
        .map_err(|err| format!("无法启动处理任务: {err}"))?;

    Ok(batch_id)
}

/// Cancels a running batch.
#[tauri::command(rename_all = "snake_case")]
pub fn cancel_process(
    worker: State<'_, Arc<WorkerManager>>,
    batch_id: Option<String>,
) -> Result<(), String> {
    worker
        .send(
            "cancel",
            serde_json::json!({
                "target_id": batch_id,
            }),
        )
        .map(|_| ())
        .map_err(|err| format!("无法取消处理任务: {err}"))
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

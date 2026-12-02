//! Semi-Utils Pro — Tauri v2 desktop shell.
//!
//! The backend exposes the commands that the React frontend invokes (see
//! [`commands`]) and drives the native Rust engine that does the heavy
//! lifting (watermarking, EXIF extraction, HEIC conversion).
//!
//! Everything runs in-process: there is no Python sidecar and no external
//! worker process anymore.

pub mod commands;
pub mod engine;
pub mod ini;
mod updates;

use std::sync::Arc;

use tauri::Manager;

use engine::{Engine, Resources};

/// Builds and runs the desktop application.
pub fn run() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,semi_utils_desktop=debug"),
    )
    .init();

    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());

    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            updates::check_app_update,
            updates::open_app_releases,
            updates::install_app_update,
            commands::get_config,
            commands::save_config,
            commands::list_templates,
            commands::list_system_fonts,
            commands::get_template,
            commands::create_template,
            commands::delete_template,
            commands::scan_file_trees,
            commands::pick_folder,
            commands::pick_files,
            commands::expand_import_paths,
            commands::reveal_in_file_manager,
            commands::preview_image,
            commands::render_watermark_preview,
            commands::get_thumbnail,
            commands::get_image_exif,
            commands::analyze_photo_palette,
            commands::list_signatures,
            commands::get_signature,
            commands::save_signature,
            commands::delete_signature,
            commands::import_signature_png,
            commands::pick_signature_image,
            commands::list_postcard_emblems,
            commands::pick_postcard_emblem,
            commands::get_signature_png,
            commands::verify_signature,
            commands::reset_signature,
            commands::start_process,
            commands::cancel_process,
        ])
        .setup(|app| {
            match commands::paths::initialize(app.handle()) {
                Ok(paths) => {
                    log::info!("数据目录: {}", paths.data_dir.display());
                    log::info!("资源目录: {}", paths.resource_dir.display());

                    let mut resources = Resources::new(
                        &paths.data_dir,
                        &paths.resource_dir,
                        &paths.cache_dir,
                    );
                    resources.postcard_emblems_dir = paths.app_data_dir.join("postcard-emblems");
                    app.manage(Arc::new(Engine::new(resources)));
                }
                Err(err) => {
                    log::error!("初始化应用目录失败: {err}");
                    // Fall back to the folders of the repository so that the
                    // application stays usable.
                    let root = commands::paths::repo_root();
                    let resources = Resources::new(
                        &root.join("config"),
                        &root.join("config"),
                        &root.join(".cache").join("semi-utils"),
                    );
                    app.manage(Arc::new(Engine::new(resources)));
                }
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("无法创建 Tauri 应用")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                // Cancel every running batch before the application goes away.
                let engine = app.state::<Arc<Engine>>();
                engine.cancel(None);
            }
            _ => {}
        });
}

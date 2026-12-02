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

use std::sync::Arc;

use tauri::Manager;

use engine::{Engine, Resources};

/// Builds and runs the desktop application.
pub fn run() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,semi_utils_desktop=debug"),
    )
    .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::get_gpu_info,
            commands::list_templates,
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
            commands::start_process,
            commands::cancel_process,
        ])
        .setup(|app| {
            match commands::paths::initialize(app.handle()) {
                Ok(paths) => {
                    log::info!("数据目录: {}", paths.data_dir.display());
                    log::info!("资源目录: {}", paths.resource_dir.display());

                    // The GPU acceleration is restored from `config.ini`.
                    match commands::config::read_config(&paths.config_path) {
                        Ok(config) => {
                            engine::gpu::set_gpu_enabled(config.use_gpu);
                        }
                        Err(err) => {
                            log::warn!("无法读取配置文件, 使用默认的 GPU 设置: {err}");
                        }
                    }

                    let resources = Resources::new(
                        &paths.data_dir,
                        &paths.resource_dir,
                        &paths.cache_dir,
                    );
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

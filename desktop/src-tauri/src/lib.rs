//! Semi-Utils Pro — Tauri v2 desktop shell.
//!
//! The backend exposes the commands that the React frontend invokes (see
//! [`commands`]) and manages the Python worker that does the heavy lifting
//! (watermarking, EXIF extraction, HEIC conversion).

pub mod commands;
pub mod ini;

use std::sync::Arc;

use tauri::Manager;

use commands::worker::WorkerManager;

/// Builds and runs the desktop application.
pub fn run() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,semi_utils_desktop=debug"),
    )
    .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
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
            let handle = app.handle().clone();
            app.manage(Arc::new(WorkerManager::new(handle)));

            match commands::paths::initialize(app.handle()) {
                Ok(paths) => {
                    log::info!("数据目录: {}", paths.data_dir.display());
                    log::info!("资源目录: {}", paths.resource_dir.display());
                }
                Err(err) => log::error!("初始化应用目录失败: {err}"),
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("无法创建 Tauri 应用")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                // Stop the Python worker before the application goes away.
                let worker = app.state::<Arc<WorkerManager>>();
                worker.shutdown();
            }
            _ => {}
        });
}

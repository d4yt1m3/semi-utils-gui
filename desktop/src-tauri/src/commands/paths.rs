//! Resolution of the folders the desktop shell works with.
//!
//! * **Development builds** (`cargo tauri dev`) point at the repository itself,
//!   so editing `config/config.ini` and `config/templates/*.json` immediately
//!   affects the running application.
//! * **Release builds** keep the bundled defaults in the resource directory and
//!   copy them into the per-user application data directory on first launch.

use std::fs;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

/// Everything the backend needs to know about the folders it works with.
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Directory that holds `config.ini` and the `templates/` folder.
    pub data_dir: PathBuf,
    /// Directory that holds the *default* `config.ini` and `templates/` folder.
    pub resource_dir: PathBuf,
    /// `<data_dir>/templates`.
    pub templates_dir: PathBuf,
    /// `<data_dir>/config.ini`.
    pub config_path: PathBuf,
    /// Directory used for log files.
    pub log_dir: PathBuf,
    /// Directory used for temporary files (e.g. converted HEIC previews).
    pub cache_dir: PathBuf,
    /// Root of the application data directory (release mode only).
    pub app_data_dir: PathBuf,
    /// Root of the bundled resources (release mode only).
    pub resource_root: PathBuf,
}

impl AppPaths {
    /// Builds the paths for a development build (everything lives in the repo).
    pub fn development(repo_root: &Path) -> Self {
        let config_dir = repo_root.join("config");
        Self {
            templates_dir: config_dir.join("templates"),
            config_path: config_dir.join("config.ini"),
            data_dir: config_dir.clone(),
            resource_dir: config_dir,
            log_dir: repo_root.join("logs"),
            cache_dir: repo_root.join(".cache").join("semi-utils"),
            app_data_dir: repo_root.join(".data"),
            resource_root: repo_root.to_path_buf(),
        }
    }
}

/// Root of the git repository (the folder that contains `config/`, `core/`, ...).
///
/// In development mode this is derived from `CARGO_MANIFEST_DIR`, which points
/// at `<repo>/desktop/src-tauri`.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// `true` when the current build is a development build.
pub fn is_dev() -> bool {
    cfg!(debug_assertions)
}

/// Resolves the folders for the given application handle.
pub fn resolve(app: &AppHandle) -> Result<AppPaths, String> {
    if is_dev() {
        return Ok(AppPaths::development(&repo_root()));
    }

    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法获取应用数据目录: {e}"))?;
    let resource_root = app
        .path()
        .resource_dir()
        .map_err(|e| format!("无法获取资源目录: {e}"))?;
    let log_dir = app
        .path()
        .app_log_dir()
        .map_err(|e| format!("无法获取日志目录: {e}"))?;
    let cache_dir = app
        .path()
        .app_cache_dir()
        .map_err(|e| format!("无法获取缓存目录: {e}"))?;

    let data_dir = app_data_dir.join("config");
    let resource_dir = resource_root.join("config");

    Ok(AppPaths {
        templates_dir: data_dir.join("templates"),
        config_path: data_dir.join("config.ini"),
        data_dir,
        resource_dir,
        log_dir,
        cache_dir,
        app_data_dir,
        resource_root,
    })
}

/// Creates the application folders and copies the bundled defaults on first launch.
pub fn initialize(app: &AppHandle) -> Result<AppPaths, String> {
    let paths = resolve(app)?;

    fs::create_dir_all(&paths.data_dir)
        .map_err(|e| format!("无法创建数据目录 {}: {e}", paths.data_dir.display()))?;
    fs::create_dir_all(&paths.templates_dir).map_err(|e| {
        format!(
            "无法创建模板目录 {}: {e}",
            paths.templates_dir.display()
        )
    })?;
    if let Err(err) = fs::create_dir_all(&paths.log_dir) {
        log::warn!("无法创建日志目录 {}: {err}", paths.log_dir.display());
    }
    if let Err(err) = fs::create_dir_all(&paths.cache_dir) {
        log::warn!("无法创建缓存目录 {}: {err}", paths.cache_dir.display());
    }

    // First launch: copy the defaults shipped with the application.
    if !paths.config_path.exists() {
        let default_config = paths.resource_dir.join("config.ini");
        if default_config.exists() {
            fs::copy(&default_config, &paths.config_path).map_err(|e| {
                format!(
                    "无法复制默认配置 {} -> {}: {e}",
                    default_config.display(),
                    paths.config_path.display()
                )
            })?;
            log::info!("已初始化默认配置: {}", paths.config_path.display());
        }
    }

    if !paths.templates_dir.exists() {
        let default_templates = paths.resource_dir.join("templates");
        if default_templates.exists() {
            copy_dir(&default_templates, &paths.templates_dir).map_err(|e| {
                format!(
                    "无法复制默认模板 {} -> {}: {e}",
                    default_templates.display(),
                    paths.templates_dir.display()
                )
            })?;
            log::info!("已初始化默认模板: {}", paths.templates_dir.display());
        }
    }

    Ok(paths)
}

/// Recursively copies a directory.
pub fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// Resolves a (possibly relative) path against the repository / working directory.
pub fn resolve_user_path(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return Ok(candidate.to_path_buf());
    }

    Ok(base_directory(app).join(candidate))
}

/// Resolves a folder (input / output folder) to an absolute path.
///
/// Relative folders are resolved against the repository root (development) or
/// against the application data directory (release). The worker uses the very
/// same base, so both always agree on which folder is meant.
pub fn resolve_folder(app: &AppHandle, path: &str) -> PathBuf {
    let candidate = Path::new(path);
    if candidate.is_absolute() {
        return candidate.to_path_buf();
    }

    base_directory(app).join(candidate)
}

/// Base directory that relative paths are resolved against.
pub fn base_directory(app: &AppHandle) -> PathBuf {
    if is_dev() {
        repo_root()
    } else {
        app.path()
            .app_data_dir()
            .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn development_paths_point_at_the_repository_config() {
        let paths = AppPaths::development(Path::new("/tmp/repo"));
        assert_eq!(paths.data_dir, PathBuf::from("/tmp/repo/config"));
        assert_eq!(paths.resource_dir, PathBuf::from("/tmp/repo/config"));
        assert_eq!(paths.config_path, PathBuf::from("/tmp/repo/config/config.ini"));
        assert_eq!(
            paths.templates_dir,
            PathBuf::from("/tmp/repo/config/templates")
        );
    }

    #[test]
    fn repo_root_contains_the_config_folder() {
        let root = repo_root();
        assert!(root.join("config").exists(), "config folder missing in {root:?}");
    }

    #[test]
    fn copy_dir_copies_recursively() {
        let tmp = std::env::temp_dir().join(format!(
            "semi-utils-copy-dir-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("from/nested")).unwrap();
        fs::write(tmp.join("from/a.txt"), "a").unwrap();
        fs::write(tmp.join("from/nested/b.txt"), "b").unwrap();

        copy_dir(&tmp.join("from"), &tmp.join("to")).unwrap();

        assert!(tmp.join("to/a.txt").exists());
        assert_eq!(
            fs::read_to_string(tmp.join("to/nested/b.txt")).unwrap(),
            "b"
        );

        let _ = fs::remove_dir_all(&tmp);
    }
}

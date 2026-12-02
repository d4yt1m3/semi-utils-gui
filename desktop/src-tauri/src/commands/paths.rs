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

/// Maximum recursion depth used while looking for files.
#[cfg(test)]
const MAX_DEPTH: usize = 20;

/// Everything the backend needs to know about the folders it works with.
#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Directory that holds `config.ini` and the `templates/` folder.
    pub data_dir: PathBuf,
    /// Directory that holds the *default* `config.ini` and `templates/` folder.
    pub resource_dir: PathBuf,
    /// `<data_dir>/templates`.
    pub templates_dir: PathBuf,
    /// `<data_dir>/signatures` — the PNG signatures and their sidecars.
    pub signatures_dir: PathBuf,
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
            signatures_dir: config_dir.join("signatures"),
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
        signatures_dir: data_dir.join("signatures"),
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
    fs::create_dir_all(&paths.signatures_dir).map_err(|e| {
        format!(
            "无法创建签名目录 {}: {e}",
            paths.signatures_dir.display()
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

    // The defaults are copied whenever the template folder does not contain a
    // single `.json` file yet. The folder is created above, therefore the
    // `!exists()` check of an earlier version never fired in release builds.
    let default_templates = paths.resource_dir.join("templates");
    if ensure_default_templates(&paths.templates_dir, &default_templates)? {
        log::info!("已初始化默认模板: {}", paths.templates_dir.display());
    }

    // The signature gallery starts out empty — every signature is imported by
    // the user. The folder is created above, therefore it always exists.
    if let Err(err) = crate::commands::signatures::ensure_signature_dir(&paths.signatures_dir) {
        log::warn!("无法创建签名目录 {}: {err}", paths.signatures_dir.display());
    }

    Ok(paths)
}

/// Copies any missing bundled default templates into the user template folder.
///
/// Existing user files are never overwritten, so user edits stay intact while
/// newly added built-in templates appear automatically after an upgrade.
/// Returns `true` when at least one template file was copied.
pub fn ensure_default_templates(
    templates_dir: &Path,
    default_templates_dir: &Path,
) -> Result<bool, String> {
    if !default_templates_dir.is_dir() {
        return Ok(false);
    }

    // Development builds use the very same folder for the resources and for
    // the user templates - there is nothing to copy in that case.
    if same_directory(templates_dir, default_templates_dir) {
        return Ok(false);
    }

    copy_missing_dir(default_templates_dir, templates_dir).map_err(|e| {
        format!(
            "无法同步默认模板 {} -> {}: {e}",
            default_templates_dir.display(),
            templates_dir.display()
        )
    })
}

/// Recursively copies files from `from` to `to`, skipping files that already exist.
fn copy_missing_dir(from: &Path, to: &Path) -> std::io::Result<bool> {
    fs::create_dir_all(to)?;
    let mut copied_any = false;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            if copy_missing_dir(&entry.path(), &target)? {
                copied_any = true;
            }
        } else if !target.exists() {
            fs::copy(entry.path(), &target)?;
            copied_any = true;
        }
    }
    Ok(copied_any)
}

/// Counts the `.json` files of a folder (recursively).
#[cfg(test)]
fn count_json_files(dir: &Path) -> usize {
    fn walk(dir: &Path, depth: usize) -> usize {
        if depth > MAX_DEPTH {
            return 0;
        }

        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };

        let mut count = 0;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                count += walk(&path, depth + 1);
            } else if meta.is_file() && is_json(&path) {
                count += 1;
            }
        }

        count
    }

    walk(dir, 0)
}

/// `true` when the path points to a `.json` file.
#[cfg(test)]
fn is_json(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
}

/// `true` when both paths point to the same directory.
fn same_directory(left: &Path, right: &Path) -> bool {
    let left = fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    left == right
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
    fn copies_default_templates_into_an_existing_empty_folder() {
        // Regression test: the template folder is created *before* the
        // defaults are copied, therefore the `!exists()` check never fired and
        // release builds never received their default templates.
        let tmp = std::env::temp_dir().join(format!(
            "semi-utils-default-templates-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);

        let resource_dir = tmp.join("resource");
        let templates_dir = tmp.join("data").join("templates");
        fs::create_dir_all(resource_dir.join("templates")).unwrap();
        fs::create_dir_all(&templates_dir).unwrap();
        fs::write(
            resource_dir.join("templates").join("默认水印.json"),
            "[]",
        )
        .unwrap();

        // The folder exists but is empty -> the defaults have to be copied.
        assert!(templates_dir.exists());
        assert_eq!(count_json_files(&templates_dir), 0);

        let copied = ensure_default_templates(&templates_dir, &resource_dir.join("templates")).unwrap();
        assert!(copied);
        assert_eq!(count_json_files(&templates_dir), 1);
        assert!(templates_dir.join("默认水印.json").exists());

        // A second call must not overwrite the (already existing) templates.
        let copied = ensure_default_templates(&templates_dir, &resource_dir.join("templates")).unwrap();
        assert!(!copied);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn keeps_user_templates_and_adds_missing_defaults() {
        let tmp = std::env::temp_dir().join(format!(
            "semi-utils-keep-templates-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);

        let resource_dir = tmp.join("resource");
        let templates_dir = tmp.join("data").join("templates");
        fs::create_dir_all(resource_dir.join("templates")).unwrap();
        fs::create_dir_all(&templates_dir).unwrap();
        fs::write(resource_dir.join("templates").join("default.json"), "[\"new\"]").unwrap();
        fs::write(resource_dir.join("templates").join("mine.json"), "[\"bundled\"]").unwrap();
        fs::write(templates_dir.join("mine.json"), "[\"user-edited\"]").unwrap();

        assert!(ensure_default_templates(&templates_dir, &resource_dir.join("templates")).unwrap());
        assert!(templates_dir.join("default.json").exists());
        // User's existing file must NOT be overwritten.
        assert_eq!(
            fs::read_to_string(templates_dir.join("mine.json")).unwrap(),
            "[\"user-edited\"]"
        );
        // Subsequent calls are no-ops.
        assert!(!ensure_default_templates(&templates_dir, &resource_dir.join("templates")).unwrap());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn missing_default_templates_are_not_an_error() {
        let tmp = std::env::temp_dir().join(format!(
            "semi-utils-no-defaults-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let templates_dir = tmp.join("templates");
        fs::create_dir_all(&templates_dir).unwrap();

        assert!(!ensure_default_templates(&templates_dir, &tmp.join("nope")).unwrap());

        let _ = fs::remove_dir_all(&tmp);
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

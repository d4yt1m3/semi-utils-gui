//! Scanning of the input / output folders.
//!
//! The behaviour matches the Python implementation (`core/util.py::list_files`):
//! hidden entries and symlinks are skipped, directories are sorted by their
//! lower-cased name (descending) and files by their modification time
//! (descending). Empty directories are omitted from the result.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

/// Default list of supported file suffixes.
pub const DEFAULT_SUPPORTED_FILE_SUFFIXES: &str = ".jpeg,.jpg,.png,.heic";
/// Maximum recursion depth.
pub const MAX_DEPTH: usize = 20;

/// A single entry of the file tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct FileTreeNode {
    /// Display name of the entry.
    pub label: String,
    /// Absolute path of the entry.
    pub value: String,
    /// `true` for files, `false` for folders.
    pub is_file: bool,
    /// Children of a folder (`None` for files).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<FileTreeNode>>,
}

/// The response of the `scan_file_trees` command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct FileTreesResponse {
    pub input_files: Vec<FileTreeNode>,
    pub output_files: Vec<FileTreeNode>,
}

/// A single photo of a flat import list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct PhotoEntry {
    /// Absolute (canonical) path of the photo.
    pub path: String,
    /// File name of the photo (e.g. `IMG_0001.jpg`).
    pub name: String,
    /// Folder that contains the photo.
    pub dir: String,
    /// Size of the file in bytes.
    pub size: u64,
    /// Modification time as a unix timestamp (seconds).
    pub mtime: u64,
}

/// Parses the list of supported suffixes.
///
/// Falls back to [`DEFAULT_SUPPORTED_FILE_SUFFIXES`] when nothing is given.
pub fn parse_suffixes(suffixes: Option<&Vec<String>>) -> HashSet<String> {
    let raw = match suffixes {
        Some(list) if !list.is_empty() => list
            .iter()
            .flat_map(|item| item.split(','))
            .map(|item| item.trim().to_lowercase())
            .filter(|item| !item.is_empty())
            .collect::<Vec<_>>(),
        _ => DEFAULT_SUPPORTED_FILE_SUFFIXES
            .split(',')
            .map(|item| item.trim().to_lowercase())
            .filter(|item| !item.is_empty())
            .collect(),
    };

    raw.into_iter().collect()
}

/// Scans `root` and returns the tree of matching files.
pub fn scan_tree(root: &Path, suffixes: &HashSet<String>) -> Vec<FileTreeNode> {
    let root = match absolute_path(root) {
        Some(path) => path,
        None => return Vec::new(),
    };
    scan_dir(&root, suffixes, 0)
}

/// Scans a single directory.
fn scan_dir(dir: &Path, suffixes: &HashSet<String>, depth: usize) -> Vec<FileTreeNode> {
    if depth > MAX_DEPTH {
        log::warn!("达到最大递归深度 {MAX_DEPTH}, 跳过 {}", dir.display());
        return Vec::new();
    }

    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            log::debug!("无法读取目录 {}: {err}", dir.display());
            return Vec::new();
        }
    };

    let mut folders: Vec<(String, PathBuf)> = Vec::new();
    let mut files: Vec<(String, PathBuf, SystemTime)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name.to_string(),
            None => continue,
        };

        // Skip hidden files and folders.
        if name.starts_with('.') {
            continue;
        }

        // Skip symlinks to avoid endless recursion.
        let file_type = match fs::symlink_metadata(&path) {
            Ok(meta) => meta.file_type(),
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }

        if file_type.is_dir() {
            folders.push((name, path));
        } else if file_type.is_file() {
            let suffix = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| format!(".{}", e.to_lowercase()))
                .unwrap_or_default();
            if suffixes.contains(&suffix) {
                let modified = fs::metadata(&path)
                    .and_then(|meta| meta.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                files.push((name, path, modified));
            }
        }
    }

    // Folders: by lower-cased name, descending.
    folders.sort_by(|a, b| b.0.to_lowercase().cmp(&a.0.to_lowercase()));

    // Files: by modification time (descending), then by name (descending).
    files.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.0.to_lowercase().cmp(&a.0.to_lowercase()))
    });

    let mut result: Vec<FileTreeNode> = Vec::new();

    for (name, path) in folders {
        let children = scan_dir(&path, suffixes, depth + 1);
        if children.is_empty() {
            // Empty folders are not shown.
            continue;
        }
        result.push(FileTreeNode {
            label: name,
            value: path.to_string_lossy().to_string(),
            is_file: false,
            children: Some(children),
        });
    }

    for (name, path, _) in files {
        result.push(FileTreeNode {
            label: name,
            value: path.to_string_lossy().to_string(),
            is_file: true,
            children: None,
        });
    }

    result
}

/// Expands the given paths into a flat list of photos.
///
/// * A path that points to a file is taken over when its suffix is supported.
/// * A path that points to a folder is walked recursively (hidden entries and
///   symlinks are skipped, the maximum depth is [`MAX_DEPTH`]).
///
/// The resulting paths are canonicalized and duplicates are removed, the list
/// is sorted by modification time (descending) and name (descending).
pub fn expand_paths(paths: &[String], suffixes: &HashSet<String>) -> Vec<PhotoEntry> {
    let mut photos: Vec<RawPhoto> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for raw in paths {
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }

        let candidate = Path::new(raw);
        let Ok(meta) = fs::symlink_metadata(candidate) else {
            log::debug!("忽略不存在的路径: {raw}");
            continue;
        };

        // Symlinks are skipped to avoid endless recursion.
        if meta.file_type().is_symlink() {
            continue;
        }

        if meta.is_dir() {
            collect_directory(candidate, suffixes, 0, &mut photos, &mut seen);
        } else if meta.is_file() {
            collect_file(candidate, suffixes, &mut photos, &mut seen);
        }
    }

    // Files: by modification time (descending), then by name (descending).
    photos.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| b.entry.name.to_lowercase().cmp(&a.entry.name.to_lowercase()))
            .then_with(|| a.entry.path.cmp(&b.entry.path))
    });

    photos.into_iter().map(|photo| photo.entry).collect()
}

/// A photo together with its (high resolution) modification time.
struct RawPhoto {
    entry: PhotoEntry,
    modified: SystemTime,
}

/// Walks a directory and collects every matching file.
fn collect_directory(
    dir: &Path,
    suffixes: &HashSet<String>,
    depth: usize,
    photos: &mut Vec<RawPhoto>,
    seen: &mut HashSet<String>,
) {
    if depth > MAX_DEPTH {
        log::warn!("达到最大递归深度 {MAX_DEPTH}, 跳过 {}", dir.display());
        return;
    }

    let Ok(read_dir) = fs::read_dir(dir) else {
        log::debug!("无法读取目录 {}", dir.display());
        return;
    };

    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };

        // Skip hidden files and folders.
        if name.starts_with('.') {
            continue;
        }

        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };

        // Skip symlinks to avoid endless recursion.
        if meta.file_type().is_symlink() {
            continue;
        }

        if meta.is_dir() {
            collect_directory(&path, suffixes, depth + 1, photos, seen);
        } else if meta.is_file() {
            collect_file(&path, suffixes, photos, seen);
        }
    }
}

/// Adds a single file to the list (when its suffix is supported).
fn collect_file(
    path: &Path,
    suffixes: &HashSet<String>,
    photos: &mut Vec<RawPhoto>,
    seen: &mut HashSet<String>,
) {
    if !matches_suffix(path, suffixes) {
        return;
    }

    let canonical = canonicalize(path);
    let key = canonical.to_string_lossy().to_string();

    // Deduplicate: the same photo may be imported twice.
    if !seen.insert(key.clone()) {
        return;
    }

    let meta = fs::metadata(path).ok();
    let size = meta.as_ref().map(|meta| meta.len()).unwrap_or(0);
    let modified = meta
        .as_ref()
        .and_then(|meta| meta.modified().ok())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let mtime = modified
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);

    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let dir = canonical
        .parent()
        .map(|parent| parent.to_string_lossy().to_string())
        .unwrap_or_default();

    photos.push(RawPhoto {
        entry: PhotoEntry {
            path: key,
            name,
            dir,
            size,
            mtime,
        },
        modified,
    });
}

/// `true` when the extension of the path is part of the supported suffixes.
///
/// The suffixes may be given with or without a leading dot (`.jpg` / `jpg`).
fn matches_suffix(path: &Path, suffixes: &HashSet<String>) -> bool {
    let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
        return false;
    };
    let extension = extension.to_lowercase();

    suffixes.iter().any(|suffix| {
        let suffix = suffix.trim().to_lowercase();
        let suffix = suffix.strip_prefix('*').unwrap_or(&suffix).trim();
        let suffix = suffix.strip_prefix('.').unwrap_or(suffix).to_lowercase();
        suffix == extension
    })
}

/// Turns a (possibly relative) path into a canonical one.
fn canonicalize(path: &Path) -> PathBuf {
    fs::canonicalize(path)
        .ok()
        .or_else(|| absolute_path(path))
        .unwrap_or_else(|| path.to_path_buf())
}

/// Turns a (possibly relative) path into an absolute one.
fn absolute_path(path: &Path) -> Option<PathBuf> {
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    std::path::absolute(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Duration;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("semi-utils-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_suffixes_with_fallback() {
        let custom = vec![".JPG".to_string(), ".png".to_string()];
        let parsed = parse_suffixes(Some(&custom));
        assert!(parsed.contains(".jpg"));
        assert!(parsed.contains(".png"));
        assert!(!parsed.contains(".heic"));

        let fallback = parse_suffixes(None);
        assert!(fallback.contains(".jpeg"));
        assert!(fallback.contains(".heic"));
    }

    #[test]
    fn scans_files_and_folders() {
        let dir = temp_dir("scan");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.jpg"), "x").unwrap();
        fs::write(dir.join("b.txt"), "x").unwrap();
        fs::write(dir.join("sub/c.jpg"), "x").unwrap();
        fs::write(dir.join(".hidden.jpg"), "x").unwrap();

        let suffixes = parse_suffixes(None);
        let tree = scan_tree(&dir, &suffixes);

        let folder = tree
            .iter()
            .find(|node| node.label == "sub")
            .expect("folder missing");
        assert!(!folder.is_file);
        assert_eq!(folder.children.as_ref().unwrap().len(), 1);
        assert!(std::path::Path::new(&folder.value).is_absolute());

        let file = tree.iter().find(|node| node.label == "a.jpg").unwrap();
        assert!(file.is_file);
        assert!(file.children.is_none());

        assert!(!tree.iter().any(|node| node.label == "b.txt"));
        assert!(!tree.iter().any(|node| node.label.starts_with('.')));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn omits_empty_folders() {
        let dir = temp_dir("empty");
        fs::create_dir_all(dir.join("empty")).unwrap();
        fs::create_dir_all(dir.join("only-txt")).unwrap();
        fs::write(dir.join("only-txt/a.txt"), "x").unwrap();
        fs::write(dir.join("root.jpg"), "x").unwrap();

        let tree = scan_tree(&dir, &parse_suffixes(None));
        assert!(!tree.iter().any(|node| node.label == "empty"));
        assert!(!tree.iter().any(|node| node.label == "only-txt"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sorts_files_by_modification_time() {
        let dir = temp_dir("sort");
        let old = dir.join("old.jpg");
        let new = dir.join("new.jpg");
        fs::write(&old, "x").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        fs::write(&new, "x").unwrap();

        let tree = scan_tree(&dir, &parse_suffixes(None));
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].label, "new.jpg");
        assert_eq!(tree[1].label, "old.jpg");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_folder_returns_empty_tree() {
        let dir = temp_dir("missing");
        let tree = scan_tree(&dir.join("does-not-exist"), &parse_suffixes(None));
        assert!(tree.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn node_serializes_without_children_for_files() {
        let node = FileTreeNode {
            label: "a.jpg".to_string(),
            value: "/tmp/a.jpg".to_string(),
            is_file: true,
            children: None,
        };
        let json = serde_json::to_string(&node).unwrap();
        assert!(!json.contains("children"), "{json}");
        assert!(json.contains("\"is_file\":true"), "{json}");
    }

    #[test]
    fn expands_mixed_files_and_nested_folders() {
        let dir = temp_dir("expand");
        fs::create_dir_all(dir.join("sub/deep")).unwrap();
        fs::write(dir.join("a.jpg"), "x").unwrap();
        fs::write(dir.join("notes.txt"), "x").unwrap();
        fs::write(dir.join("sub/b.png"), "x").unwrap();
        fs::write(dir.join("sub/deep/c.jpg"), "x").unwrap();
        fs::write(dir.join(".hidden.jpg"), "x").unwrap();

        let suffixes = parse_suffixes(None);
        let entries = expand_paths(&[dir.to_string_lossy().to_string()], &suffixes);

        let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names.contains(&"a.jpg"), "{names:?}");
        assert!(names.contains(&"b.png"), "{names:?}");
        assert!(names.contains(&"c.jpg"), "{names:?}");
        assert!(!names.contains(&"notes.txt"), "{names:?}");
        assert!(!names.contains(&".hidden.jpg"), "{names:?}");

        // Every entry carries the meta data of the file.
        for entry in &entries {
            assert!(Path::new(&entry.path).is_absolute(), "{entry:?}");
            assert!(entry.size > 0, "{entry:?}");
            assert!(!entry.dir.is_empty(), "{entry:?}");
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deduplicates_expanded_paths() {
        let dir = temp_dir("dedup");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.jpg"), "x").unwrap();
        fs::write(dir.join("sub/b.jpg"), "x").unwrap();

        let suffixes = parse_suffixes(None);
        let file = dir.join("a.jpg").to_string_lossy().to_string();
        let entries = expand_paths(
            &[
                dir.to_string_lossy().to_string(),
                file.clone(),
                dir.join("sub").to_string_lossy().to_string(),
                file,
            ],
            &suffixes,
        );

        assert_eq!(entries.len(), 2, "{entries:?}");
        let paths: HashSet<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
        assert_eq!(paths.len(), 2, "{entries:?}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_supported_suffixes_are_expanded() {
        let dir = temp_dir("suffixes");
        fs::write(dir.join("a.jpg"), "x").unwrap();
        fs::write(dir.join("b.txt"), "x").unwrap();

        let suffixes = parse_suffixes(Some(&vec![".txt".to_string()]));
        let entries = expand_paths(&[dir.to_string_lossy().to_string()], &suffixes);

        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries[0].name, "b.txt");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn expanded_paths_are_sorted_by_modification_time() {
        let dir = temp_dir("expand-sort");
        let old = dir.join("old.jpg");
        let new = dir.join("new.jpg");
        fs::write(&old, "x").unwrap();
        std::thread::sleep(Duration::from_millis(20));
        fs::write(&new, "x").unwrap();

        let entries = expand_paths(&[dir.to_string_lossy().to_string()], &parse_suffixes(None));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "new.jpg");
        assert_eq!(entries[1].name, "old.jpg");
        assert!(entries[0].mtime >= entries[1].mtime);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_paths_are_ignored() {
        let entries = expand_paths(
            &[
                "/definitely/missing/folder".to_string(),
                "".to_string(),
            ],
            &parse_suffixes(None),
        );
        assert!(entries.is_empty());
    }
}

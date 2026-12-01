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
        assert!(folder.value.starts_with('/'));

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
}

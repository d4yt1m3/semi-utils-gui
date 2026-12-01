//! CRUD operations for the render templates (`templates/<name>.json`).

use std::fs;
use std::path::{Path, PathBuf};

/// Rejects template names that could escape the templates folder.
pub fn validate_template_name(template_name: &str) -> Result<(), String> {
    let name = template_name.trim();

    if name.is_empty() {
        return Err("模板名称不能为空".to_string());
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!("模板名称不能包含路径分隔符: {template_name}"));
    }
    if name.contains("..") {
        return Err(format!("模板名称不能包含 '..': {template_name}"));
    }
    if name.contains('\0') {
        return Err("模板名称不能包含空字符".to_string());
    }
    if name == "." {
        return Err("模板名称无效: .".to_string());
    }

    Ok(())
}

/// Absolute path of the template file.
pub fn template_path(templates_dir: &Path, template_name: &str) -> Result<PathBuf, String> {
    validate_template_name(template_name)?;
    Ok(templates_dir.join(format!("{}.json", template_name.trim())))
}

/// Lists every available template name (without the `.json` suffix).
pub fn list_templates(templates_dir: &Path) -> Vec<String> {
    let mut names = Vec::new();

    if let Ok(entries) = fs::read_dir(templates_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                names.push(stem.to_string());
            }
        }
    }

    names.sort();
    names
}

/// Reads the raw content of a template.
pub fn get_template_content(templates_dir: &Path, template_name: &str) -> Result<String, String> {
    let path = template_path(templates_dir, template_name)?;
    fs::read_to_string(&path).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            format!("模板不存在: {template_name}")
        } else {
            format!("无法读取模板 {template_name}: {err}")
        }
    })
}

/// Creates a new template. Fails when the template already exists.
pub fn create_template(
    templates_dir: &Path,
    template_name: &str,
    content: &str,
) -> Result<(), String> {
    let path = template_path(templates_dir, template_name)?;

    if path.exists() {
        return Err(format!("模板已存在: {template_name}"));
    }

    fs::create_dir_all(templates_dir)
        .map_err(|e| format!("无法创建模板目录 {}: {e}", templates_dir.display()))?;

    let content = if content.trim().is_empty() {
        "[]"
    } else {
        content
    };

    fs::write(&path, content).map_err(|e| format!("无法写入模板 {template_name}: {e}"))
}

/// Overwrites the content of an existing template (or creates it).
pub fn save_template(
    templates_dir: &Path,
    template_name: &str,
    content: &str,
) -> Result<(), String> {
    let path = template_path(templates_dir, template_name)?;

    fs::create_dir_all(templates_dir)
        .map_err(|e| format!("无法创建模板目录 {}: {e}", templates_dir.display()))?;

    fs::write(&path, content).map_err(|e| format!("无法写入模板 {template_name}: {e}"))
}

/// Deletes a template. The last remaining template can not be deleted.
pub fn delete_template(templates_dir: &Path, template_name: &str) -> Result<(), String> {
    let path = template_path(templates_dir, template_name)?;

    if !path.exists() {
        return Err(format!("模板不存在: {template_name}"));
    }

    let remaining = list_templates(templates_dir)
        .into_iter()
        .filter(|name| name != template_name.trim())
        .count();

    if remaining == 0 {
        return Err("无法删除最后一个模板".to_string());
    }

    fs::remove_file(&path).map_err(|e| format!("无法删除模板 {template_name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("semi-utils-templates-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn lists_templates_sorted() {
        let dir = temp_dir("list");
        fs::write(dir.join("b.json"), "[]").unwrap();
        fs::write(dir.join("a.json"), "[]").unwrap();
        fs::write(dir.join("ignore.txt"), "nope").unwrap();

        assert_eq!(list_templates(&dir), vec!["a".to_string(), "b".to_string()]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_template_content() {
        let dir = temp_dir("read");
        fs::write(dir.join("标准水印.json"), "[]").unwrap();
        assert_eq!(
            get_template_content(&dir, "标准水印").unwrap(),
            "[]"
        );
        assert!(get_template_content(&dir, "不存在").is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn creates_template_and_rejects_duplicates() {
        let dir = temp_dir("create");
        create_template(&dir, "新模板", "[]").unwrap();
        assert!(dir.join("新模板.json").exists());

        let error = create_template(&dir, "新模板", "[]").unwrap_err();
        assert!(error.contains("已存在"), "{error}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_dangerous_template_names() {
        let dir = temp_dir("danger");
        for name in ["a/b", "a\\b", "..", "../evil", ""] {
            assert!(
                create_template(&dir, name, "[]").is_err(),
                "expected {name:?} to be rejected"
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deletes_template_but_keeps_the_last_one() {
        let dir = temp_dir("delete");
        create_template(&dir, "a", "[]").unwrap();
        create_template(&dir, "b", "[]").unwrap();

        delete_template(&dir, "a").unwrap();
        assert!(!dir.join("a.json").exists());

        let error = delete_template(&dir, "b").unwrap_err();
        assert!(error.contains("最后一个"), "{error}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saves_template_content() {
        let dir = temp_dir("save");
        save_template(&dir, "x", "[1]").unwrap();
        assert_eq!(get_template_content(&dir, "x").unwrap(), "[1]");
        let _ = fs::remove_dir_all(&dir);
    }
}

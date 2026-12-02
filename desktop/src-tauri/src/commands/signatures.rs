//! CRUD operations for the PNG signatures (`<data_dir>/signatures/`).
//!
//! A signature consists of
//!
//! * a transparent PNG (`<id>.png`) inside the signature folder, and
//! * a sidecar (`<id>.json`) that describes the placement of the PNG.
//!
//! The gallery starts out empty: every signature is imported by the user from
//! a PNG on the disk. The imports are copied into the data directory, so they
//! keep working when the original file is moved or deleted.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::engine::signature::{
    default_spec, SignatureAnchor, SignatureSizeMode, SignatureSpec,
};

/// The response of the `list_signatures` command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SignatureListResponse {
    /// Every signature of the folder.
    pub signatures: Vec<SignatureSpec>,
    /// The absolute path of the signature folder.
    pub signatures_dir: String,
    /// The identifiers of the built-in signatures.
    pub builtin_ids: Vec<String>,
}

/// The response of the `verify_signature` command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SignatureVerifyResponse {
    /// The identifier of the signature.
    pub id: String,
    /// `true` when the PNG exists and can be decoded.
    pub ok: bool,
    /// The width of the PNG in pixels (`0` when it could not be read).
    pub width: u32,
    /// The height of the PNG in pixels (`0` when it could not be read).
    pub height: u32,
    /// The reason the signature is not usable (empty when it is).
    pub error: String,
}

/// The payload accepted by the `import_signature_png` command.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ImportSignaturePayload {
    /// The absolute path of the PNG that should be imported.
    pub path: String,
    /// The identifier of the new signature (defaults to the file name).
    pub id: Option<String>,
    /// The display name of the new signature.
    pub name: Option<String>,
}

/// Rejects identifiers that could escape the signature folder.
pub fn validate_signature_id(id: &str) -> Result<(), String> {
    let id = id.trim();

    if id.is_empty() {
        return Err("签名 ID 不能为空".to_string());
    }
    if id.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err(format!("签名 ID 不能包含路径分隔符: {id}"));
    }
    if id.contains("..") {
        return Err(format!("签名 ID 不能包含 '..': {id}"));
    }
    if id.contains('\0') {
        return Err("签名 ID 不能包含空字符".to_string());
    }
    if id == "." {
        return Err("签名 ID 无效: .".to_string());
    }

    Ok(())
}

/// The absolute path of the PNG of a signature.
pub fn signature_png_path(signatures_dir: &Path, id: &str) -> Result<PathBuf, String> {
    validate_signature_id(id)?;
    Ok(signatures_dir.join(format!("{}.png", id.trim())))
}

/// The absolute path of the sidecar of a signature.
pub fn signature_sidecar_path(signatures_dir: &Path, id: &str) -> Result<PathBuf, String> {
    validate_signature_id(id)?;
    Ok(signatures_dir.join(format!("{}.json", id.trim())))
}

/// Lists every signature of the folder.
///
/// Every signature of the folder is a user import; a PNG without a sidecar
/// still shows up (with the default placement) so that a signature never
/// disappears from the gallery.
pub fn list_signatures(signatures_dir: &Path) -> SignatureListResponse {
    let mut signatures: Vec<SignatureSpec> = Vec::new();
    let mut builtin_ids: Vec<String> = Vec::new();

    let mut ids: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(signatures_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_json = path.extension().and_then(|e| e.to_str()) == Some("json");
            let is_png = path.extension().and_then(|e| e.to_str()) == Some("png");
            if !is_json && !is_png {
                continue;
            }
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                ids.push(stem.to_string());
            }
        }
    }
    ids.sort();
    ids.dedup();

    for id in &ids {
        let sidecar = signatures_dir.join(format!("{id}.json"));
        let mut spec = match fs::read_to_string(&sidecar)
            .ok()
            .and_then(|content| serde_json::from_str::<SignatureSpec>(&content).ok())
        {
            Some(spec) => spec,
            None => default_spec(id),
        };
        spec.id = id.clone();
        if spec.png.trim().is_empty() {
            spec.png = format!("{id}.png");
        }
        if spec.name.trim().is_empty() {
            spec.name = id.clone();
        }
        signatures.push(spec);
    }

    for spec in &signatures {
        if spec.builtin && !builtin_ids.contains(&spec.id) {
            builtin_ids.push(spec.id.clone());
        }
    }

    SignatureListResponse {
        signatures,
        signatures_dir: signatures_dir.to_string_lossy().to_string(),
        builtin_ids,
    }
}

/// Reads the spec of a signature.
pub fn get_signature(signatures_dir: &Path, id: &str) -> Result<SignatureSpec, String> {
    let sidecar = signature_sidecar_path(signatures_dir, id)?;
    if sidecar.is_file() {
        let content =
            fs::read_to_string(&sidecar).map_err(|err| format!("无法读取签名 {id}: {err}"))?;
        let mut spec: SignatureSpec = serde_json::from_str(&content)
            .map_err(|err| format!("签名 {id} 不是合法的 JSON: {err}"))?;
        spec.id = id.trim().to_string();
        if spec.png.trim().is_empty() {
            spec.png = format!("{}.png", id.trim());
        }
        return Ok(spec);
    }

    Err(format!("签名不存在: {id}"))
}

/// Verifies that the PNG of a signature exists and can be decoded.
///
/// The check is used by the frontend to warn the user about a signature that
/// would silently be skipped during the export.
pub fn verify_signature(signatures_dir: &Path, id: &str) -> SignatureVerifyResponse {
    let mut response = SignatureVerifyResponse {
        id: id.trim().to_string(),
        ok: false,
        width: 0,
        height: 0,
        error: String::new(),
    };

    let path = match signature_png_path(signatures_dir, id) {
        Ok(path) => path,
        Err(err) => {
            response.error = err;
            return response;
        }
    };

    if !path.is_file() {
        response.error = format!("找不到签名图片: {}", path.display());
        return response;
    }

    let file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(err) => {
            response.error = format!("无法读取签名图片 {}: {err}", path.display());
            return response;
        }
    };

    match ::image::ImageReader::with_format(std::io::BufReader::new(file), ::image::ImageFormat::Png)
        .decode()
    {
        Ok(image) => {
            response.ok = true;
            response.width = image.width();
            response.height = image.height();
        }
        Err(err) => {
            response.error = format!("无法读取签名图片 {}: {err}", path.display());
        }
    }

    response
}

/// Restores the default placement of a signature.
///
/// The PNG of the signature is never touched — only the placement options are
/// reset to their defaults.
pub fn reset_signature(signatures_dir: &Path, id: &str) -> Result<SignatureSpec, String> {
    validate_signature_id(id)?;

    let mut spec = default_spec(id);
    // The name of the user is kept — it is not a placement option.
    if let Ok(stored) = get_signature(signatures_dir, id) {
        if !stored.name.trim().is_empty() {
            spec.name = stored.name;
        }
    }

    save_signature(signatures_dir, id, &spec)
}

/// Writes the spec of a signature.
pub fn save_signature(
    signatures_dir: &Path,
    id: &str,
    spec: &SignatureSpec,
) -> Result<SignatureSpec, String> {
    validate_signature_id(id)?;
    let sidecar = signature_sidecar_path(signatures_dir, id)?;

    fs::create_dir_all(signatures_dir)
        .map_err(|err| format!("无法创建签名目录 {}: {err}", signatures_dir.display()))?;

    let mut stored = spec.clone();
    stored.id = id.trim().to_string();
    if stored.png.trim().is_empty() {
        stored.png = format!("{}.png", id.trim());
    }
    if stored.name.trim().is_empty() {
        stored.name = id.trim().to_string();
    }

    let content = serde_json::to_string_pretty(&stored)
        .map_err(|err| format!("无法序列化签名 {id}: {err}"))?;
    fs::write(&sidecar, content).map_err(|err| format!("无法写入签名 {id}: {err}"))?;

    Ok(stored)
}

/// Deletes a signature (the sidecar and the PNG).
///
/// The built-in signatures can be deleted as well — the user is free to
/// replace them with their own.
pub fn delete_signature(signatures_dir: &Path, id: &str) -> Result<(), String> {
    validate_signature_id(id)?;
    let sidecar = signature_sidecar_path(signatures_dir, id)?;
    let png = signature_png_path(signatures_dir, id)?;

    let mut removed = false;
    if sidecar.is_file() {
        fs::remove_file(&sidecar).map_err(|err| format!("无法删除签名 {id}: {err}"))?;
        removed = true;
    }
    if png.is_file() {
        fs::remove_file(&png).map_err(|err| format!("无法删除签名图片 {id}: {err}"))?;
        removed = true;
    }

    if !removed {
        return Err(format!("签名不存在: {id}"));
    }
    Ok(())
}

/// Copies a PNG into the signature folder and writes the sidecar.
///
/// The PNG is copied (not referenced) so that the signature keeps working
/// when the original file is moved or deleted.
pub fn import_signature_png(
    signatures_dir: &Path,
    payload: &ImportSignaturePayload,
) -> Result<SignatureSpec, String> {
    let source = PathBuf::from(payload.path.trim());
    if !source.is_file() {
        return Err(format!("路径不存在: {}", source.display()));
    }

    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    if extension != "png" {
        return Err("签名图片必须是 PNG 文件".to_string());
    }

    // Verify that the file really is a PNG that the engine can decode.
    let file = fs::File::open(&source).map_err(|err| err.to_string())?;
    ::image::ImageReader::with_format(std::io::BufReader::new(file), ::image::ImageFormat::Png)
        .decode()
        .map_err(|err| format!("无法读取签名图片 {}: {err}", source.display()))?;

    let id = payload
        .id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .unwrap_or_else(|| {
            source
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or("signature")
                .to_string()
        });
    validate_signature_id(&id)?;

    fs::create_dir_all(signatures_dir)
        .map_err(|err| format!("无法创建签名目录 {}: {err}", signatures_dir.display()))?;

    let mut number = 1;
    let (id, target) = loop {
        let candidate = if number == 1 {
            id.clone()
        } else {
            format!("{id} ({number})")
        };
        let target = signature_png_path(signatures_dir, &candidate)?;
        if signature_sidecar_path(signatures_dir, &candidate)?.exists() {
            number += 1;
            continue;
        }
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(mut output) => {
                if let Err(err) = fs::File::open(&source)
                    .and_then(|mut input| std::io::copy(&mut input, &mut output))
                {
                    drop(output);
                    let _ = fs::remove_file(&target);
                    return Err(format!("无法复制签名图片 {}: {err}", target.display()));
                }
                break (candidate, target);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                number += 1;
            }
            Err(err) => return Err(format!("无法创建签名图片 {}: {err}", target.display())),
        }
    };

    let name = payload
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .unwrap_or_else(|| id.clone());

    let result = save_signature(
        signatures_dir,
        &id,
        &SignatureSpec {
            id: id.clone(),
            name,
            png: format!("{id}.png"),
            anchor: SignatureAnchor::BottomRight,
            size_mode: SignatureSizeMode::Percent,
            ..SignatureSpec::default()
        },
    );
    if result.is_err() {
        let _ = fs::remove_file(target);
    }
    result
}

/// Makes sure the signature folder exists.
///
/// The gallery starts out empty — every signature is imported by the user —
/// therefore there is nothing to seed. The function only creates the folder.
pub fn ensure_signature_dir(signatures_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(signatures_dir)
        .map_err(|err| format!("无法创建签名目录 {}: {err}", signatures_dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "semi-utils-signatures-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn rejects_dangerous_signature_ids() {
        for id in ["a/b", "a\\b", "..", "../evil", "", "."] {
            assert!(
                validate_signature_id(id).is_err(),
                "expected {id:?} to be rejected"
            );
        }
        assert!(validate_signature_id("my-signature").is_ok());
    }

    #[test]
    fn saves_and_reads_a_signature() {
        let dir = temp_dir("save");
        let spec = SignatureSpec {
            id: "mine".to_string(),
            name: "我的签名".to_string(),
            anchor: SignatureAnchor::TopLeft,
            width: 25.0,
            ..SignatureSpec::default()
        };
        save_signature(&dir, "mine", &spec).unwrap();

        let read = get_signature(&dir, "mine").unwrap();
        assert_eq!(read.name, "我的签名");
        assert_eq!(read.anchor, SignatureAnchor::TopLeft);
        assert_eq!(read.width, 25.0);
        assert_eq!(read.png, "mine.png");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deletes_a_signature() {
        let dir = temp_dir("delete");
        save_signature(&dir, "x", &SignatureSpec::default()).unwrap();
        fs::write(dir.join("x.png"), b"not really a png").unwrap();

        delete_signature(&dir, "x").unwrap();
        assert!(!dir.join("x.json").exists());
        assert!(!dir.join("x.png").exists());

        assert!(delete_signature(&dir, "x").is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_the_signatures_of_a_folder() {
        let dir = temp_dir("list");
        save_signature(&dir, "b", &SignatureSpec::default()).unwrap();
        save_signature(&dir, "a", &SignatureSpec::default()).unwrap();

        let list = list_signatures(&dir);
        assert_eq!(list.signatures.len(), 2);
        assert_eq!(list.signatures[0].id, "a");
        assert_eq!(list.signatures[1].id, "b");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn imports_a_png() {
        let dir = temp_dir("import");
        let source = dir.join("artwork.png");
        // A 1x1 transparent PNG.
        let bytes: [u8; 67] = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        fs::write(&source, bytes).unwrap();

        let payload = ImportSignaturePayload {
            path: source.to_string_lossy().to_string(),
            id: Some("my-art".to_string()),
            name: Some("作品签名".to_string()),
        };
        let spec = import_signature_png(&dir, &payload).unwrap();
        assert_eq!(spec.id, "my-art");
        assert_eq!(spec.name, "作品签名");
        assert!(dir.join("my-art.png").is_file());
        assert!(dir.join("my-art.json").is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_a_non_png_import() {
        let dir = temp_dir("reject");
        let source = dir.join("artwork.jpg");
        fs::write(&source, b"not an image").unwrap();

        let payload = ImportSignaturePayload {
            path: source.to_string_lossy().to_string(),
            id: None,
            name: None,
        };
        assert!(import_signature_png(&dir, &payload).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_gallery_starts_out_empty() {
        let dir = temp_dir("empty-gallery");
        ensure_signature_dir(&dir).unwrap();

        let list = list_signatures(&dir);
        assert!(list.signatures.is_empty(), "the gallery must start empty");
        assert!(list.builtin_ids.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_png_without_a_sidecar_still_shows_up() {
        let dir = temp_dir("orphan-png");
        fs::write(dir.join("mine.png"), b"png").unwrap();

        let list = list_signatures(&dir);
        assert_eq!(list.signatures.len(), 1);
        assert_eq!(list.signatures[0].id, "mine");
        assert_eq!(list.signatures[0].png, "mine.png");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn verifies_a_signature() {
        let dir = temp_dir("verify");
        let source = dir.join("artwork.png");
        // A 1x1 transparent PNG.
        let bytes: [u8; 67] = [
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00,
            0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        fs::write(&source, bytes).unwrap();
        fs::copy(&source, dir.join("ok.png")).unwrap();

        let result = verify_signature(&dir, "ok");
        assert!(result.ok, "{}", result.error);
        assert_eq!((result.width, result.height), (1, 1));

        // A missing PNG is reported.
        let missing = verify_signature(&dir, "nope");
        assert!(!missing.ok);
        assert!(!missing.error.is_empty());

        // A broken PNG is reported as well.
        fs::write(dir.join("broken.png"), b"not a png").unwrap();
        let broken = verify_signature(&dir, "broken");
        assert!(!broken.ok);
        assert!(!broken.error.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resets_the_placement_of_a_signature() {
        let dir = temp_dir("reset");
        fs::write(dir.join("mine.png"), b"png").unwrap();
        save_signature(
            &dir,
            "mine",
            &SignatureSpec {
                id: "mine".to_string(),
                name: "我的签名".to_string(),
                anchor: SignatureAnchor::TopLeft,
                width: 42.0,
                offset_x: 12.0,
                ..SignatureSpec::default()
            },
        )
        .unwrap();

        let reset = reset_signature(&dir, "mine").unwrap();
        assert_eq!(reset.anchor, SignatureAnchor::BottomRight);
        assert_eq!(reset.width, SignatureSpec::default().width);
        assert_eq!(reset.offset_x, 0.0);
        // The name is not a placement option — it survives the reset.
        assert_eq!(reset.name, "我的签名");
        // The PNG is never touched.
        assert!(dir.join("mine.png").is_file());

        let _ = fs::remove_dir_all(&dir);
    }
}

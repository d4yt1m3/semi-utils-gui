//! Reading and writing `config.ini`.
//!
//! The file format is shared with the Python worker, therefore the `[DEFAULT]`
//! and `[render]` sections are kept intact and unknown keys are preserved.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ini::{format_bool, Ini};

/// Default input folder.
pub const DEFAULT_INPUT_FOLDER: &str = "./input";
/// Default output folder.
pub const DEFAULT_OUTPUT_FOLDER: &str = "./output";
/// Default JPEG quality.
pub const DEFAULT_QUALITY: i64 = 90;
/// Default chroma subsampling.
pub const DEFAULT_SUBSAMPLING: i64 = 2;
/// Default list of supported file suffixes.
pub const DEFAULT_SUPPORTED_FILE_SUFFIXES: &str = ".jpeg,.jpg,.png,.heic";
/// Default template name.
pub const DEFAULT_TEMPLATE_NAME: &str = "标准水印";
/// Default state of the GPU acceleration.
pub const DEFAULT_USE_GPU: bool = false;

/// The `[DEFAULT]` section of `config.ini`.
const SECTION_DEFAULT: &str = "DEFAULT";
/// The `[render]` section of `config.ini`.
const SECTION_RENDER: &str = "render";

/// The subset of `config.ini` the desktop shell cares about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct AppConfig {
    pub input_folder: String,
    pub output_folder: String,
    pub override_existed: bool,
    pub quality: i64,
    pub subsampling: i64,
    pub supported_file_suffixes: String,
    pub template_name: String,
    /// `true` when the GPU acceleration is switched on.
    pub use_gpu: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            input_folder: DEFAULT_INPUT_FOLDER.to_string(),
            output_folder: DEFAULT_OUTPUT_FOLDER.to_string(),
            override_existed: false,
            quality: DEFAULT_QUALITY,
            subsampling: DEFAULT_SUBSAMPLING,
            supported_file_suffixes: DEFAULT_SUPPORTED_FILE_SUFFIXES.to_string(),
            template_name: DEFAULT_TEMPLATE_NAME.to_string(),
            use_gpu: DEFAULT_USE_GPU,
        }
    }
}

/// The payload accepted by the `save_config` command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct SaveConfigPayload {
    #[serde(default)]
    pub input_folder: String,
    #[serde(default)]
    pub output_folder: String,
    #[serde(default)]
    pub override_existed: bool,
    #[serde(default = "default_quality", deserialize_with = "flexible_i64")]
    pub quality: i64,
    #[serde(default)]
    pub template_name: String,
    #[serde(default)]
    pub template: String,
    /// Chroma subsampling (`0` = 4:4:4, `1` = 4:2:2, `2` = 4:2:0).
    #[serde(default)]
    pub subsampling: Option<u8>,
    /// `true` when the GPU acceleration should be used.
    #[serde(default)]
    pub use_gpu: Option<bool>,
}

fn default_quality() -> i64 {
    DEFAULT_QUALITY
}

/// The payload accepted by the `start_process` command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct StartProcessPayload {
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub input_folder: String,
    #[serde(default)]
    pub output_folder: String,
    #[serde(default)]
    pub template_name: String,
    #[serde(default)]
    pub override_existed: bool,
    #[serde(default = "default_quality", deserialize_with = "flexible_i64")]
    pub quality: i64,
    #[serde(default = "default_subsampling", deserialize_with = "flexible_i64")]
    pub subsampling: i64,
    /// Style overrides that are handed over to the renderer.
    #[serde(default)]
    pub style_overrides: Option<serde_json::Value>,
}

fn default_subsampling() -> i64 {
    DEFAULT_SUBSAMPLING
}

/// The payload accepted by the `render_watermark_preview` command.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct RenderPreviewPayload {
    /// Path of the photo that should be rendered.
    pub path: String,
    /// Name of the template that should be used.
    #[serde(default)]
    pub template_name: Option<String>,
    /// Content of the template that should be used.
    #[serde(default)]
    pub template_content: Option<String>,
    /// Style overrides that are handed over to the renderer.
    #[serde(default)]
    pub style_overrides: Option<serde_json::Value>,
    /// Maximum size (width / height) of the preview.
    #[serde(default)]
    pub max_size: Option<u32>,
}

/// Accepts both numbers and numeric strings (the UI may send either).
fn flexible_i64<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de::Error as _;

    #[derive(Deserialize)]
    #[serde(untagged)]
    enum NumberOrString {
        Number(i64),
        Float(f64),
        Text(String),
    }

    match NumberOrString::deserialize(deserializer)? {
        NumberOrString::Number(value) => Ok(value),
        NumberOrString::Float(value) => Ok(value as i64),
        NumberOrString::Text(value) => value
            .trim()
            .parse::<i64>()
            .map_err(|_| D::Error::custom(format!("无法解析数字: {value}"))),
    }
}

/// The response of the `get_config` command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct AppConfigResponse {
    pub input_folder: String,
    pub output_folder: String,
    pub override_existed: bool,
    pub quality: i64,
    pub subsampling: i64,
    pub supported_file_suffixes: String,
    pub template_name: String,
    pub template: String,
    pub templates: Vec<String>,
    pub app_version: String,
    /// `true` when the GPU acceleration is switched on.
    pub use_gpu: bool,
}

/// Reads the configuration from `config.ini`.
///
/// A missing file is not an error: the built-in defaults are returned instead.
pub fn read_config(config_path: &Path) -> Result<AppConfig, String> {
    let ini = match fs::read_to_string(config_path) {
        Ok(content) => Ini::parse(&content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ini::new(),
        Err(err) => {
            return Err(format!(
                "无法读取配置文件 {}: {err}",
                config_path.display()
            ))
        }
    };

    let defaults = AppConfig::default();

    Ok(AppConfig {
        input_folder: ini
            .get(SECTION_DEFAULT, "input_folder")
            .unwrap_or(&defaults.input_folder)
            .to_string(),
        output_folder: ini
            .get(SECTION_DEFAULT, "output_folder")
            .unwrap_or(&defaults.output_folder)
            .to_string(),
        override_existed: ini
            .get_bool(SECTION_DEFAULT, "override_existed")
            .unwrap_or(defaults.override_existed),
        quality: ini
            .get_int(SECTION_DEFAULT, "quality")
            .unwrap_or(defaults.quality),
        subsampling: ini
            .get_int(SECTION_DEFAULT, "subsampling")
            .unwrap_or(defaults.subsampling),
        supported_file_suffixes: ini
            .get(SECTION_DEFAULT, "supported_file_suffixes")
            .unwrap_or(&defaults.supported_file_suffixes)
            .to_string(),
        template_name: ini
            .get(SECTION_RENDER, "template_name")
            .unwrap_or(&defaults.template_name)
            .to_string(),
        use_gpu: ini
            .get_bool(SECTION_DEFAULT, "use_gpu")
            .unwrap_or(defaults.use_gpu),
    })
}

/// Writes the configuration back to `config.ini`, keeping unknown keys intact.
pub fn write_config(config_path: &Path, config: &AppConfig) -> Result<(), String> {
    let mut ini = match fs::read_to_string(config_path) {
        Ok(content) => Ini::parse(&content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ini::new(),
        Err(err) => {
            return Err(format!(
                "无法读取配置文件 {}: {err}",
                config_path.display()
            ))
        }
    };

    ini.set(SECTION_DEFAULT, "input_folder", &config.input_folder);
    ini.set(SECTION_DEFAULT, "output_folder", &config.output_folder);
    ini.set(
        SECTION_DEFAULT,
        "override_existed",
        format_bool(config.override_existed),
    );
    ini.set(SECTION_DEFAULT, "quality", &config.quality.to_string());
    ini.set(
        SECTION_DEFAULT,
        "subsampling",
        &config.subsampling.to_string(),
    );
    ini.set(
        SECTION_DEFAULT,
        "supported_file_suffixes",
        &config.supported_file_suffixes,
    );
    ini.set(SECTION_RENDER, "template_name", &config.template_name);
    ini.set(SECTION_DEFAULT, "use_gpu", format_bool(config.use_gpu));

    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("无法创建目录 {}: {e}", parent.display()))?;
    }

    write_atomic(config_path, ini.to_string().as_bytes())
        .map_err(|e| format!("无法写入配置文件 {}: {e}", config_path.display()))
}

/// Writes `content` to `path` by using a temporary file first.
pub fn write_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension()
            .and_then(|e| e.to_str())
            .unwrap_or("tmp")
    ));
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("semi-utils-config-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reads_a_real_config_ini() {
        let dir = temp_dir("read");
        let path = dir.join("config.ini");
        fs::write(
            &path,
            "[DEFAULT]\nhost = localhost\nport = 15050\ndebug = False\ninput_folder = ./input\noutput_folder = ./output\noverride_existed = False\nsupported_file_suffixes = .jpeg,.jpg,.png,.heic\nquality = 60\nsubsampling = 2\n\n[render]\ntemplate_name = 文件夹名+右下角参数\n",
        )
        .unwrap();

        let config = read_config(&path).unwrap();
        assert_eq!(config.input_folder, "./input");
        assert_eq!(config.output_folder, "./output");
        assert!(!config.override_existed);
        assert_eq!(config.quality, 60);
        assert_eq!(config.subsampling, 2);
        assert_eq!(config.supported_file_suffixes, ".jpeg,.jpg,.png,.heic");
        assert_eq!(config.template_name, "文件夹名+右下角参数");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_falls_back_to_defaults() {
        let dir = temp_dir("missing");
        let config = read_config(&dir.join("nope.ini")).unwrap();
        assert_eq!(config.input_folder, DEFAULT_INPUT_FOLDER);
        assert_eq!(config.quality, DEFAULT_QUALITY);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn writes_config_and_keeps_unknown_keys() {
        let dir = temp_dir("write");
        let path = dir.join("config.ini");
        fs::write(
            &path,
            "[DEFAULT]\nhost = localhost\nport = 15050\ndebug = False\nquality = 60\n\n[render]\ntemplate_name = 旧模板\n",
        )
        .unwrap();

        let mut config = read_config(&path).unwrap();
        config.input_folder = "/tmp/in".to_string();
        config.output_folder = "/tmp/out".to_string();
        config.override_existed = true;
        config.quality = 95;
        config.template_name = "标准水印".to_string();

        write_config(&path, &config).unwrap();

        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("host = localhost"), "{content}");
        assert!(content.contains("port = 15050"), "{content}");
        assert!(content.contains("[render]"), "{content}");

        let reread = read_config(&path).unwrap();
        assert_eq!(reread.input_folder, "/tmp/in");
        assert_eq!(reread.output_folder, "/tmp/out");
        assert!(reread.override_existed);
        assert_eq!(reread.quality, 95);
        assert_eq!(reread.template_name, "标准水印");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_is_compatible_with_python_configparser() {
        // The generated file must be parsable by `configparser`, which requires
        // the `[DEFAULT]` section to come first and `key = value` syntax.
        let dir = temp_dir("pycompat");
        let path = dir.join("config.ini");
        let mut config = AppConfig::default();
        config.quality = 80;
        config.override_existed = true;
        write_config(&path, &config).unwrap();

        let content = fs::read_to_string(&path).unwrap();
        assert!(content.starts_with("[DEFAULT]"), "{content}");
        assert!(content.contains("override_existed = True"), "{content}");
        assert!(content.contains("quality = 80"), "{content}");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn payload_accepts_numeric_strings() {
        let payload: SaveConfigPayload = serde_json::from_str(
            r#"{"input_folder":"/a","output_folder":"/b","override_existed":true,"quality":"88","template_name":"t","template":"[]"}"#,
        )
        .unwrap();
        assert_eq!(payload.quality, 88);
        assert!(payload.override_existed);
    }

    #[test]
    fn start_payload_tolerates_missing_fields() {
        let payload: StartProcessPayload =
            serde_json::from_str(r#"{"files":["/a.jpg"]}"#).unwrap();
        assert_eq!(payload.files.len(), 1);
        assert_eq!(payload.quality, DEFAULT_QUALITY);
        assert_eq!(payload.subsampling, DEFAULT_SUBSAMPLING);
        assert!(!payload.override_existed);
        assert!(payload.input_folder.is_empty());
        assert!(payload.style_overrides.is_none());
    }

    #[test]
    fn start_payload_accepts_style_overrides() {
        let payload: StartProcessPayload = serde_json::from_str(
            r#"{"files":["/a.jpg"],"style_overrides":{"opacity":0.5}}"#,
        )
        .unwrap();
        let overrides = payload.style_overrides.expect("style overrides missing");
        assert_eq!(overrides["opacity"], serde_json::json!(0.5));
    }

    #[test]
    fn render_preview_payload_tolerates_missing_fields() {
        let payload: RenderPreviewPayload =
            serde_json::from_str(r#"{"path":"/tmp/a.jpg"}"#).unwrap();
        assert_eq!(payload.path, "/tmp/a.jpg");
        assert!(payload.template_name.is_none());
        assert!(payload.template_content.is_none());
        assert!(payload.style_overrides.is_none());
        assert!(payload.max_size.is_none());
    }

    #[test]
    fn save_payload_accepts_subsampling() {
        let payload: SaveConfigPayload =
            serde_json::from_str(r#"{"input_folder":"/a","subsampling":1}"#).unwrap();
        assert_eq!(payload.subsampling, Some(1));

        let payload: SaveConfigPayload = serde_json::from_str(r#"{"input_folder":"/a"}"#).unwrap();
        assert!(payload.subsampling.is_none());
    }

    #[test]
    fn the_gpu_switch_is_stored_in_the_config_ini() {
        let dir = temp_dir("gpu");
        let path = dir.join("config.ini");

        let mut config = AppConfig::default();
        assert!(!config.use_gpu);
        config.use_gpu = true;
        write_config(&path, &config).unwrap();

        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("use_gpu = True"), "{content}");

        let reread = read_config(&path).unwrap();
        assert!(reread.use_gpu);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_save_payload_accepts_the_gpu_switch() {
        let payload: SaveConfigPayload =
            serde_json::from_str(r#"{"input_folder":"/a","use_gpu":true}"#).unwrap();
        assert_eq!(payload.use_gpu, Some(true));

        let payload: SaveConfigPayload = serde_json::from_str(r#"{"input_folder":"/a"}"#).unwrap();
        assert!(payload.use_gpu.is_none());
    }
}

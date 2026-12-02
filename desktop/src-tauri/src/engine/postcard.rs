//! Rendering, emblem assets and paired output for the postcard template.
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{color, filters, fonts, image::Img, Resources};

pub const TEMPLATE: &str = "明信片";
pub const WIDTH: u32 = 1800;
const PAPER: [u8; 4] = [250, 247, 239, 255];
const RULE: [u8; 4] = [155, 142, 123, 255];
const MAX_ASSET_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub struct Emblem {
    id: String,
    name: String,
}

pub fn list_emblems(dir: &Path) -> Result<Vec<Emblem>, String> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut emblems: Vec<Emblem> = fs::read_dir(dir)
        .map_err(|err| err.to_string())?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            (path.extension()?.to_str()? == "json").then_some(())?;
            let emblem: Emblem = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
            emblem_path(dir, &emblem.id)
                .ok()?
                .is_file()
                .then_some(emblem)
        })
        .collect();
    emblems.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    Ok(emblems)
}

pub fn import_emblem(dir: &Path, path: &Path) -> Result<Emblem, String> {
    use ::image::{ImageFormat, ImageReader, Limits};
    let file = fs::File::open(path).map_err(|err| err.to_string())?;
    if file.metadata().map_err(|err| err.to_string())?.len() > MAX_ASSET_BYTES {
        return Err("标志文件须小于 32 MB".to_owned());
    }
    let mut reader = ImageReader::new(std::io::BufReader::new(file))
        .with_guessed_format()
        .map_err(|err| err.to_string())?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err("请选择 PNG 或 JPEG 图片".to_owned());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|err| format!("无法读取标志: {err}"))?;
    let orientation = ::image::ImageDecoder::orientation(&mut decoder).ok();
    let mut image = ::image::DynamicImage::from_decoder(decoder)
        .map_err(|err| format!("无法读取标志: {err}"))?;
    if let Some(orientation) = orientation {
        image.apply_orientation(orientation);
    }
    let image = image.thumbnail(1800, 1800);
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|err| err.to_string())?;
    let bytes = png.into_inner();
    let id = format!("{:x}", Sha256::digest(&bytes));
    fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    let filename = emblem_path(dir, &id)?;
    let metadata = filename.with_extension("json");
    if let Ok(bytes) = fs::read(&metadata) {
        if let Ok(emblem) = serde_json::from_slice::<Emblem>(&bytes) {
            if filename.is_file() && emblem.id == id {
                return Ok(emblem);
            }
        }
    }
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("标志");
    let emblem = Emblem {
        id,
        name: name.chars().take(100).collect(),
    };
    let metadata_bytes = serde_json::to_vec(&emblem).map_err(|err| err.to_string())?;
    stage(dir, &bytes)?
        .persist(&filename)
        .map_err(|err| err.error.to_string())?;
    stage(dir, &metadata_bytes)?
        .persist(&metadata)
        .map_err(|err| err.error.to_string())?;
    Ok(emblem)
}

fn emblem_path(dir: &Path, id: &str) -> Result<PathBuf, String> {
    if id.len() != 64 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("标志素材标识无效".to_owned());
    }
    Ok(dir.join(format!("{id}.png")))
}

struct Placement {
    right: bool,
    bottom: bool,
}

impl Placement {
    fn from_value(value: Option<&str>, fallback: &str) -> Self {
        let anchor = value.unwrap_or(fallback);
        Self {
            right: anchor.ends_with("right"),
            bottom: anchor.starts_with("bottom"),
        }
    }

    fn offset(&self, w: u32, h: u32, overlay: &Img, pad: u32, extra: u32) -> (u32, u32) {
        let x = if self.right {
            w.saturating_sub(overlay.width + pad)
        } else {
            pad
        };
        let y = if self.bottom {
            h.saturating_sub(overlay.height + pad + extra)
        } else {
            pad + extra
        };
        (x, y)
    }
}

/// The paper size of a postcard.
///
/// A portrait photo gets a portrait paper, so that the photo fills the card
/// instead of floating in a wide empty landscape.
pub fn paper_size(source: &Img, max_width: u32) -> (u32, u32) {
    let units = (max_width.min(WIDTH) / 3).max(1);
    if source.height > source.width {
        (units * 2, units * 3)
    } else {
        (units * 3, units * 2)
    }
}

pub fn render_front(
    source: &Img,
    width: u32,
    overrides: Option<&Value>,
    resources: &Resources,
) -> Result<Img, String> {
    let (width, height) = paper_size(source, width);
    let mut canvas = Img::new(width, height, PAPER);
    let margin = height / 24;
    let photo = fit(source, width - 2 * margin, height - 2 * margin);
    let (photo_w, photo_h) = (photo.width, photo.height);
    let left = (width - photo_w) / 2;
    let top = (height - photo_h) / 2;
    canvas.paste_masked(&photo, left.into(), top.into());

    let visual = |key: &str| overrides?.get("template_settings")?.get("visual")?.get(key);
    let pad = photo_w.min(photo_h) / 22;
    let show_emblem = visual("postcard_emblem")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty());
    let emblem_position = Placement::from_value(
        visual("postcard_emblem_position").and_then(Value::as_str),
        "top-left",
    );
    let text_position = Placement::from_value(
        visual("postcard_text_position").and_then(Value::as_str),
        "bottom-right",
    );
    let mut reserved = 0;
    if let Some(id) = show_emblem {
        let path = emblem_path(&resources.postcard_emblems_dir, id)?;
        let badge =
            super::io::load_image(&path).map_err(|_| "标志素材不可用，请重新选择".to_owned())?;
        let percent = visual("postcard_emblem_size")
            .and_then(Value::as_f64)
            .unwrap_or(15.0)
            .clamp(5.0, 35.0);
        let size = (f64::from(photo_w.min(photo_h)) * percent / 100.0)
            .round()
            .max(1.0) as u32;
        let badge = fit(&badge, size, size);
        let (x, y) = emblem_position.offset(photo_w, photo_h, &badge, pad, 0);
        canvas.paste_masked(&badge, (left + x).into(), (top + y).into());
        if text_position.bottom == emblem_position.bottom
            && text_position.right == emblem_position.right
        {
            reserved = badge.height + pad / 2;
        }
    }

    let text = overrides.and_then(|value| value.pointer("/template_settings/text/caption"));
    if let Some(text) = text.filter(|text| text["content"] == "custom") {
        let content: String = text["value"]
            .as_str()
            .unwrap_or("")
            .trim()
            .chars()
            .take(240)
            .collect();
        if !content.is_empty() {
            let font = fonts::load_font(text["font"].as_str(), &resources.fonts_dir)?;
            let ink = text["color"]
                .as_str()
                .map(color::parse_color_str)
                .transpose()?
                .unwrap_or([0, 0, 0, 255]);
            let size = text["size"].as_f64().unwrap_or(100.0).clamp(25.0, 300.0);
            let line_height = (f64::from(photo_h.min(photo_w)) * size * 0.00045)
                .round()
                .max(1.0) as u32;
            let line_step = line_height + (line_height / 2).max(1);
            let available_height = photo_h.saturating_sub(2 * pad + reserved);
            let max_lines =
                ((available_height + line_step - line_height) / line_step).min(6) as usize;
            let available_width = photo_w.saturating_sub(2 * pad).max(1);
            let lines =
                fonts::wrap_caption(&content, &font, available_width, line_height, max_lines);
            let text_h = (lines.len() as u32)
                .saturating_mul(line_step)
                .saturating_sub(line_step - line_height);
            for (row, line) in lines.iter().enumerate() {
                if let Some(line) = filters::render_trimmed_text(line, &font, line_height, ink) {
                    let line = fit(&line, available_width, line_height);
                    let (x, _) = text_position.offset(photo_w, photo_h, &line, pad, 0);
                    let y = if text_position.bottom {
                        photo_h.saturating_sub(text_h + pad + reserved)
                    } else {
                        pad + reserved
                    };
                    canvas.paste_masked(
                        &line,
                        (left + x).into(),
                        (top + y + row as u32 * line_step).into(),
                    );
                }
            }
        }
    }
    Ok(canvas)
}

fn fit(img: &Img, max_width: u32, max_height: u32) -> Img {
    let factor = (f64::from(max_width) / f64::from(img.width.max(1)))
        .min(f64::from(max_height) / f64::from(img.height.max(1)));
    let width = (f64::from(img.width) * factor).round().max(1.0) as u32;
    let height = (f64::from(img.height) * factor).round().max(1.0) as u32;
    img.resize(width, height)
}

/// Renders the back of a postcard on the given paper size.
///
/// A portrait paper gets a portrait layout: the stamp box is a square in the
/// top right corner and the address lines fill the lower half.
pub fn render_back(size: (u32, u32)) -> Img {
    let (width, height) = size;
    let mut canvas = Img::new(width, height, PAPER);
    let stroke = (height.min(width) / 540).max(1);
    let mut rule = |x: u32, y: u32, w: u32, h: u32| {
        for row in y..(y + h).min(height) {
            for col in x..(x + w).min(width) {
                canvas.set_pixel(col, row, RULE);
            }
        }
    };
    if height > width {
        // The stamp box of a portrait card is a square.
        let side = width * 20 / 100;
        let (x, y) = (width * 74 / 100, height / 12);
        rule(x, y, side, stroke);
        rule(x, y + side, side + stroke, stroke);
        rule(x, y, stroke, side);
        rule(x + side, y, stroke, side);
        // The address lines fill the lower half of the card.
        rule(width * 10 / 100, height / 2, width * 80 / 100, stroke);
        for row in [62, 72, 82, 92] {
            rule(
                width * 10 / 100,
                height * row / 100,
                width * 80 / 100,
                stroke,
            );
        }
        return canvas;
    }
    rule(width / 2, height / 11, stroke, height * 9 / 11);
    let (x, y, w, h) = (width * 81 / 100, height / 11, width * 12 / 100, height / 4);
    rule(x, y, w, stroke);
    rule(x, y + h, w + stroke, stroke);
    rule(x, y, stroke, h);
    rule(x + w, y, stroke, h);
    for row in [53, 64, 75, 86] {
        rule(
            width * 57 / 100,
            height * row / 100,
            width * 36 / 100,
            stroke,
        );
    }
    canvas
}

pub fn output_paths(base: &Path) -> [PathBuf; 2] {
    let stem = base.file_stem().unwrap_or_default().to_string_lossy();
    ["正面", "背面"].map(|side| base.with_file_name(format!("{stem}-{side}.jpg")))
}

fn stage(parent: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile, String> {
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|err| err.to_string())?;
    file.write_all(bytes)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|err| err.to_string())?;
    Ok(file)
}

pub fn write_preview(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("预览缓存目录不可用")?;
    stage(parent, bytes)?
        .persist(path)
        .map_err(|err| err.error.to_string())?;
    Ok(())
}

fn exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Ok(_) => Err(format!("目标不是普通文件: {}", path.display())),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err.to_string()),
    }
}

/// A pair is visible as successful only after both files have been installed.
/// Backups are kept on the same volume for rollback on a failed replacement.
pub fn write_pair(
    paths: &[PathBuf; 2],
    overwrite: bool,
    render: impl FnOnce() -> Result<[Vec<u8>; 2], String>,
) -> Result<bool, String> {
    static COMMIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let existing = || -> Result<[bool; 2], String> { Ok([exists(&paths[0])?, exists(&paths[1])?]) };
    let check = |present: [bool; 2]| match (present, overwrite) {
        ([true, true], false) => Ok(false),
        ([true, false] | [false, true], false) => {
            Err("发现只有一面的旧明信片，请启用覆盖或更换输出目录".to_owned())
        }
        _ => Ok(true),
    };
    {
        let _guard = COMMIT.lock().unwrap_or_else(|err| err.into_inner());
        if !check(existing()?)? {
            return Ok(false);
        }
    }
    let [front, back] = render()?;
    let parent = paths[0]
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    let staged = [stage(parent, &front)?, stage(parent, &back)?];
    let _guard = COMMIT.lock().unwrap_or_else(|err| err.into_inner());
    let present = existing()?;
    if !check(present)? {
        return Ok(false);
    }
    let backup = tempfile::tempdir_in(parent).map_err(|err| err.to_string())?;
    let backups = [
        backup.path().join("front.jpg"),
        backup.path().join("back.jpg"),
    ];
    let mut saved = [false; 2];
    let mut installed = [false; 2];
    let commit = (|| -> std::io::Result<()> {
        for index in 0..2 {
            if present[index] {
                fs::rename(&paths[index], &backups[index])?;
                saved[index] = true;
            }
        }
        for (index, file) in staged.into_iter().enumerate() {
            file.persist_noclobber(&paths[index])
                .map_err(|err| err.error)?;
            installed[index] = true;
        }
        Ok(())
    })();
    if let Err(error) = commit {
        let mut rollback_failed = false;
        for index in 0..2 {
            if installed[index] && fs::remove_file(&paths[index]).is_err() {
                rollback_failed = true;
            }
            if saved[index] && fs::rename(&backups[index], &paths[index]).is_err() {
                rollback_failed = true;
            }
        }
        if rollback_failed {
            return Err(format!(
                "明信片写入失败: {error}。恢复目录: {}",
                backup.keep().display()
            ));
        }
        return Err(format!("明信片写入失败: {error}"));
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pair_skips_complete_output_rejects_partial_and_replaces_both() {
        let directory = tempfile::tempdir().unwrap();
        let paths = output_paths(&directory.path().join("a.png"));
        let old = || Ok([b"front old".to_vec(), b"back old".to_vec()]);
        let new = || Ok([b"front new".to_vec(), b"back new".to_vec()]);
        assert!(write_pair(&paths, false, old).unwrap());
        assert!(!write_pair(&paths, false, || panic!("complete pair should not render")).unwrap());
        assert!(write_pair(&paths, true, || Err("render failed".to_owned())).is_err());
        assert_eq!(fs::read(&paths[0]).unwrap(), b"front old");
        assert_eq!(fs::read(&paths[1]).unwrap(), b"back old");
        fs::remove_file(&paths[1]).unwrap();
        assert!(write_pair(&paths, false, new).is_err());
        assert_eq!(fs::read(&paths[0]).unwrap(), b"front old");
        assert!(write_pair(&paths, true, new).unwrap());
        assert_eq!(fs::read(&paths[0]).unwrap(), b"front new");
        assert_eq!(fs::read(&paths[1]).unwrap(), b"back new");
    }

    #[test]
    fn front_contains_an_entire_portrait_and_back_matches_its_paper() {
        let root = tempfile::tempdir().unwrap();
        let resources = Resources::new(root.path(), root.path(), root.path());
        let mut source = Img::new(30, 60, [20, 40, 80, 255]);
        for x in 0..30 {
            source.set_pixel(x, 0, [200, 160, 20, 255]);
            source.set_pixel(x, 59, [20, 160, 200, 255]);
        }
        // A portrait photo gets a portrait paper.
        let front = render_front(&source, 99, None, &resources).unwrap();
        let back = render_back(paper_size(&source, 99));
        assert_eq!((front.width, front.height), (66, 99));
        assert_eq!((back.width, back.height), (66, 99));
        assert_eq!(front.pixel(0, 30), PAPER);
        for (actual, expected) in [
            (front.pixel(32, 4), [200, 160, 20, 255]),
            (front.pixel(32, 94), [20, 160, 200, 255]),
        ] {
            assert!(actual
                .into_iter()
                .zip(expected)
                .all(|(actual, expected)| actual.abs_diff(expected) <= 24));
        }
        assert_eq!(back.pixel(0, 30), PAPER);
        // The portrait back separates the address with a horizontal rule.
        assert_eq!(back.pixel(30, 49), RULE);
    }

    #[test]
    fn a_landscape_photo_keeps_the_landscape_paper() {
        let root = tempfile::tempdir().unwrap();
        let resources = Resources::new(root.path(), root.path(), root.path());
        let source = Img::new(60, 30, [20, 40, 80, 255]);
        let front = render_front(&source, 99, None, &resources).unwrap();
        let back = render_back(paper_size(&source, 99));
        assert_eq!((front.width, front.height), (99, 66));
        assert_eq!((back.width, back.height), (99, 66));
        // The landscape back divides the card with a vertical rule.
        assert_eq!(back.pixel(49, 30), RULE);
    }
}

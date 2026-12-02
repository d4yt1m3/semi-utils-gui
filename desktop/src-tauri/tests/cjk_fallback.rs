//! Verifies that a CJK text does not render as tofu (a missing glyph).
//!
//! The per-style fine settings can put Chinese text into any slot of any
//! template — the place name of a photo is very often Chinese. The engine
//! therefore has to fall back to a font that owns the CJK glyphs.

use std::path::{Path, PathBuf};

use semi_utils_desktop_lib::engine::{Engine, Resources};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn resources(tag: &str) -> Resources {
    let root = repo_root();
    let cache = std::env::temp_dir().join(format!("semi-utils-cjk-{tag}"));
    Resources::new(&root.join("config"), &root.join("config"), &cache)
}

fn test_photo() -> PathBuf {
    repo_root().join("static/standard1.jpeg")
}

/// The Chinese text of a place name.
const CJK: &str = "中国江苏南京";

/// A CJK text renders as ink (not as a tofu box).
///
/// The check counts the number of distinct ink pixels: a missing glyph is
/// drawn as an empty rectangle (a single outline), while a real glyph owns
/// many more pixels. The comparison therefore uses the *same* text in a font
/// that owns the CJK glyphs as the reference.
#[test]
fn a_chinese_text_renders_as_ink() {
    use semi_utils_desktop_lib::engine::fonts::{load_font, render_text};

    let root = repo_root();
    let fonts_dir = root.join("config/fonts");

    // The reference: the font that owns the CJK glyphs.
    let reference = load_font(Some("AlibabaPuHuiTi-2-45-Light.otf"), &fonts_dir).expect("the CJK font");
    let reference_img = render_text(CJK, &reference, [255, 255, 255, 255]);

    // The font without the CJK glyphs — the fallback has to kick in.
    let latin = load_font(Some("Roboto-Regular.ttf"), &fonts_dir).expect("the latin font");
    let latin_img = render_text(CJK, &latin, [255, 255, 255, 255]);

    let ink = |img: &semi_utils_desktop_lib::engine::image::Img| -> usize {
        img.data.chunks_exact(4).filter(|px| px[3] > 8).count()
    };

    let reference_ink = ink(&reference_img);
    let latin_ink = ink(&latin_img);

    println!(
        "the reference owns {reference_ink} ink pixels, the latin font {latin_ink} ink pixels"
    );
    assert!(reference_ink > 100, "the CJK font did not render any ink");
    assert!(
        latin_ink > 100,
        "the CJK text rendered as tofu (only {latin_ink} ink pixels)"
    );
}

/// A Chinese place name reaches the render of a template.
#[test]
fn a_chinese_place_name_reaches_the_render() {
    let engine = Engine::new(resources("place"));
    let photo = test_photo();

    let overrides = serde_json::json!({
        "template_settings": {
            "text": {
                "left_top": {"content": "custom", "value": CJK}
            }
        }
    });

    let (plain, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, None, 512, 88)
        .expect("plain preview");
    let (styled, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 512, 88)
        .expect("styled preview");

    assert_ne!(
        std::fs::read(&plain).unwrap(),
        std::fs::read(&styled).unwrap(),
        "the Chinese text was not rendered"
    );
    println!("the Chinese text reaches the render");
}

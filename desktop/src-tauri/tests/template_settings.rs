//! Integration tests of the per-style fine settings of the built-in templates.
//!
//! The tests live in their own file so that they do not collide with the
//! signature tests of the other workers.

use std::path::{Path, PathBuf};

use semi_utils_desktop_lib::engine::{Engine, Resources};
use serde_json::Value as Json;

/// The repository root.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

/// The resources of the repository.
///
/// Every test gets its own cache directory: the preview cache is keyed by the
/// photo, the template and the overrides, therefore two tests that render the
/// same template would race on the same cache file.
fn resources(tag: &str) -> Resources {
    let root = repo_root();
    let cache = std::env::temp_dir().join(format!("semi-utils-template-settings-{tag}"));
    Resources::new(&root.join("config"), &root.join("config"), &cache)
}

/// The test photo.
fn test_photo() -> PathBuf {
    repo_root().join("static/standard1.jpeg")
}

/// The names of all built-in templates.
const ALL_TEMPLATES: &[&str] = &[
    "标准水印",
    "标准水印2",
    "尼康专用背景模糊",
    "索尼专用背景模糊",
    "富士专用背景模糊",
    "背景模糊",
    "智能背景模糊",
    "右下角参数",
    "文件夹名+右下角参数",
    "logo居中",
    "色卡画廊",
    "美术馆卡纸",
    "拍立得",
    "小红书3比4画幅",
    "暗黑徕卡极简",
    "135胶片底片",
    "磨砂玻璃浮卡",
    "哈苏中画幅1比1",
    "电影宽银幕",
    "暗房黑边留白",
    "65比24全景留边",
    "橙色日期压印",
    "杂志边栏",
];

/// Every built-in template has text regions and visual parameters.
#[test]
fn every_builtin_template_has_a_style_schema() {
    use semi_utils_desktop_lib::engine::template_settings::{text_regions, visual_params};

    for name in ALL_TEMPLATES {
        let regions = text_regions(name)
            .unwrap_or_else(|| panic!("the template {name} has no text regions"));
        assert_eq!(regions.is_empty(), *name == "65比24全景留边", "{name}");

        let params = visual_params(name)
            .unwrap_or_else(|| panic!("the template {name} has no visual parameters"));
        assert!(!params.is_empty(), "the template {name} has no visual parameters");
    }
}

/// An empty `template_settings` must not change the rendering at all.
#[test]
fn empty_template_settings_keep_the_default_render() {
    let engine = Engine::new(resources("default"));
    let photo = test_photo();

    for name in ALL_TEMPLATES {
        let (plain, _, _) = engine
            .render_preview(&photo, Some(name), None, None, 512, 88)
            .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
        let plain_bytes = std::fs::read(&plain).expect("plain preview");

        // An empty settings object (and one with empty regions) must render
        // the very same image.
        for overrides in [
            serde_json::json!({"template_settings": {"text": {}, "visual": {}}}),
            serde_json::json!({"template_settings": {"text": {"left_top": {}}}}),
            serde_json::json!({"template_settings": {"visual": {}}}),
        ] {
            let (styled, _, _) = engine
                .render_preview(&photo, Some(name), None, Some(&overrides), 512, 88)
                .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
            let styled_bytes = std::fs::read(&styled).expect("styled preview");
            assert_eq!(
                plain_bytes, styled_bytes,
                "the empty settings changed the render of {name}"
            );
        }
    }
}

/// The text of a region can be replaced by a custom string.
#[test]
fn a_custom_text_replaces_the_region() {
    let engine = Engine::new(resources("custom"));
    let photo = test_photo();

    let overrides = serde_json::json!({
        "template_settings": {
            "text": {
                "left_top": {"content": "custom", "value": "SEMI-UTILS"},
            }
        }
    });

    let (plain, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, None, 512, 88)
        .expect("plain preview");
    let (styled, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 512, 88)
        .expect("styled preview");

    assert_ne!(plain, styled, "the custom text was not rendered");
    let plain_bytes = std::fs::read(&plain).unwrap();
    let styled_bytes = std::fs::read(&styled).unwrap();
    assert_ne!(plain_bytes, styled_bytes);
}

/// A hidden region changes the rendering.
#[test]
fn a_hidden_region_changes_the_rendering() {
    let engine = Engine::new(resources("hidden"));
    let photo = test_photo();

    let overrides = serde_json::json!({
        "template_settings": {
            "text": {"left_top": {"content": "hidden"}},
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
        "the hidden region was not rendered"
    );
}

/// The camera parameters are resolved out of the EXIF data.
#[test]
fn the_camera_content_uses_the_exif_data() {
    use semi_utils_desktop_lib::engine::template_settings::TextContext;

    let mut exif = semi_utils_desktop_lib::engine::exif::ExifData::new();
    exif.insert("FocalLengthIn35mmFormat".to_string(), "50mm".to_string());
    exif.insert("FNumber".to_string(), "1.8".to_string());
    exif.insert("ShutterSpeed".to_string(), "1/1600".to_string());
    exif.insert("ISO".to_string(), "64".to_string());

    let context = TextContext::from_exif(&exif);
    let camera = context.camera.clone().expect("camera parameters");
    assert!(camera.contains("1.8"), "{camera}");
    assert!(camera.contains("1/1600"), "{camera}");
    assert!(camera.contains("64"), "{camera}");
}

/// The GPS coordinates are read out of the EXIF data (offline).
#[test]
fn the_gps_content_uses_the_exif_data() {
    use semi_utils_desktop_lib::engine::template_settings::TextContext;

    let mut exif = semi_utils_desktop_lib::engine::exif::ExifData::new();
    exif.insert("GPSLatitude".to_string(), "31.2304".to_string());
    exif.insert("GPSLatitudeRef".to_string(), "N".to_string());
    exif.insert("GPSLongitude".to_string(), "121.4737".to_string());
    exif.insert("GPSLongitudeRef".to_string(), "E".to_string());

    let context = TextContext::from_exif(&exif);
    let gps = context.gps.clone().expect("gps coordinates");
    assert!(gps.contains("31.2304"), "{gps}");
    assert!(gps.contains("121.4737"), "{gps}");
    assert!(gps.contains('N') && gps.contains('E'), "{gps}");
}

/// The place name comes from the metadata that is stored in the file.
#[test]
fn the_place_content_uses_the_stored_metadata() {
    use semi_utils_desktop_lib::engine::template_settings::TextContext;

    let mut exif = semi_utils_desktop_lib::engine::exif::ExifData::new();
    exif.insert("City".to_string(), "Shanghai".to_string());

    let context = TextContext::from_exif(&exif);
    assert_eq!(context.place.as_deref(), Some("Shanghai"));
}

/// The fallback is used when the chosen content has no metadata.
#[test]
fn the_fallback_is_used_when_the_metadata_is_missing() {
    use semi_utils_desktop_lib::engine::template_settings::{TextContent, TextContext};

    let context = TextContext::default();
    assert!(context.camera.is_none());

    let resolved = context.resolve(TextContent::Camera, None, Some("no data"));
    assert_eq!(resolved.as_deref(), Some("no data"));

    // Without a fallback the region simply has no text.
    let resolved = context.resolve(TextContent::Camera, None, None);
    assert!(resolved.is_none());
}

/// The per-photo settings are merged deeply with the global ones.
#[test]
fn the_per_photo_settings_are_merged_deeply() {
    use semi_utils_desktop_lib::engine::template_settings::merge_template_settings;

    let global = serde_json::json!({
        "template_settings": {
            "text": {
                "left_top": {"font": "Roboto-Bold.ttf", "size": 120},
                "left_bottom": {"size": 90},
            },
            "visual": {"background_color": "#FFFFFF"},
        }
    });
    let per_photo = serde_json::json!({
        "template_settings": {
            "text": {"left_top": {"size": 200}},
            "visual": {},
        }
    });

    let merged = merge_template_settings(Some(&global), Some(&per_photo)).expect("merged");

    // The per-photo size wins, the global font stays.
    assert_eq!(merged["text"]["left_top"]["size"], 200);
    assert_eq!(merged["text"]["left_top"]["font"], "Roboto-Bold.ttf");
    // The global setting of another region survives.
    assert_eq!(merged["text"]["left_bottom"]["size"], 90);
    // The visual settings survive as well.
    assert_eq!(merged["visual"]["background_color"], "#FFFFFF");
}

/// The style overrides merge the per-photo settings deeply as well.
#[test]
fn the_style_overrides_merge_the_template_settings_deeply() {
    use semi_utils_desktop_lib::engine::merge_style_overrides;

    let global = serde_json::json!({
        "template_settings": {
            "text": {"left_top": {"font": "Roboto-Bold.ttf", "size": 120}},
            "visual": {"background_color": "#FFFFFF"},
        }
    });
    let per_photo = serde_json::json!({
        "template_settings": {
            "text": {"left_top": {"size": 200}},
        }
    });

    let merged = merge_style_overrides(Some(&global), Some(&per_photo)).expect("merged");
    assert_eq!(merged["template_settings"]["text"]["left_top"]["size"], 200);
    assert_eq!(
        merged["template_settings"]["text"]["left_top"]["font"],
        "Roboto-Bold.ttf"
    );
    assert_eq!(
        merged["template_settings"]["visual"]["background_color"],
        "#FFFFFF"
    );
}

// ===========================================================================
// The visual settings write to the node they belong to
// ===========================================================================

/// Applies the visual settings to a hand written node list.
fn apply_visual(nodes: &mut Vec<Json>, template: &str, overrides: Json) {
    use semi_utils_desktop_lib::engine::template_settings::{
        apply_template_settings, TemplateSettings, TextContext,
    };

    let settings = TemplateSettings::from_overrides(Some(&overrides));
    let context = TextContext::default();
    apply_template_settings(nodes, Some(template), &settings, &context, Some(4000), Some(3000));
}

/// Applies the text settings to a hand written node list.
fn apply_visual_text(nodes: &mut Vec<Json>, template: &str, overrides: Json) {
    use semi_utils_desktop_lib::engine::template_settings::{
        apply_template_settings, TemplateSettings, TextContext,
    };

    let settings = TemplateSettings::from_overrides(Some(&overrides));
    let context = TextContext::default();
    apply_template_settings(nodes, Some(template), &settings, &context, Some(4000), Some(3000));
}

/// The `canvas_fit` filter draws its own shadow — the `enable_shadow` flag
/// has to be switched off, not a `shadow` node removed.
#[test]
fn the_shadow_of_the_canvas_fit_filter_is_switched_off() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "canvas_fit",
        "ratio": "1:1",
        "backdrop": "solid",
        "color": "#FFFFFF",
        "padding_vh": 8.0,
        "enable_shadow": true,
        "shadow_radius": 20
    })];

    apply_visual(
        &mut nodes,
        "哈苏中画幅1比1",
        serde_json::json!({"template_settings": {"visual": {"show_shadow": false}}}),
    );

    assert_eq!(nodes[0]["enable_shadow"], Json::Bool(false));
}

/// The paper of a `拍立得` and the background of its watermark are both
/// called `color` — the frame colour must not repaint the watermark.
#[test]
fn the_frame_colour_does_not_repaint_the_watermark() {
    let mut nodes = vec![
        serde_json::json!({
            "processor_name": "margin",
            "color": "#E4E2DC",
            "left_margin": 10
        }),
        serde_json::json!({
            "processor_name": "watermark",
            "color": "#FBFBF8",
            "left_top": {"processor_name": "rich_text", "text": "x"}
        }),
    ];

    apply_visual(
        &mut nodes,
        "拍立得",
        serde_json::json!({"template_settings": {"visual": {"frame_color": "#ABCDEF"}}}),
    );

    assert_eq!(nodes[0]["color"], "#ABCDEF", "the paper colour was not applied");
    assert_eq!(
        nodes[1]["color"], "#FBFBF8",
        "the watermark background was repainted"
    );
}

/// The background colour of the watermark must not repaint the paper.
#[test]
fn the_background_colour_does_not_repaint_the_paper() {
    let mut nodes = vec![
        serde_json::json!({
            "processor_name": "margin",
            "color": "#E4E2DC",
            "left_margin": 10
        }),
        serde_json::json!({
            "processor_name": "watermark",
            "color": "#FBFBF8",
            "left_top": {"processor_name": "rich_text", "text": "x"}
        }),
    ];

    apply_visual(
        &mut nodes,
        "拍立得",
        serde_json::json!({"template_settings": {"visual": {"background_color": "#123456"}}}),
    );

    assert_eq!(nodes[1]["color"], "#123456");
    assert_eq!(nodes[0]["color"], "#E4E2DC");
}

/// A caption template has no frame node — the text colour lives in the
/// `color` of the text node itself.
#[test]
fn the_text_colour_of_a_caption_template_is_applied() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "rich_text",
        "color": "#FFFFFF",
        "font_path": "Roboto-Bold.ttf",
        "height": 40,
        "text": "x"
    })];

    apply_visual(
        &mut nodes,
        "右下角参数",
        serde_json::json!({"template_settings": {"visual": {"text_color": "#FF0000"}}}),
    );

    assert_eq!(nodes[0]["color"], "#FF0000");
}

/// The shape of the colour palette is an enumeration.
#[test]
fn the_shape_of_the_colour_palette_is_applied() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "color_palette",
        "colors": "#000000,#FFFFFF",
        "shape": "pill",
        "background": "#F6F6F4"
    })];

    apply_visual(
        &mut nodes,
        "色卡画廊",
        serde_json::json!({"template_settings": {"visual": {"palette_shape": "circle"}}}),
    );

    assert_eq!(nodes[0]["shape"], "circle");
}

/// An unknown value of an enumeration is ignored.
#[test]
fn an_unknown_palette_shape_is_ignored() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "color_palette",
        "colors": "#000000,#FFFFFF",
        "shape": "pill"
    })];

    apply_visual(
        &mut nodes,
        "色卡画廊",
        serde_json::json!({"template_settings": {"visual": {"palette_shape": "triangle"}}}),
    );

    assert_eq!(nodes[0]["shape"], "pill");
}

/// The corner / shadow / blur radii of the background blur templates are
/// percentages of the height of the image.
#[test]
fn the_radii_of_the_background_blur_templates_are_percentages() {
    let mut nodes = vec![
        serde_json::json!({"processor_name": "rounded_corner", "border_radius": 60}),
        serde_json::json!({"processor_name": "shadow", "shadow_color": "#000000", "shadow_radius": 30}),
        serde_json::json!({"processor_name": "blur", "blur_radius": 90, "buffer_path": "/tmp/x"}),
    ];

    apply_visual(
        &mut nodes,
        "背景模糊",
        serde_json::json!({"template_settings": {"visual": {
            "corner_radius_vh": 3.0,
            "shadow_radius_vh": 2.0,
            "blur_radius_vh": 4.0
        }}}),
    );

    // The image is 3000 px high: 3 % = 90 px, 2 % = 60 px, 4 % = 120 px.
    assert_eq!(nodes[0]["border_radius"], 90);
    assert_eq!(nodes[1]["shadow_radius"], 60);
    assert_eq!(nodes[2]["blur_radius"], 120);
}

/// The `canvas_fit` filter owns its own percentage based corner radius.
#[test]
fn the_canvas_fit_corner_radius_is_a_percentage() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "canvas_fit",
        "ratio": "3:4",
        "backdrop": "blur",
        "corner_radius_vh": 1.2,
        "enable_shadow": true
    })];

    apply_visual(
        &mut nodes,
        "小红书3比4画幅",
        serde_json::json!({"template_settings": {"visual": {"canvas_corner_radius_vh": 2.5}}}),
    );

    assert_eq!(nodes[0]["corner_radius_vh"], 2.5);
}

/// The shadow of the `canvas_fit` filter of the social template.
#[test]
fn the_canvas_shadow_of_the_social_template_is_switched_off() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "canvas_fit",
        "ratio": "3:4",
        "backdrop": "blur",
        "enable_shadow": true,
        "shadow_radius": 24
    })];

    apply_visual(
        &mut nodes,
        "小红书3比4画幅",
        serde_json::json!({"template_settings": {"visual": {"canvas_shadow": false}}}),
    );

    assert_eq!(nodes[0]["enable_shadow"], Json::Bool(false));
}

/// The rounded corner filter is removed when the user switches it off.
#[test]
fn the_rounded_corner_filter_is_removed() {
    let mut nodes = vec![
        serde_json::json!({"processor_name": "rounded_corner", "border_radius": 60}),
        serde_json::json!({"processor_name": "rich_text", "text": "x", "color": "white"}),
    ];

    apply_visual(
        &mut nodes,
        "标准水印2",
        serde_json::json!({"template_settings": {"visual": {"rounded_corner": false}}}),
    );

    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0]["processor_name"], "rich_text");
}

/// The backend and the frontend expose exactly the same parameters.
#[test]
fn the_backend_and_the_frontend_agree_on_the_parameters() {
    use semi_utils_desktop_lib::engine::template_settings::visual_params;

    // The schema of `desktop/src/lib/style-schema.ts` (the generated file).
    let schema = std::fs::read_to_string(repo_root().join("desktop/src/lib/style-schema.ts"))
        .expect("the style schema");

    for name in ALL_TEMPLATES {
        let params = visual_params(name).expect("the visual params");
        for param in params {
            let needle = format!("id: \"{}\"", param.id);
            assert!(
                schema.contains(&needle),
                "the frontend does not know the parameter {needle} of {name}"
            );
        }
    }
}

// ===========================================================================
// The typography slots of the composite filters
// ===========================================================================

/// The `film_frame` filter draws its own typography; the fine settings have
/// to reach every slot of it.
#[test]
fn the_film_frame_slots_receive_their_own_style() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "film_frame",
        "film_color": "#141413",
        "hole_color": "#F4F3EE",
        "text_color": "#E6A84C",
        "strip_ratio": 0.125,
        "top_left": "MODEL",
        "top_right": "135",
        "bottom_left": "35mm f/1.8",
        "bottom_right": "2026"
    })];

    apply_visual_text(
        &mut nodes,
        "135胶片底片",
        serde_json::json!({"template_settings": {"text": {
            "top_left": {
                "content": "custom",
                "value": "FILM",
                "font": "Roboto-Bold.ttf",
                "size": 150,
                "color": "#FF0000"
            }
        }}}),
    );

    assert_eq!(nodes[0]["top_left"], "FILM");
    assert_eq!(nodes[0]["top_left_font"], "Roboto-Bold.ttf");
    assert_eq!(nodes[0]["top_left_size"].as_f64(), Some(150.0));
    assert_eq!(nodes[0]["top_left_color"], "#FF0000");
    // The other slots are untouched.
    assert_eq!(nodes[0]["top_right"], "135");
    assert!(nodes[0].get("top_right_font").is_none());
}

/// The `glass_card` filter draws its own typography as well.
#[test]
fn the_glass_card_slots_receive_their_own_style() {
    let mut nodes = vec![serde_json::json!({
        "processor_name": "glass_card",
        "tint_color": "#12141A76",
        "border_color": "#FFFFFF60",
        "text_color": "#FFFFFFF8",
        "muted_color": "#E4E8F0C6",
        "blur_radius": 36,
        "margin_vh": 3.6,
        "card_height_vh": 10.5,
        "corner_radius_vh": 2.2,
        "title": "TITLE",
        "subtitle": "SUBTITLE",
        "right_top": "RT",
        "right_bottom": "RB"
    })];

    apply_visual_text(
        &mut nodes,
        "磨砂玻璃浮卡",
        serde_json::json!({"template_settings": {"text": {
            "subtitle": {
                "content": "custom",
                "value": "SUB",
                "font": "Roboto-Light.ttf",
                "size": 200,
                "color": "#00FF00"
            }
        }}}),
    );

    assert_eq!(nodes[0]["subtitle"], "SUB");
    assert_eq!(nodes[0]["subtitle_font"], "Roboto-Light.ttf");
    assert_eq!(nodes[0]["subtitle_size"].as_f64(), Some(200.0));
    assert_eq!(nodes[0]["subtitle_color"], "#00FF00");
    // The other slots are untouched.
    assert_eq!(nodes[0]["title"], "TITLE");
    assert!(nodes[0].get("title_font").is_none());
}

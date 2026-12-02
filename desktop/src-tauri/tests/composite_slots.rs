//! Verifies that the per-slot settings of the composite filters really change
//! the rendered image (and that the default render is untouched).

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
    let cache = std::env::temp_dir().join(format!("semi-utils-composite-{tag}"));
    Resources::new(&root.join("config"), &root.join("config"), &cache)
}

fn test_photo() -> PathBuf {
    repo_root().join("static/standard1.jpeg")
}

const COMPOSITE: &[&str] = &["135胶片底片", "磨砂玻璃浮卡"];

#[test]
fn the_slot_settings_change_the_render() {
    let engine = Engine::new(resources("change"));
    let photo = test_photo();

    // The first slot of every composite filter.
    let slots = [("135胶片底片", "top_left"), ("磨砂玻璃浮卡", "title")];

    for (name, slot) in slots {
        let (plain, _, _) = engine
            .render_preview(&photo, Some(name), None, None, 512, 88)
            .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
        let plain = std::fs::read(&plain).expect("plain preview");

        // The colour of the slot.
        let colored = serde_json::json!({
            "template_settings": {"text": {
                slot: {"color": "#FF0000"}
            }}
        });
        let (styled, _, _) = engine
            .render_preview(&photo, Some(name), None, Some(&colored), 512, 88)
            .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
        let styled = std::fs::read(&styled).expect("styled preview");
        assert_ne!(plain, styled, "the colour of the slot did not change the render of {name}");

        // The size of the slot.
        let resized = serde_json::json!({
            "template_settings": {"text": {
                slot: {"size": 200}
            }}
        });
        let (styled, _, _) = engine
            .render_preview(&photo, Some(name), None, Some(&resized), 512, 88)
            .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
        let styled = std::fs::read(&styled).expect("styled preview");
        assert_ne!(plain, styled, "the size of the slot did not change the render of {name}");

        // The font of the slot.
        let refonted = serde_json::json!({
            "template_settings": {"text": {
                slot: {"font": "Roboto-Regular.ttf"}
            }}
        });
        let (styled, _, _) = engine
            .render_preview(&photo, Some(name), None, Some(&refonted), 512, 88)
            .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
        let styled = std::fs::read(&styled).expect("styled preview");
        assert_ne!(plain, styled, "the font of the slot did not change the render of {name}");

        println!("{name}: the slot settings change the render");
    }
}

#[test]
fn the_default_render_of_the_composite_filters_is_untouched() {
    let engine = Engine::new(resources("default"));
    let photo = test_photo();

    for name in COMPOSITE {
        let (plain, _, _) = engine
            .render_preview(&photo, Some(name), None, None, 512, 88)
            .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
        let plain = std::fs::read(&plain).expect("plain preview");

        for overrides in [
            serde_json::json!({"template_settings": {"text": {}, "visual": {}}}),
            serde_json::json!({"template_settings": {"text": {"top_left": {}}}}),
            serde_json::json!({"template_settings": {"text": {"top_left": {"content": "default"}}}}),
        ] {
            let (styled, _, _) = engine
                .render_preview(&photo, Some(name), None, Some(&overrides), 512, 88)
                .unwrap_or_else(|err| panic!("the preview of {name} failed: {err}"));
            let styled = std::fs::read(&styled).expect("styled preview");
            assert_eq!(
                plain, styled,
                "the empty settings changed the default render of {name}"
            );
        }
        println!("{name}: the default render is unchanged");
    }
}

//! Integration tests for the PNG signatures.
//!
//! The signature feature is independent of the visual templates: a signature
//! is a transparent PNG plus a placement (anchor, size, opacity, margin).
//! The tests build their own PNG fixtures, therefore they do not depend on
//! the assets that ship with the application.

use std::path::{Path, PathBuf};

use semi_utils_desktop_lib::commands::signatures;
use semi_utils_desktop_lib::engine::image::Img;
use semi_utils_desktop_lib::engine::signature::{
    signature_rect, SignatureAnchor, SignatureSizeMode, SignatureSpec,
};
use semi_utils_desktop_lib::engine::Engine;
use serde_json::Value as Json;

/// The repository root.
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

/// The resources of the repository.
fn resources() -> semi_utils_desktop_lib::engine::Resources {
    let root = repo_root();
    let cache = std::env::temp_dir().join("semi-utils-signature-tests");
    semi_utils_desktop_lib::engine::Resources::new(
        &root.join("config"),
        &root.join("config"),
        &cache,
    )
}

/// The resources of the repository, but with the signatures of a fixture.
///
/// The templates and the fonts still come from the repository — only the
/// signature folder is redirected.
fn resources_with(dir: &Path) -> semi_utils_desktop_lib::engine::Resources {
    let root = repo_root();
    let mut resources = resources();
    resources.signatures_dir = dir.join("signatures");
    resources.cache_dir = std::env::temp_dir()
        .join("semi-utils-signature-tests")
        .join(dir.file_name().unwrap_or_default().to_string_lossy().to_string());
    let _ = root;
    resources
}

/// The test photo.
fn test_photo() -> PathBuf {
    repo_root().join("static/standard1.jpeg")
}

/// A temporary folder that is removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!(
            "semi-utils-signature-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes a transparent PNG fixture to the given path.
///
/// The fixture is a solid white PNG — the engine has to paste it onto the
/// photo.
fn write_signature_fixture(path: &Path, width: u32, height: u32) {
    let mut buffer = image::RgbaImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            buffer.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
        }
    }
    buffer.save(path).expect("the PNG fixture is written");
}

/// Builds the overrides of a signature.
fn signature_overrides(id: &str, anchor: &str, width: f64) -> Json {
    serde_json::json!({
        "signature": {
            "signature_id": id,
            "anchor": anchor,
            "size_mode": "percent",
            "width": width,
            "opacity": 1.0,
            "margin_x": 0.0,
            "margin_y": 0.0,
        }
    })
}

/// Builds a signature folder that holds a single signature.
///
/// The layout mirrors the application: the signatures live in a `signatures`
/// subfolder of the data directory.
fn signature_folder(name: &str, width: u32, height: u32) -> TempDir {
    let dir = TempDir::new(name);
    let signatures = dir.path().join("signatures");
    std::fs::create_dir_all(&signatures).unwrap();
    write_signature_fixture(&signatures.join("mine.png"), width, height);
    signatures::save_signature(&signatures, "mine", &SignatureSpec::default()).unwrap();
    dir
}

// ===========================================================================
// The gallery
// ===========================================================================

#[test]
fn the_gallery_starts_out_empty() {
    let dir = TempDir::new("empty-gallery");
    signatures::ensure_signature_dir(dir.path()).unwrap();

    let list = signatures::list_signatures(dir.path());
    assert!(list.signatures.is_empty(), "the gallery must start empty");
    assert!(list.builtin_ids.is_empty());
}

#[test]
fn an_imported_signature_shows_up_in_the_gallery() {
    let dir = TempDir::new("import-gallery");
    // The source lives outside of the signature folder — the import copies it.
    let source = std::env::temp_dir().join(format!(
        "semi-utils-signature-import-gallery-source-{}.png",
        std::process::id()
    ));
    write_signature_fixture(&source, 64, 32);

    let payload = signatures::ImportSignaturePayload {
        path: source.to_string_lossy().to_string(),
        id: Some("artwork".to_string()),
        name: Some("作品签名".to_string()),
    };
    let spec = signatures::import_signature_png(dir.path(), &payload).expect("the import");
    assert_eq!(spec.id, "artwork");
    assert_eq!(spec.name, "作品签名");

    let list = signatures::list_signatures(dir.path());
    assert_eq!(list.signatures.len(), 1);
    assert_eq!(list.signatures[0].id, "artwork");
    // The PNG was copied — the original may be deleted.
    assert!(dir.path().join("artwork.png").is_file());

    let _ = std::fs::remove_file(&source);
}

#[test]
fn a_png_without_a_sidecar_still_shows_up() {
    let dir = TempDir::new("orphan-png");
    std::fs::write(dir.path().join("mine.png"), b"png").unwrap();

    let list = signatures::list_signatures(dir.path());
    assert_eq!(list.signatures.len(), 1);
    assert_eq!(list.signatures[0].id, "mine");
    assert_eq!(list.signatures[0].png, "mine.png");
}

// ===========================================================================
// The import
// ===========================================================================

#[test]
fn an_import_rejects_a_wrong_format() {
    let dir = TempDir::new("import-format");

    // A JPEG is not a valid signature.
    let jpeg = dir.path().join("photo.jpg");
    std::fs::write(&jpeg, b"not an image").unwrap();
    let payload = signatures::ImportSignaturePayload {
        path: jpeg.to_string_lossy().to_string(),
        id: None,
        name: None,
    };
    assert!(
        signatures::import_signature_png(dir.path(), &payload).is_err(),
        "a JPEG must be rejected"
    );

    // A file that claims to be a PNG but is broken is rejected as well.
    let broken = dir.path().join("broken.png");
    std::fs::write(&broken, b"\x89PNG\r\n\x1a\n but not really").unwrap();
    let payload = signatures::ImportSignaturePayload {
        path: broken.to_string_lossy().to_string(),
        id: None,
        name: None,
    };
    assert!(
        signatures::import_signature_png(dir.path(), &payload).is_err(),
        "a broken PNG must be rejected"
    );

    // A missing file is rejected.
    let payload = signatures::ImportSignaturePayload {
        path: dir.path().join("nope.png").to_string_lossy().to_string(),
        id: None,
        name: None,
    };
    assert!(signatures::import_signature_png(dir.path(), &payload).is_err());
}

#[test]
fn an_import_keeps_the_duplicates_apart() {
    let dir = TempDir::new("import-duplicate");
    // The source lives outside of the signature folder — the import copies it.
    let source = std::env::temp_dir().join(format!(
        "semi-utils-signature-import-duplicate-source-{}.png",
        std::process::id()
    ));
    write_signature_fixture(&source, 40, 20);

    let payload = signatures::ImportSignaturePayload {
        path: source.to_string_lossy().to_string(),
        id: Some("artwork".to_string()),
        name: Some("作品签名".to_string()),
    };
    let first = signatures::import_signature_png(dir.path(), &payload).expect("the first import");
    assert_eq!(first.id, "artwork");

    let second = signatures::import_signature_png(dir.path(), &payload).expect("the second import");
    assert_ne!(
        second.id, first.id,
        "the duplicate must get its own identifier"
    );
    assert!(dir.path().join(format!("{}.png", second.id)).is_file());
    assert!(dir.path().join(format!("{}.json", second.id)).is_file());

    // Both signatures are in the gallery.
    let list = signatures::list_signatures(dir.path());
    assert_eq!(list.signatures.len(), 2);

    let _ = std::fs::remove_file(&source);
}

#[test]
fn an_import_rejects_a_dangerous_identifier() {
    let dir = TempDir::new("import-id");
    let source = std::env::temp_dir().join(format!(
        "semi-utils-signature-import-id-source-{}.png",
        std::process::id()
    ));
    write_signature_fixture(&source, 40, 20);

    for id in ["../evil", "a/b", ".."] {
        let payload = signatures::ImportSignaturePayload {
            path: source.to_string_lossy().to_string(),
            id: Some(id.to_string()),
            name: None,
        };
        assert!(
            signatures::import_signature_png(dir.path(), &payload).is_err(),
            "the identifier {id:?} must be rejected"
        );
    }

    // Nothing was imported.
    let list = signatures::list_signatures(dir.path());
    assert!(list.signatures.is_empty());

    let _ = std::fs::remove_file(&source);
}

// ===========================================================================
// The verification
// ===========================================================================

#[test]
fn a_signature_is_verified() {
    let dir = TempDir::new("verify");
    write_signature_fixture(&dir.path().join("mine.png"), 64, 32);

    let result = signatures::verify_signature(dir.path(), "mine");
    assert!(result.ok, "{}", result.error);
    assert_eq!((result.width, result.height), (64, 32));

    // A missing file is reported.
    let missing = signatures::verify_signature(dir.path(), "nope");
    assert!(!missing.ok);
    assert!(!missing.error.is_empty());

    // A broken PNG is reported as well.
    std::fs::write(dir.path().join("broken.png"), b"not a png").unwrap();
    let broken = signatures::verify_signature(dir.path(), "broken");
    assert!(!broken.ok);
    assert!(!broken.error.is_empty());
}

// ===========================================================================
// The placement
// ===========================================================================

#[test]
fn the_alpha_channel_of_a_signature_is_kept() {
    // A PNG whose left half is opaque red and whose right half is fully
    // transparent.
    let mut buffer = image::RgbaImage::new(64, 64);
    for y in 0..64 {
        for x in 0..64 {
            let alpha = if x < 32 { 255 } else { 0 };
            buffer.put_pixel(x, y, image::Rgba([255, 0, 0, alpha]));
        }
    }
    let dir = TempDir::new("alpha");
    let source = dir.path().join("half.png");
    buffer.save(&source).unwrap();

    // The signature is pasted onto a black photo: the transparent half has to
    // stay black, the opaque half has to become red.
    let photo = Img::new(64, 64, [0, 0, 0, 255]);
    let png = semi_utils_desktop_lib::engine::signature::load_signature_png(&source)
        .expect("the PNG is loaded");
    let spec = SignatureSpec {
        id: "half".to_string(),
        anchor: SignatureAnchor::TopLeft,
        size_mode: SignatureSizeMode::Absolute,
        width: 64.0,
        margin_x: 0.0,
        margin_y: 0.0,
        ..Default::default()
    };

    let (x, y, width, height) = signature_rect(&spec, &photo, &png);
    assert_eq!((x, y, width, height), (0, 0, 64, 64));

    // The PNG is already 64px wide, therefore it is not scaled.
    let mut canvas = photo.clone();
    canvas.paste_masked(&png, x, y);

    // The left half is red, the right half is still black.
    assert_eq!(canvas.pixel(8, 32), [255, 0, 0, 255]);
    assert_eq!(canvas.pixel(56, 32), [0, 0, 0, 255]);
}

#[test]
fn the_drag_placement_lands_the_signature_where_the_user_dropped_it() {
    // A photo of 1000x1000 with a 2:1 signature.
    let photo = Img::new(1000, 1000, [0, 0, 0, 255]);
    let png = Img::new(200, 100, [0, 0, 0, 0]);

    // The signature sits in the bottom right corner.
    let mut spec = SignatureSpec {
        id: "x".to_string(),
        anchor: SignatureAnchor::BottomRight,
        size_mode: SignatureSizeMode::Absolute,
        width: 200.0,
        margin_x: 0.0,
        margin_y: 0.0,
        offset_x: 0.0,
        offset_y: 0.0,
        ..SignatureSpec::default()
    };
    assert_eq!(signature_rect(&spec, &photo, &png), (800, 900, 200, 100));

    // The user drags it 30% of the photo width to the left — the signature
    // lands at 500 instead of 800.
    spec.offset_x = -30.0;
    assert_eq!(signature_rect(&spec, &photo, &png), (500, 900, 200, 100));

    // The offset is a percentage of the axis, therefore it scales with the
    // photo: on a 2000px wide photo the very same offset moves it twice as
    // far (30% of 2000 = 600 instead of 30% of 1000 = 300).
    let wide = Img::new(2000, 1000, [0, 0, 0, 255]);
    assert_eq!(signature_rect(&spec, &wide, &png), (1200, 900, 200, 100));

    // The signature never leaves the photo.
    spec.offset_x = -100.0;
    let (x, _, _, _) = signature_rect(&spec, &photo, &png);
    assert_eq!(x, 0, "the signature must not leave the photo");
}

#[test]
fn the_size_of_a_signature_is_a_percentage_of_the_short_edge() {
    let photo = Img::new(4000, 1000, [0, 0, 0, 255]);
    let png = Img::new(400, 100, [0, 0, 0, 0]);
    let spec = SignatureSpec {
        id: "x".to_string(),
        width: 10.0,
        ..SignatureSpec::default()
    };
    // 10% of the short edge (1000) = 100 wide.
    assert_eq!(spec.pixel_width(photo.width, photo.height), 100);
    assert_eq!(signature_rect(&spec, &photo, &png).2, 100);
}

#[test]
fn a_signature_is_reset_to_its_default_placement() {
    let dir = signature_folder("reset", 48, 24);
    let signatures_dir = dir.path().join("signatures");

    // The user moved the signature and renamed it.
    signatures::save_signature(
        &signatures_dir,
        "mine",
        &SignatureSpec {
            id: "mine".to_string(),
            name: "我的签名".to_string(),
            anchor: SignatureAnchor::TopLeft,
            width: 42.0,
            offset_x: 9.0,
            ..Default::default()
        },
    )
    .unwrap();

    let reset = signatures::reset_signature(&signatures_dir, "mine").expect("the signature is reset");
    assert_eq!(reset.anchor, SignatureAnchor::BottomRight);
    assert_eq!(reset.offset_x, 0.0);
    assert_eq!(reset.name, "我的签名");
    // The PNG is never touched.
    assert!(signatures_dir.join("mine.png").is_file());
}

// ===========================================================================
// The render
// ===========================================================================

#[test]
fn a_missing_signature_does_not_break_the_render() {
    let engine = Engine::new(resources());
    let photo = test_photo();

    let overrides = signature_overrides("does-not-exist", "bottom_right", 20.0);
    let (rendered, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 640, 88)
        .expect("the render must survive a missing signature");

    assert!(rendered.is_file());
}

#[test]
fn a_signature_is_stamped_onto_the_photo() {
    let dir = signature_folder("render", 200, 100);
    let engine = Engine::new(resources_with(dir.path()));
    let photo = test_photo();

    // The plain preview (no signature).
    let (plain, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, None, 640, 88)
        .expect("a plain preview");

    // The very same preview with the signature.
    let overrides = signature_overrides("mine", "bottom_right", 25.0);
    let (signed, width, height) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 640, 88)
        .expect("a signed preview");

    assert!(width > 0 && height > 0);
    let plain_bytes = std::fs::read(&plain).expect("the plain preview");
    let signed_bytes = std::fs::read(&signed).expect("the signed preview");
    assert_ne!(plain_bytes, signed_bytes, "the signature was not rendered");
}

#[test]
fn the_anchor_of_a_signature_is_honoured() {
    use semi_utils_desktop_lib::engine::image::Img;

    let dir = signature_folder("anchor", 200, 100);
    let engine = Engine::new(resources_with(dir.path()));

    // A copy of the test photo — the signature is compared against the pixels
    // of the rendered result.
    let photo = image::open(test_photo()).expect("the test photo");
    let source = dir.path().join("photo.png");
    photo.save(&source).unwrap();

    let overrides = signature_overrides("mine", "top_left", 30.0);
    let (rendered, width, height) = engine
        .render_preview(&source, Some("标准水印"), None, Some(&overrides), 640, 88)
        .expect("a signed preview");

    let image = Img::from_rgba8(image::open(&rendered).unwrap().to_rgba8());
    assert_eq!((image.width, image.height), (width, height));

    // Compare the mean brightness of the top-left and the top-right corner.
    // The bottom of the photo carries the white watermark footer of the
    // template, therefore only the top corners are comparable.
    let corner_mean = |x0: u32, y0: u32| -> f64 {
        let mut sum = 0f64;
        let mut count = 0f64;
        for y in y0..(y0 + 30).min(image.height) {
            for x in x0..(x0 + 30).min(image.width) {
                let px = image.pixel(x, y);
                sum += px[0] as f64 + px[1] as f64 + px[2] as f64;
                count += 3.0;
            }
        }
        sum / count.max(1.0)
    };

    let top_left = corner_mean(0, 0);
    let top_right = corner_mean(image.width.saturating_sub(30), 0);
    assert!(
        top_left > top_right + 10.0,
        "the signature should sit in the top left corner (tl={top_left:.1} tr={top_right:.1})"
    );
}

#[test]
fn the_offset_and_the_opacity_of_a_signature_are_honoured() {
    let dir = signature_folder("offset", 200, 100);
    let engine = Engine::new(resources_with(dir.path()));
    let photo = test_photo();

    let mut overrides = signature_overrides("mine", "top_left", 25.0);
    let (plain, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 640, 88)
        .expect("a signed preview");

    // The very same signature, but pushed to the right by 30% of the photo.
    overrides["signature"]["offset_x"] = Json::from(30.0);
    let (shifted, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 640, 88)
        .expect("a shifted preview");
    assert_ne!(plain, shifted, "the offset did not move the signature");

    // A faded signature looks different as well.
    overrides["signature"]["offset_x"] = Json::from(0.0);
    overrides["signature"]["opacity"] = Json::from(0.15);
    let (faded, _, _) = engine
        .render_preview(&photo, Some("标准水印"), None, Some(&overrides), 640, 88)
        .expect("a faded preview");
    assert_ne!(plain, faded, "the opacity did not change the signature");
}

#[test]
fn a_batch_exports_the_signature_on_its_own() {
    use semi_utils_desktop_lib::engine::{BatchParams, EventSink};
    use std::sync::Mutex;

    /// Collects the events of a batch.
    #[derive(Default)]
    struct Collector {
        events: Mutex<Vec<Json>>,
    }

    impl EventSink for Collector {
        fn emit(&self, event: &Json) {
            self.events.lock().unwrap().push(event.clone());
        }
    }

    let dir = signature_folder("batch", 200, 100);
    let engine = Engine::new(resources_with(dir.path()));

    // The photo and the output folder of the batch.
    let output = dir.path().join("out");
    std::fs::create_dir_all(&output).unwrap();
    let photo = test_photo();

    let sink = std::sync::Arc::new(Collector::default());
    let params = BatchParams {
        files: vec![photo.to_string_lossy().to_string()],
        input_folder: None,
        output_folder: Some(output.to_string_lossy().to_string()),
        template_name: Some("标准水印".to_string()),
        use_jpeg_extension: false,
        override_existed: true,
        quality: Some(90),
        subsampling: Some(2),
        style_overrides: Some(signature_overrides("mine", "bottom_right", 25.0)),
        per_photo_overrides: None,
    };

    engine.process_batch(sink.clone(), "batch-signature", params);

    // The batch succeeded and the file was written.
    let events = sink.events.lock().unwrap().clone();
    let complete = events
        .iter()
        .find(|event| event["type"] == "complete")
        .expect("a complete event");
    assert_eq!(complete["success"], 1, "the batch failed: {complete}");

    let written = std::fs::read_dir(&output)
        .expect("the output folder")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.is_file())
        .expect("the exported file");
    assert!(written.is_file());
    assert!(std::fs::metadata(&written).unwrap().len() > 0);
}

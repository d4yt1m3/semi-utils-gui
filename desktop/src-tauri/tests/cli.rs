use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn call(cwd: &Path, args: &[&str], stdin: &str, code: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_semi-utils"))
        .current_dir(cwd)
        .env_remove("SEMI_UTILS_ROOT")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["ok"], code == 0);
    value
}

#[test]
fn discover_and_validate() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    let templates = call(root, &["templates"], "", 0);
    assert!(templates["templates"]
        .as_array()
        .unwrap()
        .contains(&json!("标准水印")));
    let models = call(root, &["run"], r#"{"command":"cameras"}"#, 0);
    assert!(models["cameras"]
        .as_array()
        .unwrap()
        .contains(&json!("FUJIFILM X-T3")));
    call(root, &["run"], r#"{"command":"templates","typo":true}"#, 2);
    call(root, &["run"], "{", 2);
    call(
        root,
        &[
            "render",
            "--template",
            "../bad",
            "--output-dir",
            "out",
            "a.jpg",
        ],
        "",
        2,
    );
    call(
        root,
        &[
            "render",
            "--template",
            "标准水印",
            "--quality",
            "101",
            "--output-dir",
            "out",
            "a.jpg",
        ],
        "",
        2,
    );
}

#[test]
fn render_and_protect_inputs() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    fs::create_dir(root.join("in")).unwrap();
    let photo = root.join("in/竖 图.png");
    image::RgbImage::new(480, 720).save(&photo).unwrap();
    let original = fs::read(&photo).unwrap();
    call(root, &["inspect", "in/竖 图.png"], "", 0);
    let mut request = json!({"command":"render","inputs":["in"],"template":"相机机身合成",
        "style":{"template_settings":{"visual":{"camera_model":"FUJIFILM X-T3"}}},"output_dir":"out"});
    fs::create_dir(root.join("out")).unwrap();
    let existing = root.join("out/竖 图.tmp");
    fs::write(&existing, b"keep").unwrap();
    let first = call(root, &["run"], &request.to_string(), 0);
    assert_eq!(first["success"], 1);
    let exported = root.join("out/竖 图.jpg");
    let result = image::open(&exported).unwrap();
    assert!(result.width() > result.height());
    assert_eq!(call(root, &["run"], &request.to_string(), 0)["skipped"], 1);
    request["overwrite"] = json!(true);
    request["output_dir"] = json!("in");
    call(root, &["run"], &request.to_string(), 2);
    fs::copy(&photo, root.join("in/竖 图.jpg")).unwrap();
    request["output_dir"] = json!("other");
    call(root, &["run"], &request.to_string(), 2);
    assert!(!root.join("other/竖 图.jpg").exists());
    fs::write(root.join("bad.jpg"), b"invalid").unwrap();
    let mixed = call(
        root,
        &[
            "render",
            "--template",
            "标准水印",
            "--output-dir",
            "out",
            "--overwrite",
            "bad.jpg",
            "in/竖 图.png",
        ],
        "",
        1,
    );
    assert_eq!(mixed["failure"], 1);
    assert_eq!(mixed["success"], 1);
    assert_eq!(fs::read(existing).unwrap(), b"keep");
    assert_eq!(fs::read(photo).unwrap(), original);
}

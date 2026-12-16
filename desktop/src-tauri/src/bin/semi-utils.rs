//! One request per invocation. Only the final JSON document goes to stdout.
use semi_utils_desktop_lib::{
    commands::{files, templates},
    engine::{self, postcard, BatchParams, Engine, EventSink, Resources},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    env, fs, io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{Arc, Mutex},
};

const HELP: &str = "semi-utils templates | cameras | inspect FILE | run
semi-utils render --template NAME --output-dir DIR [--quality 1..100] [--overwrite] [--style JSON] [--] FILE_OR_DIR...
run reads one JSON request on stdin, e.g.
{\"command\":\"render\",\"template\":\"标准水印\",\"output_dir\":\"out\",\"inputs\":[\"photo.jpg\"]}
Exit 0: success or skipped, 1: batch failure, 2: invalid request or setup error.";

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Templates {},
    Cameras {},
    Inspect {
        path: PathBuf,
    },
    Render {
        inputs: Vec<String>,
        template: String,
        output_dir: PathBuf,
        quality: Option<u8>,
        #[serde(default)]
        overwrite: bool,
        style: Option<Value>,
    },
}

fn parse(args: &[String]) -> Result<Request, String> {
    match args {
        [cmd] if cmd == "run" => {
            serde_json::from_reader(io::stdin().lock()).map_err(|e| e.to_string())
        }
        [cmd] if cmd == "templates" => Ok(Request::Templates {}),
        [cmd] if cmd == "cameras" => Ok(Request::Cameras {}),
        [cmd, path] if cmd == "inspect" => Ok(Request::Inspect { path: path.into() }),
        [cmd, rest @ ..] if cmd == "render" => {
            let mut args = rest.iter();
            let mut inputs = vec![];
            let mut request = json!({"command":"render"});
            while let Some(flag) = args.next() {
                let key = match flag.as_str() {
                    "--" => {
                        inputs.extend(args.cloned());
                        break;
                    }
                    "--overwrite" => "overwrite",
                    "--template" => "template",
                    "--output-dir" => "output_dir",
                    "--quality" => "quality",
                    "--style" => "style",
                    _ if flag.starts_with('-') => return Err(format!("未知参数 {flag}")),
                    _ => {
                        inputs.push(flag.clone());
                        continue;
                    }
                };
                if request.get(key).is_some() {
                    return Err(format!("重复参数 {flag}"));
                }
                request[key] = if key == "overwrite" {
                    json!(true)
                } else {
                    let value = args
                        .next()
                        .filter(|v| !v.starts_with("--"))
                        .ok_or_else(|| format!("{flag} 缺少值"))?;
                    match key {
                        "quality" | "style" => {
                            serde_json::from_str(value).map_err(|e| format!("{flag}: {e}"))?
                        }
                        _ => json!(value),
                    }
                };
            }
            request["inputs"] = json!(inputs);
            serde_json::from_value(request).map_err(|e| e.to_string())
        }
        _ => Err(HELP.into()),
    }
}

#[derive(Default)]
struct Report(Mutex<Value>);
impl EventSink for Report {
    fn emit(&self, event: &Value) {
        let mut report = self.0.lock().unwrap();
        match event["type"].as_str() {
            Some("start") => *report = json!({"results":[]}),
            Some("progress") => report["results"].as_array_mut().unwrap().push(json!({
                "status":event["status"],"error":event["error"],"output_path":event["output_path"]
            })),
            Some("error") => report["error"] = event["error"].clone(),
            Some("complete") => {
                for key in ["total", "success", "skipped", "failure"] {
                    report[key] = event[key].clone();
                }
                report["ok"] = json!(event["failure"] == 0 && event["cancelled"] == false);
            }
            _ => {}
        }
    }
}

fn config_dir() -> Result<PathBuf, String> {
    let root = match env::var_os("SEMI_UTILS_ROOT") {
        Some(path) => PathBuf::from(path),
        None => {
            let exe = env::current_exe().map_err(|e| e.to_string())?;
            let dir = exe.parent().unwrap();
            if dir.join("config/templates").is_dir() {
                dir.to_owned()
            } else {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
            }
        }
    };
    let config = root.join("config");
    if !config.join("templates").is_dir() {
        return Err("缺少 config/templates，请指定 SEMI_UTILS_ROOT".into());
    }
    Ok(config)
}

fn execute(req: Request) -> Result<Value, String> {
    let config = config_dir()?;
    let cache = tempfile::tempdir().map_err(|e| e.to_string())?;
    let engine = Engine::new(Resources::new(&config, &config, cache.path()));
    match req {
        Request::Templates {} => Ok(
            json!({"ok":true,"templates":templates::list_templates(&engine.resources().templates_dir)}),
        ),
        Request::Cameras {} => {
            let dir =
                engine::filters::camera_bodies_dir(engine.resources()).ok_or("未找到机身资源")?;
            let data = fs::read(dir.join("catalog.json")).map_err(|e| e.to_string())?;
            let cameras: Vec<Value> = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            Ok(json!({"ok":true,"cameras":cameras.iter().map(|c|&c["model"]).collect::<Vec<_>>()}))
        }
        Request::Inspect { path } => {
            let path = path.canonicalize().map_err(|e| e.to_string())?;
            if !path.is_file() {
                return Err("请指定照片文件".into());
            }
            Ok(json!({"ok":true,"path":path,"exif":engine.get_exif(&path)}))
        }
        Request::Render {
            inputs,
            template,
            output_dir,
            quality,
            overwrite,
            style,
        } => {
            templates::validate_template_name(&template)?;
            engine.template_content(&template)?;
            if !matches!(quality, None | Some(1..=100)) {
                return Err("quality 应为 1 到 100".into());
            }
            if style.as_ref().is_some_and(|v| !v.is_object()) {
                return Err("style 应为 JSON 对象".into());
            }
            if output_dir.to_string_lossy().trim().is_empty() || inputs.is_empty() {
                return Err("必须提供输入和输出目录".into());
            }
            let suffixes = files::parse_suffixes(None);
            let mut photos = vec![];
            let mut seen = HashSet::new();
            let mut folders = vec![];
            for input in inputs {
                let entries = files::expand_paths(std::slice::from_ref(&input), &suffixes);
                if entries.is_empty() {
                    return Err(format!("找不到支持的照片: {input}"));
                }
                let path = Path::new(input.trim());
                if path.is_dir() {
                    folders.push(path.canonicalize().map_err(|e| e.to_string())?);
                }
                for entry in entries {
                    if seen.insert(entry.path.clone()) {
                        photos.push(entry.path);
                    }
                }
            }
            fs::create_dir_all(&output_dir).map_err(|e| e.to_string())?;
            let out = output_dir.canonicalize().map_err(|e| e.to_string())?;
            if folders.iter().any(|p| out.starts_with(p)) {
                return Err("输出目录不能位于输入目录内".into());
            }
            let paired = template == postcard::TEMPLATE
                && engine::signature::spec_from_overrides(style.as_ref()).is_none();
            let params = BatchParams {
                files: photos,
                output_folder: Some(out.to_str().ok_or("输出路径不是 UTF-8")?.into()),
                template_name: Some(template),
                quality,
                override_existed: overwrite,
                use_jpeg_extension: true,
                style_overrides: style,
                ..Default::default()
            };
            let mut destinations = HashSet::new();
            let mut plan = vec![];
            for file in &params.files {
                let source = Path::new(file);
                if source.parent() == Some(out.as_path()) {
                    return Err("输出目录不能与原图目录相同".into());
                }
                let base = engine::batch_output_path(source, &params);
                let outputs = if paired {
                    postcard::output_paths(&base).to_vec()
                } else {
                    vec![base]
                };
                for path in &outputs {
                    if !destinations.insert(path.to_string_lossy().to_lowercase())
                        || path.is_symlink()
                        || path.is_dir()
                    {
                        return Err(format!("输出路径冲突: {}", path.display()));
                    }
                }
                plan.push((file.clone(), outputs));
            }
            let report = Arc::new(Report::default());
            engine.process_batch(report.clone(), &engine::new_batch_id(), params);
            let mut result = report.0.lock().unwrap().take();
            // The engine emits progress in the same order as BatchParams.files.
            for (item, (input, outputs)) in result["results"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .zip(plan)
            {
                item["input"] = json!(input);
                if !item["output_path"].is_null() {
                    item["outputs"] = json!(outputs);
                }
            }
            Ok(result)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let response = match args.as_slice() {
        [cmd] if cmd == "--help" || cmd == "-h" => Ok(json!({"ok":true,"usage":HELP})),
        [cmd] if cmd == "--version" => Ok(json!({"ok":true,"version":env!("CARGO_PKG_VERSION")})),
        _ => parse(&args).and_then(execute),
    };
    let (body, code) = match response {
        Ok(body) if body["ok"] == true => (body, 0),
        Ok(body) => (body, 1),
        Err(error) => (json!({"ok":false,"error":error}), 2),
    };
    println!("{body}");
    ExitCode::from(code)
}

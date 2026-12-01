//! Management of the Python sidecar worker.
//!
//! The worker is a long running process that speaks NDJSON:
//!
//! * **Requests** are written to `stdin`, one JSON object per line:
//!   ```json
//!   {"id": 1, "method": "process_batch", "params": { "files": [] }}
//!   ```
//! * **Responses** are written to `stdout` and carry the `id` of the request:
//!   ```json
//!   {"id": 1, "type": "result", "result": {}}
//!   {"id": 1, "type": "error", "error": "boom"}
//!   ```
//! * **Events** are written to `stdout` without an `id` and are forwarded to
//!   the webview as `process:event`:
//!   ```json
//!   {"type": "progress", "data": { "processed": 1 }}
//!   ```
//!
//! See `desktop/src-tauri/WORKER_PROTOCOL.md` for the full description.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::{AppHandle, Emitter};
use tokio::sync::oneshot;

use crate::commands::paths::{self, AppPaths};

/// Name of the event that is emitted to the webview.
pub const PROCESS_EVENT: &str = "process:event";

/// How long we wait for a response of the worker.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(300);

/// Name of the bundled sidecar.
pub const SIDECAR_NAME: &str = "semi-utils-worker";

/// Describes how the worker process has to be started.
#[derive(Debug, Clone)]
pub struct WorkerCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
}

/// State of the worker process.
struct Inner {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    next_id: u64,
    pending: HashMap<String, oneshot::Sender<Result<Value, String>>>,
}

/// Owns the worker process and routes its messages.
pub struct WorkerManager {
    inner: Arc<Mutex<Inner>>,
    spawn_lock: Mutex<()>,
    app: AppHandle,
}

impl WorkerManager {
    /// Creates a new (not yet started) worker manager.
    pub fn new(app: AppHandle) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Inner {
                child: None,
                stdin: None,
                next_id: 1,
                pending: HashMap::new(),
            })),
            spawn_lock: Mutex::new(()),
            app,
        }
    }

    /// Sends a request to the worker and waits for the matching response.
    pub async fn call(&self, cmd: &str, params: Value) -> Result<Value, String> {
        self.ensure_started()?;

        let (sender, receiver) = oneshot::channel();

        let id = {
            let mut inner = self.lock();
            let id = format!("req-{}", inner.next_id);
            inner.next_id += 1;
            inner.pending.insert(id.clone(), sender);

            if let Err(err) = write_request(&mut inner, &id, cmd, params) {
                inner.pending.remove(&id);
                return Err(err);
            }

            id
        };

        match tokio::time::timeout(RESPONSE_TIMEOUT, receiver).await {
            Ok(Ok(response)) => response,
            Ok(Err(_)) => Err("worker 响应通道已关闭".to_string()),
            Err(_) => {
                self.lock().pending.remove(&id);
                Err(format!("worker 响应超时: {cmd}"))
            }
        }
    }

    /// Sends a request to the worker without waiting for its response.
    pub fn send(&self, cmd: &str, params: Value) -> Result<String, String> {
        self.ensure_started()?;

        let mut inner = self.lock();
        let id = format!("req-{}", inner.next_id);
        inner.next_id += 1;
        write_request(&mut inner, &id, cmd, params)?;
        Ok(id)
    }

    /// Sends a request with an explicit caller-provided request/batch id.
    pub fn send_with_id(&self, id: &str, cmd: &str, params: Value) -> Result<(), String> {
        self.ensure_started()?;

        let mut inner = self.lock();
        write_request(&mut inner, id, cmd, params)
    }

    /// Stops the worker process (closing `stdin` first).
    pub fn shutdown(&self) {
        let mut inner = self.lock();

        // Closing stdin tells the worker to exit on its own.
        inner.stdin = None;

        if let Some(mut child) = inner.child.take() {
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        log::info!("worker 已退出: {status}");
                        break;
                    }
                    Ok(None) => {
                        if Instant::now() >= deadline {
                            log::warn!("worker 未在超时时间内退出, 强制终止");
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    Err(err) => {
                        log::warn!("等待 worker 退出失败: {err}");
                        break;
                    }
                }
            }
        }

        let pending = std::mem::take(&mut inner.pending);
        for (_, sender) in pending {
            let _ = sender.send(Err("worker 已停止".to_string()));
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// Makes sure that the worker process is running.
    fn ensure_started(&self) -> Result<(), String> {
        {
            let mut inner = self.lock();
            if let Some(child) = inner.child.as_mut() {
                match child.try_wait() {
                    Ok(None) => return Ok(()),
                    Ok(Some(status)) => {
                        log::warn!("worker 已退出 ({status}), 正在重新启动");
                    }
                    Err(err) => {
                        log::warn!("无法检查 worker 状态: {err}");
                    }
                }
            }
            inner.child = None;
            inner.stdin = None;
        }

        // Only one thread may start the worker.
        let _guard = match self.spawn_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };

        // Another thread may have started the worker in the meantime.
        {
            let mut inner = self.lock();
            if let Some(child) = inner.child.as_mut() {
                if let Ok(None) = child.try_wait() {
                    return Ok(());
                }
            }
            inner.child = None;
            inner.stdin = None;
        }

        let paths = paths::resolve(&self.app)?;
        let command = resolve_command(&paths)?;
        spawn_worker(Arc::clone(&self.inner), self.app.clone(), command)
    }
}

/// Writes a flat NDJSON request to the worker matching `worker.py`:
/// `{"id": "...", "cmd": "<cmd>", ...params}`
fn write_request(
    inner: &mut Inner,
    id: &str,
    cmd: &str,
    params: Value,
) -> Result<(), String> {
    let mut map = match params {
        Value::Object(obj) => obj,
        Value::Null => serde_json::Map::new(),
        other => {
            let mut obj = serde_json::Map::new();
            obj.insert("params".to_string(), other);
            obj
        }
    };
    map.insert("id".to_string(), Value::String(id.to_string()));
    map.insert("cmd".to_string(), Value::String(cmd.to_string()));
    let request = Value::Object(map);

    let line = serde_json::to_string(&request).map_err(|e| e.to_string())?;

    let stdin = inner
        .stdin
        .as_mut()
        .ok_or_else(|| "worker 进程未启动".to_string())?;

    stdin
        .write_all(line.as_bytes())
        .and_then(|_| stdin.write_all(b"\n"))
        .and_then(|_| stdin.flush())
        .map_err(|e| format!("无法向 worker 发送命令: {e}"))
}

/// Starts the worker process and its reader threads.
fn spawn_worker(
    inner: Arc<Mutex<Inner>>,
    app: AppHandle,
    command: WorkerCommand,
) -> Result<(), String> {
    log::info!(
        "启动 worker: {} {}",
        command.program.display(),
        command.args.join(" ")
    );

    let mut process = Command::new(&command.program);
    process
        .args(&command.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(cwd) = &command.cwd {
        process.current_dir(cwd);
    }

    let mut child = process
        .spawn()
        .map_err(|e| format!("无法启动 worker {}: {e}", command.program.display()))?;

    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法获取 worker 的 stdin".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法获取 worker 的 stdout".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法获取 worker 的 stderr".to_string())?;

    {
        let mut guard = match inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.child = Some(child);
        guard.stdin = Some(stdin);
    }

    spawn_reader_threads(inner, app, stdout, stderr);

    Ok(())
}

/// Builds the command that starts the worker.
///
/// * Development builds run `worker.py` with the Python interpreter of the
///   repository (`.venv/bin/python`, `uv run python` or `python3`).
/// * Release builds run the bundled `semi-utils-worker` sidecar.
pub fn resolve_command(paths: &AppPaths) -> Result<WorkerCommand, String> {
    if paths::is_dev() {
        development_command(paths)
    } else {
        release_command(paths)
    }
}

/// Command used during development: run `worker.py` with the local Python.
fn development_command(paths: &AppPaths) -> Result<WorkerCommand, String> {
    let repo_root = paths::repo_root();
    let script = repo_root.join("worker.py");

    if !script.exists() {
        return Err(format!("未找到 worker 脚本: {}", script.display()));
    }

    let mut args: Vec<String> = Vec::new();
    let program;

    let venv_python = if cfg!(windows) {
        repo_root.join(".venv").join("Scripts").join("python.exe")
    } else {
        repo_root.join(".venv").join("bin").join("python")
    };

    if venv_python.exists() {
        program = venv_python;
    } else if let Some(uv) = find_in_path("uv") {
        args.push("run".to_string());
        args.push("python".to_string());
        program = uv;
    } else if let Some(python) = find_in_path(if cfg!(windows) { "python" } else { "python3" })
    {
        program = python;
    } else {
        return Err("未找到 Python 解释器 (请创建 .venv 或安装 uv / python3)".to_string());
    }

    args.push(script.to_string_lossy().to_string());
    args.push("--data-dir".to_string());
    args.push(paths.data_dir.to_string_lossy().to_string());
    args.push("--resource-dir".to_string());
    args.push(paths.resource_dir.to_string_lossy().to_string());
    args.push("--log-dir".to_string());
    args.push(paths.log_dir.to_string_lossy().to_string());

    Ok(WorkerCommand {
        program,
        args,
        cwd: Some(repo_root),
    })
}

/// Command used by release builds: run the bundled sidecar.
fn release_command(paths: &AppPaths) -> Result<WorkerCommand, String> {
    let binary_name = if cfg!(windows) {
        format!("{SIDECAR_NAME}.exe")
    } else {
        SIDECAR_NAME.to_string()
    };

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(dir) = current_exe.parent() {
            candidates.push(dir.join(&binary_name));
        }
    }
    candidates.push(paths.resource_root.join(&binary_name));

    let program = candidates
        .into_iter()
        .find(|candidate| candidate.exists())
        .ok_or_else(|| format!("未找到 sidecar 可执行文件: {binary_name}"))?;

    let mut args: Vec<String> = Vec::new();
    args.push("--data-dir".to_string());
    args.push(paths.data_dir.to_string_lossy().to_string());
    args.push("--resource-dir".to_string());
    args.push(paths.resource_dir.to_string_lossy().to_string());

    let exiftool = exiftool_path(paths);
    if exiftool.exists() {
        args.push("--exiftool-path".to_string());
        args.push(exiftool.to_string_lossy().to_string());
    }

    args.push("--log-dir".to_string());
    args.push(paths.log_dir.to_string_lossy().to_string());

    Ok(WorkerCommand {
        program,
        args,
        cwd: Some(paths.app_data_dir.clone()),
    })
}

/// Path of the bundled `exiftool` executable.
pub fn exiftool_path(paths: &AppPaths) -> PathBuf {
    let name = if cfg!(windows) {
        "exiftool.exe"
    } else {
        "exiftool"
    };
    paths.resource_root.join("exiftool").join(name)
}

/// Looks a program up in the `PATH` environment variable.
pub fn find_in_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let extensions: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string())
            .split(';')
            .map(|ext| ext.to_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };

    for dir in std::env::split_paths(&path) {
        for extension in &extensions {
            let candidate = dir.join(format!("{program}{extension}"));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

/// Spawns the threads that read `stdout` / `stderr` of the worker.
fn spawn_reader_threads(
    inner: Arc<Mutex<Inner>>,
    app: AppHandle,
    stdout: ChildStdout,
    stderr: std::process::ChildStderr,
) {
    let stdout_inner = Arc::clone(&inner);
    std::thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(value) => handle_message(&stdout_inner, &app, value),
                Err(err) => log::warn!("无法解析 worker 输出 ({err}): {trimmed}"),
            }
        }

        // The worker closed its stdout -> it is gone.
        let mut guard = match stdout_inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.child = None;
        guard.stdin = None;
        let pending = std::mem::take(&mut guard.pending);
        drop(guard);

        for (_, sender) in pending {
            let _ = sender.send(Err("worker 进程已退出".to_string()));
        }
    });

    std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let trimmed = line.trim_end();
            if trimmed.is_empty() {
                continue;
            }
            log::info!("[worker] {trimmed}");
        }
    });
}

/// Routes a message of the worker:
/// - Stream events (`start` / `progress` / `complete`) are always forwarded to the webview.
/// - RPC responses (`result` / `error`) with a pending `id` resolve their caller's oneshot channel;
///   unmatched `error` events are forwarded to the webview so batch errors surface cleanly.
fn handle_message(inner: &Arc<Mutex<Inner>>, app: &AppHandle, value: Value) {
    let msg_type = value
        .get("type")
        .and_then(|t| t.as_str())
        .unwrap_or("");

    if matches!(msg_type, "start" | "progress" | "complete") {
        emit_event(app, value);
        return;
    }

    let id = match value.get("id") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    };

    if let Some(id) = id {
        let sender = {
            let mut guard = match inner.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.pending.remove(&id)
        };

        if let Some(sender) = sender {
            let is_error = msg_type.eq_ignore_ascii_case("error")
                || value.get("ok").and_then(|v| v.as_bool()) == Some(false)
                || (value.get("error").is_some()
                    && value.get("data").is_none()
                    && value.get("result").is_none());

            let response = if is_error {
                Err(error_message(&value))
            } else {
                Ok(value
                    .get("data")
                    .or_else(|| value.get("result"))
                    .cloned()
                    .unwrap_or_else(|| value.clone()))
            };

            let _ = sender.send(response);
            return;
        }
    }

    emit_event(app, value);
}

/// Forwards an event of the worker to the webview.
///
/// The payload contains the `type` of the event, the original `data` object and
/// - for convenience - all fields of `data` inlined at the top level.
fn emit_event(app: &AppHandle, value: Value) {
    let mut payload = match value {
        Value::Object(map) => map,
        other => {
            let mut map = serde_json::Map::new();
            map.insert("data".to_string(), other);
            map
        }
    };

    if let Some(Value::Object(data)) = payload.get("data").cloned() {
        for (key, item) in data {
            payload.entry(key).or_insert(item);
        }
    }

    if let Err(err) = app.emit(PROCESS_EVENT, Value::Object(payload)) {
        log::error!("无法向界面发送事件: {err}");
    }
}

/// Extracts a human readable error message out of a worker response.
pub fn error_message(value: &Value) -> String {
    match value.get("error") {
        Some(Value::String(message)) => message.clone(),
        Some(Value::Object(map)) => map
            .get("message")
            .and_then(|m| m.as_str())
            .map(|m| m.to_string())
            .unwrap_or_else(|| Value::Object(map.clone()).to_string()),
        Some(other) => other.to_string(),
        None => value
            .get("message")
            .and_then(|m| m.as_str())
            .map(|m| m.to_string())
            .unwrap_or_else(|| "worker 返回了未知错误".to_string()),
    }
}

/// Extracts a file path out of a worker response.
pub fn extract_path(value: &Value) -> Option<String> {
    for key in ["path", "converted_path", "output_path", "file_path", "result"] {
        match value.get(key) {
            Some(Value::String(path)) => return Some(path.clone()),
            Some(Value::Object(_)) => {
                if let Some(path) = extract_path(value.get(key).unwrap()) {
                    return Some(path);
                }
            }
            _ => {}
        }
    }
    None
}

/// Creates a new batch identifier.
pub fn new_batch_id() -> String {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let sequence = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    format!("batch-{now}-{sequence}")
}

/// Path of the worker script (development mode only).
pub fn worker_script_path() -> PathBuf {
    paths::repo_root().join("worker.py")
}

/// Returns `true` when the given path points to a HEIC image.
pub fn is_heic(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            let extension = extension.to_ascii_lowercase();
            extension == "heic" || extension == "heif"
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn extracts_error_messages() {
        let value = json!({"id": 1, "type": "error", "error": "boom"});
        assert_eq!(error_message(&value), "boom");

        let value = json!({"id": 1, "type": "error", "error": {"message": "boom"}});
        assert_eq!(error_message(&value), "boom");

        let value = json!({"id": 1, "type": "error"});
        assert_eq!(error_message(&value), "worker 返回了未知错误");
    }

    #[test]
    fn extracts_paths_from_responses() {
        assert_eq!(
            extract_path(&json!({"path": "/tmp/a.jpg"})),
            Some("/tmp/a.jpg".to_string())
        );
        assert_eq!(
            extract_path(&json!({"converted_path": "/tmp/b.jpg"})),
            Some("/tmp/b.jpg".to_string())
        );
        assert_eq!(
            extract_path(&json!({"result": {"path": "/tmp/c.jpg"}})),
            Some("/tmp/c.jpg".to_string())
        );
        assert_eq!(extract_path(&json!({"foo": 1})), None);
    }

    #[test]
    fn detects_heic_files() {
        assert!(is_heic(Path::new("/tmp/a.HEIC")));
        assert!(is_heic(Path::new("/tmp/a.heif")));
        assert!(!is_heic(Path::new("/tmp/a.jpg")));
        assert!(!is_heic(Path::new("/tmp/a")));
    }

    #[test]
    fn batch_ids_are_unique() {
        let first = new_batch_id();
        let second = new_batch_id();
        assert!(first.starts_with("batch-"));
        assert_ne!(first, second);
    }

    #[test]
    fn finds_python_on_the_path() {
        // The test suite runs on machines that have a Python interpreter.
        assert!(find_in_path("python3").is_some() || find_in_path("python").is_some());
    }
}

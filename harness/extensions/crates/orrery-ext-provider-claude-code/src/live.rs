//! One live `claude` process, its control channel, and the pool that keeps it
//! between model calls (decision 0114 §6).
//!
//! Stdout is read by one task. It answers MCP on the control channel itself, so
//! a `tools/call` can stay open while Orrery's loop works; everything else goes
//! to whichever stream currently holds the process.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use orrery_proto::{Message, ToolDescriptor};
use orrery_provider::{ModelInfo, ProviderError};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Child;
use tokio::sync::mpsc;

use crate::history::{Expect, Next, ToolMap};
use crate::launch;

/// At most this many parked processes (decision 0114, Limits: about 210 MB each).
const MAX_PARKED: usize = 3;
/// A parked process closes after this long unused.
const IDLE: Duration = Duration::from_secs(5 * 60);
/// The frame the reader hands on for a line that is not JSON.
pub const NOT_JSON: &str = "$not-json";
/// How much of a process's stderr a failure may quote.
const STDERR_TAIL: usize = 2 * 1024;

/// A held `tools/call`, waiting for its result, or the result waiting for it:
/// `claude` sends the next call only once the previous is answered.
#[derive(Default)]
struct Calls {
    waiting: HashMap<String, (String, Value)>,
    answers: HashMap<String, Value>,
}

/// What the reader and a stream share.
struct Shared {
    stdin: mpsc::UnboundedSender<String>,
    calls: Mutex<Calls>,
    overage: AtomicBool,
    version: Mutex<String>,
    stderr: Mutex<String>,
    tools: Value,
}

impl Shared {
    fn send(&self, frame: &Value) {
        let _ = self.stdin.send(frame.to_string());
    }

    fn control_answer(&self, request_id: &str, response: Value) {
        self.send(&json!({
            "type": "control_response",
            "response": { "subtype": "success", "request_id": request_id, "response": response },
        }));
    }

    fn mcp_answer(&self, request_id: &str, id: &Value, result: Value) {
        self.control_answer(
            request_id,
            json!({ "mcp_response": { "jsonrpc": "2.0", "id": id, "result": result } }),
        );
    }

    /// One MCP message. `tools/call` is held unless its result is already here.
    fn mcp(&self, request_id: &str, message: &Value) {
        let id = message.get("id");
        match message["method"].as_str().unwrap_or_default() {
            "initialize" => self.mcp_answer(
                request_id,
                id.unwrap_or(&Value::Null),
                json!({
                    "protocolVersion": message["params"]["protocolVersion"],
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": launch::SERVER, "version": env!("CARGO_PKG_VERSION") },
                }),
            ),
            "tools/list" => {
                self.mcp_answer(request_id, id.unwrap_or(&Value::Null), self.tools.clone());
            }
            "tools/call" => {
                let tool_use = message["params"]["_meta"]["claudecode/toolUseId"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                let id = id.cloned().unwrap_or(Value::Null);
                let mut calls = self.calls.lock().expect("calls lock");
                if let Some(result) = calls.answers.remove(&tool_use) {
                    drop(calls);
                    self.mcp_answer(request_id, &id, result);
                } else {
                    calls.waiting.insert(tool_use, (request_id.to_owned(), id));
                }
            }
            _ => self.mcp_answer(request_id, id.unwrap_or(&json!(0)), json!({})),
        }
    }

    /// Hand results to the calls they answer, now or as each arrives.
    fn answer(&self, answers: Vec<(String, Value)>) {
        for (tool_use, result) in answers {
            let mut calls = self.calls.lock().expect("calls lock");
            if let Some((request_id, id)) = calls.waiting.remove(&tool_use) {
                drop(calls);
                self.mcp_answer(&request_id, &id, result);
            } else {
                calls.answers.insert(tool_use, result);
            }
        }
    }
}

/// One running `claude`. Dropping it ends the process, which closes its request.
pub struct Live {
    child: Child,
    frames: mpsc::UnboundedReceiver<Value>,
    shared: Arc<Shared>,
    shim: bool,
    _files: tempfile::TempDir,
}

impl Drop for Live {
    fn drop(&mut self) {
        // Through a shim the child is `cmd.exe` and `claude` its grandchild, so
        // the kill-on-drop below would leave it talking: end the tree, by this PID.
        if self.shim
            && let Some(pid) = self.child.id()
        {
            let _ = orrery_ext_api::proc::command("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

impl Live {
    /// Start `claude` for this model, prompt and tools, in `cwd`.
    ///
    /// # Errors
    ///
    /// Its files could not be written, or it would not start.
    pub fn start(
        program: &Path,
        model: &str,
        system: &str,
        extra_body: &Value,
        tools: &[ToolDescriptor],
        map: &ToolMap,
        cwd: &Path,
    ) -> Result<Self, ProviderError> {
        let failed = |e: std::io::Error| {
            ProviderError::Connection(format!("could not start `{}`: {e}", program.display()))
        };
        static SWEPT: std::sync::Once = std::sync::Once::new();
        SWEPT.call_once(|| sweep(&std::env::temp_dir(), STALE_AFTER));
        let files = tempfile::Builder::new()
            .prefix(FILES_PREFIX)
            .tempdir()
            .map_err(failed)?;
        let system_file = files.path().join("system.md");
        let settings_file = files.path().join("settings.json");
        std::fs::write(&system_file, system).map_err(failed)?;
        std::fs::write(&settings_file, launch::settings_file(extra_body)).map_err(failed)?;
        let shim = launch::is_shim(program);
        // A `cmd.exe` line cannot carry this JSON: a file holds it there.
        let mcp = if shim {
            let path = files.path().join("mcp.json");
            std::fs::write(&path, launch::mcp_config()).map_err(failed)?;
            path.display().to_string()
        } else {
            launch::mcp_config()
        };
        let wire: Vec<String> = tools.iter().map(|t| map.wire(&t.name)).collect();
        let args = launch::flags(model, &system_file, &settings_file, &wire, &mcp);
        let mut child = launch::command(program, &args, cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(failed)?;
        let mut stdin = child.stdin.take().expect("stdin is piped");
        let stdout = child.stdout.take().expect("stdout is piped");
        let mut stderr = child.stderr.take().expect("stderr is piped");

        let (stdin_tx, mut stdin_rx) = mpsc::unbounded_channel::<String>();
        let (frames_tx, frames) = mpsc::unbounded_channel();
        let shared = Arc::new(Shared {
            stdin: stdin_tx,
            calls: Mutex::default(),
            overage: AtomicBool::new(false),
            version: Mutex::default(),
            stderr: Mutex::default(),
            tools: crate::history::tool_list(tools, map),
        });
        tokio::spawn(async move {
            while let Some(line) = stdin_rx.recv().await {
                if stdin.write_all(line.as_bytes()).await.is_err()
                    || stdin.write_all(b"\n").await.is_err()
                    || stdin.flush().await.is_err()
                {
                    return;
                }
            }
        });
        let reader = Arc::clone(&shared);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if line.trim().is_empty() {
                    continue;
                }
                let Ok(frame) = serde_json::from_str::<Value>(&line) else {
                    let _ = frames_tx.send(json!({ "type": NOT_JSON }));
                    continue;
                };
                if let Some(frame) = read(&reader, frame) {
                    let _ = frames_tx.send(frame);
                }
            }
        });
        // Read to the end, always: a full stderr pipe would stop the process.
        let tail = Arc::clone(&shared);
        tokio::spawn(async move {
            let mut chunk = [0u8; 1024];
            while let Ok(n) = stderr.read(&mut chunk).await {
                if n == 0 {
                    return;
                }
                let mut kept = tail.stderr.lock().expect("stderr lock");
                kept.push_str(&String::from_utf8_lossy(&chunk[..n]));
                if kept.len() > STDERR_TAIL {
                    let cut = kept.len() - STDERR_TAIL;
                    let cut = (cut..kept.len())
                        .find(|i| kept.is_char_boundary(*i))
                        .unwrap_or(0);
                    kept.drain(..cut);
                }
            }
        });
        Ok(Self {
            child,
            frames,
            shared,
            shim,
            _files: files,
        })
    }

    /// The next frame this process sent; `None` once it has ended.
    pub async fn next(&mut self) -> Option<Value> {
        self.frames.recv().await
    }

    /// Send one input frame.
    pub fn send(&self, frame: &Value) {
        self.shared.send(frame);
    }

    /// Hand results to the held tool calls.
    pub fn answer(&self, answers: Vec<(String, Value)>) {
        self.shared.answer(answers);
    }

    /// Whether a response was marked as drawing on usage credits.
    #[must_use]
    pub fn on_credits(&self) -> bool {
        self.shared.overage.load(Ordering::SeqCst)
    }

    /// The failure for a frame this build cannot read, naming the version found.
    #[must_use]
    pub fn unreadable(&self, what: &str) -> ProviderError {
        let version = self.shared.version.lock().expect("version lock").clone();
        let version = if version.is_empty() {
            "of an unknown version".to_owned()
        } else {
            version
        };
        ProviderError::BadRequest(format!(
            "Claude Code {version} sent {what}, which this build cannot read. A Claude Code update can change this: update Orrery, or use another provider."
        ))
    }

    /// The failure for a process that ended, quoting what it said.
    #[must_use]
    pub fn gone(&self) -> ProviderError {
        let tail = self.shared.stderr.lock().expect("stderr lock").clone();
        let tail = tail.trim();
        ProviderError::Connection(if tail.is_empty() {
            "Claude Code stopped before the response ended".to_owned()
        } else {
            format!("Claude Code stopped before the response ended: {tail}")
        })
    }

    fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Send a replayed history. Each `shouldQuery: false` user frame gets a
    /// zero-turn `result` to wait for; an assistant frame gets none; the last
    /// frame asks for the model call.
    ///
    /// # Errors
    ///
    /// The process failed or ended before the history was in.
    pub async fn replay(&mut self, frames: &[Value]) -> Result<(), ProviderError> {
        for frame in frames {
            self.send(frame);
            if frame["shouldQuery"] != Value::Bool(false) {
                continue;
            }
            loop {
                let Some(got) = self.next().await else {
                    return Err(self.gone());
                };
                if got["type"] == NOT_JSON {
                    return Err(self.unreadable("a line that is not JSON"));
                }
                if got["type"] == "result" {
                    if got["is_error"] == Value::Bool(true) {
                        return Err(crate::map::classify(&got));
                    }
                    break;
                }
            }
        }
        Ok(())
    }
}

/// The frames the reader settles itself. Anything else is for the stream.
fn read(shared: &Shared, frame: Value) -> Option<Value> {
    match frame["type"].as_str().unwrap_or_default() {
        "control_request" => {
            let request_id = frame["request_id"].as_str().unwrap_or_default();
            let request = &frame["request"];
            if request["subtype"] == "mcp_message" {
                shared.mcp(request_id, &request["message"]);
            } else {
                shared.control_answer(request_id, json!({}));
            }
            None
        }
        "rate_limit_event" => {
            if frame["rate_limit_info"]["isUsingOverage"] == Value::Bool(true) {
                shared.overage.store(true, Ordering::SeqCst);
            }
            None
        }
        "system" => {
            if let Some(version) = frame["claude_code_version"].as_str() {
                version.clone_into(&mut shared.version.lock().expect("version lock"));
            }
            None
        }
        "stream_event" | "result" | "control_response" | NOT_JSON => Some(frame),
        // A frame this route has no use for: a `claude` update may add one, and
        // what it needs still arrives on the frames above.
        other => {
            tracing::debug!(target: "orrery.ext.claude-code", frame = other, "ignored");
            None
        }
    }
}

/// The models `initialize` lists, with no model call. `default` is not a model
/// but a pointer to whichever one the login gets, so it is not offered.
///
/// # Errors
///
/// The process ended first, or it listed none.
pub async fn list_models(program: &Path, cwd: &Path) -> Result<Vec<ModelInfo>, ProviderError> {
    let mut live = Live::start(
        program,
        "sonnet",
        "",
        &json!({}),
        &[],
        &ToolMap::default(),
        cwd,
    )?;
    let id = "orrery-initialize";
    live.send(&json!({
        "type": "control_request",
        "request_id": id,
        "request": { "subtype": "initialize" },
    }));
    loop {
        let Some(frame) = live.next().await else {
            return Err(live.gone());
        };
        if frame["type"] == "control_response" && frame["response"]["request_id"] == id {
            let models = frame["response"]["response"]["models"]
                .as_array()
                .ok_or_else(|| live.unreadable("an `initialize` answer with no models"))?;
            return Ok(models.iter().filter_map(model_info).collect());
        }
    }
}

/// One `initialize` entry; only `value` was ever seen, so the rest is defensive.
fn model_info(entry: &Value) -> Option<ModelInfo> {
    let id = entry["value"].as_str().filter(|v| *v != "default")?;
    let label = ["displayName", "display_name", "label", "name"]
        .iter()
        .find_map(|k| entry[*k].as_str())
        .map(str::to_owned);
    Some(ModelInfo {
        id: id.to_owned(),
        label,
        context_window: None,
        max_output: None,
    })
}

/// A process between model calls.
struct Parked {
    serial: u64,
    key: u64,
    expect: Expect,
    live: Live,
}

static POOL: LazyLock<Mutex<Vec<Parked>>> = LazyLock::new(Mutex::default);
static SERIAL: AtomicU64 = AtomicU64::new(0);

/// Keys a process was seen drawing on usage credits under, so a request that
/// cannot reuse that process does not start a fresh one and keep spending.
static CREDITED: LazyLock<Mutex<std::collections::HashSet<u64>>> = LazyLock::new(Mutex::default);

/// Remember that `key`'s requests drew on usage credits.
pub fn mark_credits(key: u64) {
    CREDITED.lock().expect("credits lock").insert(key);
}

/// Whether a request under `key` already drew on usage credits: a process
/// still parked says so, or one before it did.
pub fn on_credits_for(key: u64) -> bool {
    CREDITED.lock().expect("credits lock").contains(&key)
        || POOL
            .lock()
            .expect("pool lock")
            .iter()
            .any(|p| p.key == key && p.live.on_credits())
}

/// The live process for which `messages` is the exact next step.
pub fn take(key: u64, messages: &[Message], map: &ToolMap) -> Option<(Live, Next)> {
    let mut pool = POOL.lock().expect("pool lock");
    // A process that died while parked is a replay, not a failure.
    pool.retain_mut(|p| p.live.running());
    let (index, next) = pool
        .iter()
        .enumerate()
        .filter(|(_, p)| p.key == key)
        .find_map(|(i, p)| p.expect.next(messages, map).map(|next| (i, next)))?;
    Some((pool.remove(index).live, next))
}

/// Keep `live` for its next step, closing the oldest beyond the cap and this
/// one after [`IDLE`].
pub fn park(key: u64, expect: Expect, live: Live) {
    let serial = SERIAL.fetch_add(1, Ordering::SeqCst);
    let mut pool = POOL.lock().expect("pool lock");
    pool.push(Parked {
        serial,
        key,
        expect,
        live,
    });
    while pool.len() > MAX_PARKED {
        pool.remove(0);
    }
    drop(pool);
    tokio::spawn(async move {
        tokio::time::sleep(IDLE).await;
        POOL.lock()
            .expect("pool lock")
            .retain(|p| p.serial != serial);
    });
}

/// The folders a `Live` keeps its system prompt and settings in.
const FILES_PREFIX: &str = "orrery-claude-code-";

/// A folder this old is one a process that ended left behind: the pool of
/// parked processes is a static, and a static is not dropped at exit.
const STALE_AFTER: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Remove the prompt folders under `temp` older than `after`. Best effort.
fn sweep(temp: &Path, after: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(temp) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= after);
        if old
            && entry
                .file_name()
                .to_string_lossy()
                .starts_with(FILES_PREFIX)
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod sweep_tests {
    #[test]
    fn leftover_prompt_folders_are_removed_and_nothing_else() {
        let temp = tempfile::tempdir().unwrap();
        let ours = temp.path().join(format!("{}abc", super::FILES_PREFIX));
        let theirs = temp.path().join("someone-elses");
        std::fs::create_dir_all(&ours).unwrap();
        std::fs::write(ours.join("system.md"), "secret prompt").unwrap();
        std::fs::create_dir_all(&theirs).unwrap();
        super::sweep(temp.path(), std::time::Duration::ZERO);
        assert!(!ours.exists());
        assert!(theirs.exists());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Once a key drew on credits, a request that cannot reuse its process is
    /// told so rather than starting a fresh one.
    #[test]
    fn a_key_that_drew_on_credits_is_remembered() {
        let key = 0x0c0f_fee0;
        assert!(!on_credits_for(key));
        mark_credits(key);
        assert!(on_credits_for(key));
        assert!(!on_credits_for(key + 1));
    }

    #[test]
    fn a_model_entry_reads_defensively_and_default_is_not_a_model() {
        let info = model_info(&json!({"value":"opus","displayName":"Opus"})).unwrap();
        assert_eq!(info.id, "opus");
        assert_eq!(info.label.as_deref(), Some("Opus"));
        assert_eq!(model_info(&json!({"value":"sonnet"})).unwrap().label, None);
        assert!(model_info(&json!({"value":"default"})).is_none());
        assert!(model_info(&json!({})).is_none());
    }
}

//! Language-server tools: hover, definitions, references, diagnostics and symbols over a managed LSP client.
//!
//! Read-only verbs as a first-party extension, loaded through
//! `orrery-host` like any third-party one: the ledger shows it, a deny rule
//! disables it, `orrery ext test` runs it.
//!
//! # What a model gets out of this that it cannot get from `grep`
//!
//! `references` finds the uses of *this* symbol, not the places that string
//! appears. That difference is the whole reason to pay for a language server:
//! renaming `new` across a codebase with `grep` is how a model breaks a build.
//!
//! # The seams
//!
//! - [`client::LspTransport`] is how a server is reached, and it is a trait
//!   because a test must not need `rust-analyzer` installed. `tests/tools.rs`
//!   drives a fake language server that lives in the test process.
//! - [`child::ChildTransport`] is the real one: a process, `Content-Length`
//!   framing, and a reader thread correlating responses by id.
//! - [`Servers`] decides which server serves which file. It is data, not code:
//!   `[extensions.lsp.servers.<file extension>]` in `config.toml` adds or
//!   replaces one without a new build ([`Servers::from_config`]).
//!
//! # Where the framing lives, and where it should live
//!
//! Plan 06 puts framing in `orrery-jsonrpc`. That crate is `publish = false`,
//! and `deps-check` rule 2 forbids an extension from depending on an
//! unpublished core crate, so [`framing`] is sixty lines here instead. When
//! `orrery-jsonrpc` publishes, delete this module and use its — nothing else in
//! the crate touches bytes.
//!
//! # Symbols
//!
//! `symbols` is one file's outline (`textDocument/documentSymbol`), flat.
//! `workspaceSymbols` is the server's own search (`workspace/symbol`), and is
//! refused with why when the server does not offer one: this crate keeps no
//! index of its own.
//!
//! Implementation plan: `harness/docs/plans/06-extension-host.md`

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod child;
pub mod client;
pub mod framing;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use orrery_ext_api::{BrokerError, CallCtx, HostError, NativeExtension, ReadRequest, ToolDef};
use orrery_proto::{Aspect, CancelReason, Outcome};
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::client::{LspClient, LspError, LspTransport};

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// The most bytes of a file this bundle will send to a server: over it, no
/// request is sent and the answer says so.
///
/// A language server wants the whole document, and a tool that read a
/// gigabyte-long generated file into a request would take the session with it.
/// Two megabytes, as the editor opens a larger file read only.
pub const MAX_DOC_BYTES: u64 = 2 << 20;

/// The config key a person sets to pick a file's server, for a file extension.
#[must_use]
pub fn config_key(ext: &str) -> String {
    format!("[extensions.lsp.servers.{ext}] command")
}

/// Which server serves which extension, and what to start it with.
///
/// Data rather than code: a profile adds a language by adding a row, and a
/// build that hard-coded the three the author happened to use would make every
/// other language a fork.
#[derive(Clone, Debug, Default)]
pub struct Servers(Vec<ServerSpec>);

/// One language server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerSpec {
    /// File extensions it serves, without the dot: `["rs"]`.
    pub extensions: Vec<String>,
    /// The LSP `languageId` to announce: `rust`.
    pub language_id: String,
    /// The program.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
}

impl Servers {
    /// No servers. Every tool then reports that nothing serves the file, which
    /// is the honest answer for a build nobody configured.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// The three this repository is written in. A starting point, not a
    /// closed set.
    #[must_use]
    pub fn common() -> Self {
        Self(vec![
            ServerSpec {
                extensions: vec!["rs".to_owned()],
                language_id: "rust".to_owned(),
                program: "rust-analyzer".to_owned(),
                args: Vec::new(),
            },
            ServerSpec {
                extensions: vec![
                    "ts".to_owned(),
                    "tsx".to_owned(),
                    "js".to_owned(),
                    "jsx".to_owned(),
                ],
                language_id: "typescript".to_owned(),
                program: "typescript-language-server".to_owned(),
                args: vec!["--stdio".to_owned()],
            },
            ServerSpec {
                extensions: vec!["py".to_owned()],
                language_id: "python".to_owned(),
                program: "pyright-langserver".to_owned(),
                args: vec!["--stdio".to_owned()],
            },
        ])
    }

    /// Add one.
    #[must_use]
    pub fn with(mut self, spec: ServerSpec) -> Self {
        self.0.push(spec);
        self
    }

    /// Which server serves this path, if any.
    #[must_use]
    pub fn for_path(&self, path: &Path) -> Option<&ServerSpec> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        self.0.iter().find(|s| s.extensions.contains(&ext))
    }

    /// The servers `[extensions.lsp.servers]` names, one table per file
    /// extension: `command` (required), `args`, and `language` (the LSP
    /// `languageId`, default the extension). A row without a `command` is
    /// skipped.
    ///
    /// ```toml
    /// [extensions.lsp.servers.go]
    /// command = "gopls"
    /// ```
    #[must_use]
    pub fn from_config(config: &Value) -> Self {
        let Some(rows) = config.get("servers").and_then(Value::as_object) else {
            return Self::none();
        };
        Self(
            rows.iter()
                .filter_map(|(ext, row)| {
                    let ext = ext.trim_start_matches('.').to_ascii_lowercase();
                    Some(ServerSpec {
                        program: row.get("command")?.as_str()?.to_owned(),
                        args: row
                            .get("args")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        language_id: row
                            .get("language")
                            .and_then(Value::as_str)
                            .map_or_else(|| ext.clone(), ToOwned::to_owned),
                        extensions: vec![ext],
                    })
                })
                .collect(),
        )
    }
}

/// How to install a server this crate knows by name, for the message a
/// person sees when it did not start.
fn install_hint(program: &str) -> Option<&'static str> {
    Some(match program {
        "rust-analyzer" => "`rustup component add rust-analyzer`",
        "typescript-language-server" => "`pnpm add -g typescript-language-server typescript`",
        "pyright-langserver" => "`pnpm add -g pyright`",
        _ => return None,
    })
}

/// How a server is started, so a test can start a fake one.
///
/// The bundle owns *when* a server is started and how long it is kept; a
/// `Launcher` owns *what* gets started. Splitting them is what lets
/// `tests/tools.rs` exercise the keeping without a process.
#[async_trait]
pub trait Launcher: Send + Sync {
    /// Start a server for this spec, rooted here.
    ///
    /// # Errors
    ///
    /// [`LspError::NotRunning`] when it will not start — the normal case for a
    /// language server that is simply not installed.
    async fn launch(
        &self,
        spec: &ServerSpec,
        root: &Path,
    ) -> Result<Arc<dyn LspTransport>, LspError>;
}

/// Starts real processes.
#[derive(Debug, Default, Clone, Copy)]
pub struct SpawnLauncher;

#[async_trait]
impl Launcher for SpawnLauncher {
    async fn launch(
        &self,
        spec: &ServerSpec,
        root: &Path,
    ) -> Result<Arc<dyn LspTransport>, LspError> {
        let transport = child::ChildTransport::spawn(&spec.program, &spec.args, Some(root))?;
        Ok(Arc::new(transport))
    }
}

/// What `[extensions.lsp]` holds now: read at each call, so a changed
/// config applies to the next file without a restart.
type ConfigFn = Box<dyn Fn() -> Value + Send + Sync>;

/// The language-server bundle.
pub struct LspTools {
    servers: Servers,
    config: ConfigFn,
    launcher: Arc<dyn Launcher>,
    /// One client per program, kept for the life of the bundle.
    ///
    /// Started per call, a language server would re-index the tree on every
    /// hover — which for a large repository is tens of seconds each time, and
    /// is the difference between this bundle being useful and being a way to
    /// burn a turn budget.
    clients: Mutex<HashMap<String, Arc<LspClient>>>,
}

impl std::fmt::Debug for LspTools {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LspTools")
            .field("running", &self.clients.lock().len())
            .finish_non_exhaustive()
    }
}

impl Default for LspTools {
    fn default() -> Self {
        Self::new()
    }
}

impl LspTools {
    /// The bundle, starting real servers for the common languages.
    #[must_use]
    pub fn new() -> Self {
        Self::with_launcher(Servers::common(), Arc::new(SpawnLauncher))
            .configured_by(orrery_ext_sdk::config)
    }

    /// The bundle over a server table and a launcher of the caller's choosing.
    #[must_use]
    pub fn with_launcher(servers: Servers, launcher: Arc<dyn Launcher>) -> Self {
        Self {
            servers,
            config: Box::new(|| Value::Null),
            launcher,
            clients: Mutex::new(HashMap::new()),
        }
    }

    /// Read `[extensions.lsp]` from `config` at each call; its `servers` come
    /// before the built-in ones.
    #[must_use]
    pub fn configured_by(mut self, config: impl Fn() -> Value + Send + Sync + 'static) -> Self {
        self.config = Box::new(config);
        self
    }

    /// Which server serves this file: the config's first, then the built-in
    /// ones; none says which key to set.
    fn spec_for(&self, path: &Path) -> Result<ServerSpec, LspError> {
        let configured = Servers::from_config(&(self.config)());
        if let Some(spec) = configured
            .for_path(path)
            .or_else(|| self.servers.for_path(path))
        {
            return Ok(spec.clone());
        }
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        Err(LspError::NoServer(
            match path.extension().and_then(|e| e.to_str()) {
                Some(ext) => {
                    let ext = ext.to_ascii_lowercase();
                    format!(
                        "no language server is configured for .{ext} files ({name}): set {} in config.toml to the server's program",
                        config_key(&ext)
                    )
                }
                None => {
                    format!("{name} has no file extension, so no language server is picked for it")
                }
            },
        ))
    }

    /// The client for this file, started if it is not running.
    async fn client_for(&self, spec: &ServerSpec, root: &Path) -> Result<Arc<LspClient>, LspError> {
        if let Some(client) = self.clients.lock().get(&spec.program).cloned() {
            return Ok(client);
        }
        let transport = self.launcher.launch(spec, root).await.map_err(|e| {
            let install = install_hint(&spec.program).map_or_else(String::new, |h| format!(" ({h})"));
            let ext = spec.extensions.first().map_or("<ext>", String::as_str);
            LspError::NoServer(format!(
                "{} did not start ({e}): install it{install} and put it on PATH, or set {} in config.toml to its full path",
                spec.program,
                config_key(ext)
            ))
        })?;
        let client = Arc::new(LspClient::new(transport, uri_of(root)));
        // Re-check under the lock: two concurrent calls for the same language
        // would otherwise leave one server running with nobody holding it.
        let client = {
            let mut held = self.clients.lock();
            held.entry(spec.program.clone()).or_insert(client).clone()
        };
        Ok(client)
    }

    /// A server that broke is let go, so the next call starts it again.
    fn forget(&self, program: &str, e: LspError) -> LspError {
        match e {
            LspError::NotRunning(why) | LspError::Transport(why) => {
                self.clients.lock().remove(program);
                LspError::NotRunning(format!(
                    "{program} stopped ({why}); it starts again on the next request"
                ))
            }
            other => other,
        }
    }

    /// `status`: which server serves the file and what it is doing. Starts
    /// nothing and sends nothing.
    async fn status(&self, path: &Path) -> Outcome {
        let spec = match self.spec_for(path) {
            Ok(spec) => spec,
            Err(e) => return failed(&e),
        };
        let client = self.clients.lock().get(&spec.program).cloned();
        let (state, progress) = match client {
            None => ("not started", None),
            Some(c) if !c.is_ready() => ("starting", None),
            Some(c) => match c.busy().await {
                Some(title) => ("indexing", Some(title)),
                None => ("ready", None),
            },
        };
        let mut value = json!({
            "server": spec.program,
            "language": spec.language_id,
            "state": state,
        });
        if let Some(title) = progress {
            value["progress"] = json!(title);
        }
        Outcome::Ok {
            surface: None,
            value: Some(value),
        }
    }

    /// Stop every server this bundle started.
    pub async fn shutdown(&self) {
        let clients: Vec<_> = self.clients.lock().drain().map(|(_, c)| c).collect();
        for client in clients {
            client.shutdown().await;
        }
    }
}

/// A `file://` URI for a path, with forward slashes and a drive letter that
/// does not start the path component on Windows.
#[must_use]
pub fn uri_of(path: &Path) -> String {
    let text = path.display().to_string().replace('\\', "/");
    if text.starts_with('/') {
        format!("file://{text}")
    } else {
        // `C:/x` becomes `file:///C:/x`, which is what every language server
        // and every editor on Windows agrees on.
        format!("file:///{text}")
    }
}

/// Where in the document: `line` and `character`, zero-based (a view's
/// `col` is taken for `character`).
fn position(input: &Value) -> Value {
    let at = |key| input.get(key).and_then(Value::as_u64);
    json!({
        "line": at("line").unwrap_or(0),
        "character": at("character").or_else(|| at("col")).unwrap_or(0),
    })
}

/// What the model is told when the server could not answer.
fn failed(e: &LspError) -> Outcome {
    let code = match e {
        LspError::NoServer(_) => "no_language_server",
        LspError::NotRunning(_) => "not_running",
        LspError::Refused { .. } => "refused",
        LspError::Transport(_) => "transport",
        LspError::TimedOut { .. } => "timeout",
    };
    Outcome::Failed {
        code: code.to_owned(),
        message: e.to_string(),
    }
}

#[async_trait]
impl NativeExtension for LspTools {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        let path = json!({ "type": "string", "description": "The file." });
        let root = json!({
            "type": "string",
            "description": "The project folder the server is started in (default the file's folder). Only the first call per server counts.",
        });
        let at_a_position = json!({
            "type": "object",
            "required": ["path"],
            "properties": {
                "path": path,
                "root": root,
                "line": {
                    "type": "integer",
                    "description": "Zero-based, as LSP counts.",
                    "minimum": 0,
                },
                "character": {
                    "type": "integer",
                    "description": "Zero-based, as LSP counts.",
                    "minimum": 0,
                },
            },
        });
        let a_file = json!({
            "type": "object",
            "required": ["path"],
            "properties": { "path": path, "root": root },
        });
        // `read` **and** `spawn`: without both in `requires`, a build with no
        // `spawn` grant would discover it at the first hover instead of saying
        // so in the ledger at load.
        let needs = [Aspect::Read, Aspect::Spawn];

        vec![
            ToolDef::new("hover")
                .described("What the language server knows about the symbol at a position.")
                .with_schema(at_a_position.clone())
                .requiring(needs),
            ToolDef::new("definition")
                .described("Where the symbol at a position is defined.")
                .with_schema(at_a_position.clone())
                .requiring(needs),
            ToolDef::new("references")
                .described(
                    "Every use of the symbol at a position. Finds uses of the \
                     symbol, not places the string appears.",
                )
                .with_schema(at_a_position)
                .requiring(needs),
            ToolDef::new("diagnostics")
                .described("Errors and warnings the language server has published for a file.")
                .with_schema(a_file.clone())
                .requiring(needs),
            ToolDef::new("symbols")
                .described("The symbols a file defines (functions, types, fields), each with its line.")
                .with_schema(a_file.clone())
                .requiring(needs),
            ToolDef::new("workspaceSymbols")
                .described(
                    "Symbols whose name matches a query anywhere in the project, from the \
                     language server serving `path`'s language.",
                )
                .with_schema(json!({
                    "type": "object",
                    "required": ["path", "query"],
                    "properties": {
                        "path": path,
                        "root": root,
                        "query": { "type": "string", "description": "Part of a name." },
                    },
                }))
                .requiring(needs),
            ToolDef::new("status")
                .described("Which language server serves a file, and whether it is starting, indexing or ready.")
                .with_schema(a_file)
                .requiring(needs),
        ]
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        let Some(path) = input.get("path").and_then(Value::as_str) else {
            return Ok(Outcome::Failed {
                code: "bad_request".to_owned(),
                message: format!("`{tool}` needs a `path`"),
            });
        };
        let path = PathBuf::from(path);
        if tool == "status" {
            return Ok(self.status(&path).await);
        }
        if !matches!(
            tool,
            "hover" | "definition" | "references" | "diagnostics" | "symbols" | "workspaceSymbols"
        ) {
            return Err(HostError::NoSuchTool {
                ext: ctx.ext.clone(),
                tool: tool.to_owned(),
            });
        }

        // The document itself comes through the broker: the server is told what
        // this call is allowed to read, and nothing else. Reading it with
        // `std::fs` would hand a language server a file the policy refuses.
        let chunk = match ctx
            .broker
            .read(ReadRequest::new(path.clone(), MAX_DOC_BYTES))
            .await
        {
            Ok(chunk) => chunk,
            Err(e @ (BrokerError::Denied { .. } | BrokerError::Cancelled { .. })) => {
                return Ok(e.into_outcome());
            }
            Err(e) => {
                return Ok(Outcome::Failed {
                    code: "io".to_owned(),
                    message: e.to_string(),
                });
            }
        };
        if ctx.is_cancelled() {
            return Ok(Outcome::Cancelled {
                reason: CancelReason::User,
            });
        }
        if chunk.total.map_or(!chunk.eof, |t| t > MAX_DOC_BYTES) {
            return Ok(Outcome::Failed {
                code: "too_large".to_owned(),
                message: format!(
                    "{} is over 2 MB: it is not sent to the language server",
                    path.display()
                ),
            });
        }
        let text = String::from_utf8_lossy(&chunk.bytes).into_owned();

        let spec = match self.spec_for(&path) {
            Ok(spec) => spec,
            Err(e) => return Ok(failed(&e)),
        };
        let root = input
            .get("root")
            .and_then(Value::as_str)
            .filter(|r| !r.is_empty())
            .map_or_else(
                || path.parent().unwrap_or(Path::new(".")).to_path_buf(),
                PathBuf::from,
            );
        let client = match self.client_for(&spec, &root).await {
            Ok(client) => client,
            Err(e) => return Ok(failed(&e)),
        };
        let uri = uri_of(&path);
        if let Err(e) = client.open(&uri, &spec.language_id, &text).await {
            return Ok(failed(&self.forget(&spec.program, e)));
        }

        let doc = json!({ "uri": uri });
        let at = json!({ "textDocument": doc, "position": position(&input) });
        let ask = |method: &'static str, params: Value| {
            let client = Arc::clone(&client);
            async move { client.request(method, params).await }
        };
        let refused = |capability: &str, what: &str| Outcome::Failed {
            code: "unsupported".to_owned(),
            message: format!(
                "{} does not offer {what} (`{capability}`): another server for .{} files may",
                spec.program,
                spec.extensions.first().map_or("", String::as_str)
            ),
        };

        let answer = match tool {
            "hover" => ask("textDocument/hover", at).await.map(|result| {
                let text = hover_text(&result);
                Outcome::Ok {
                    surface: Some(ctx.ui.markdown(text.clone(), true)),
                    value: Some(json!({ "contents": text })),
                }
            }),
            "definition" => ask("textDocument/definition", at)
                .await
                .map(|result| locations_outcome(ctx, &locations(&result))),
            "references" => {
                let mut params = at;
                if let Some(map) = params.as_object_mut() {
                    // Without this the server omits the declaration itself, and
                    // "every use" quietly means "every use but one".
                    map.insert("context".to_owned(), json!({ "includeDeclaration": true }));
                }
                ask("textDocument/references", params)
                    .await
                    .map(|result| locations_outcome(ctx, &locations(&result)))
            }
            "symbols" => {
                if !client.supports("documentSymbolProvider") {
                    return Ok(refused("documentSymbolProvider", "an outline of a file"));
                }
                ask(
                    "textDocument/documentSymbol",
                    json!({ "textDocument": doc }),
                )
                .await
                .map(|result| symbols_outcome(ctx, flat_symbols(&result)))
            }
            "workspaceSymbols" => {
                if !client.supports("workspaceSymbolProvider") {
                    return Ok(refused(
                        "workspaceSymbolProvider",
                        "a symbol search across the project",
                    ));
                }
                let query = input
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                ask("workspace/symbol", json!({ "query": query }))
                    .await
                    .map(|result| symbols_outcome(ctx, flat_symbols(&result)))
            }
            _ => {
                let items = client.diagnostics(&uri).await;
                let rows: Vec<Vec<String>> = items
                    .iter()
                    .map(|d| {
                        vec![
                            format!(
                                "{}:{}",
                                d["range"]["start"]["line"].as_u64().unwrap_or(0) + 1,
                                d["range"]["start"]["character"].as_u64().unwrap_or(0) + 1
                            ),
                            severity(d["severity"].as_u64()).to_owned(),
                            d["message"].as_str().unwrap_or_default().to_owned(),
                        ]
                    })
                    .collect();
                let surface = if rows.is_empty() {
                    ctx.ui.text("no diagnostics")
                } else {
                    ctx.ui.table(["at", "severity", "message"], rows)
                };
                Ok(Outcome::Ok {
                    surface: Some(surface),
                    value: Some(json!(items)),
                })
            }
        };
        Ok(answer.unwrap_or_else(|e| failed(&self.forget(&spec.program, e))))
    }

    async fn deactivate(&self) -> Result<(), HostError> {
        self.shutdown().await;
        Ok(())
    }
}

/// LSP severity numbers, which no model should be asked to remember.
fn severity(n: Option<u64>) -> &'static str {
    match n {
        Some(1) => "error",
        Some(2) => "warning",
        Some(3) => "information",
        Some(4) => "hint",
        _ => "unknown",
    }
}

/// `Hover.contents` in all three shapes the protocol has had.
fn hover_text(result: &Value) -> String {
    let contents = &result["contents"];
    if let Some(s) = contents.as_str() {
        return s.to_owned();
    }
    if let Some(s) = contents["value"].as_str() {
        return s.to_owned();
    }
    if let Some(items) = contents.as_array() {
        return items
            .iter()
            .filter_map(|i| {
                i.as_str()
                    .map(ToOwned::to_owned)
                    .or_else(|| i["value"].as_str().map(ToOwned::to_owned))
            })
            .collect::<Vec<_>>()
            .join("\n\n");
    }
    String::new()
}

/// One place in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// The document.
    pub uri: String,
    /// Zero-based, as LSP counts.
    pub line: u64,
    /// Zero-based, as LSP counts.
    pub character: u64,
}

/// `Location`, `Location[]` or `LocationLink[]` — the protocol allows all three
/// and servers disagree about which they send.
#[must_use]
pub fn locations(result: &Value) -> Vec<Location> {
    let one = |v: &Value| -> Option<Location> {
        // A `LocationLink` names the target differently from a `Location`.
        let uri = v["uri"]
            .as_str()
            .or_else(|| v["targetUri"].as_str())?
            .to_owned();
        let range = if v["range"].is_null() {
            &v["targetSelectionRange"]
        } else {
            &v["range"]
        };
        Some(Location {
            uri,
            line: range["start"]["line"].as_u64().unwrap_or(0),
            character: range["start"]["character"].as_u64().unwrap_or(0),
        })
    };
    match result {
        Value::Array(items) => items.iter().filter_map(one).collect(),
        Value::Null => Vec::new(),
        v => one(v).into_iter().collect(),
    }
}

/// The words for LSP's `SymbolKind` numbers.
fn kind_name(n: Option<u64>) -> &'static str {
    const KINDS: [&str; 26] = [
        "file",
        "module",
        "namespace",
        "package",
        "class",
        "method",
        "property",
        "field",
        "constructor",
        "enum",
        "interface",
        "function",
        "variable",
        "constant",
        "string",
        "number",
        "boolean",
        "array",
        "object",
        "key",
        "null",
        "enum member",
        "struct",
        "event",
        "operator",
        "type parameter",
    ];
    n.and_then(|n| usize::try_from(n).ok())
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| KINDS.get(i))
        .copied()
        .unwrap_or("symbol")
}

/// `DocumentSymbol[]` (a tree, flattened in order with each one's parent as
/// its `container`), `SymbolInformation[]` or `WorkspaceSymbol[]`, as one flat
/// list: `{ name, kind, line, character, container?, uri?, path? }`, the
/// position zero-based. A symbol of another document carries its `uri` and
/// `path`.
#[must_use]
pub fn flat_symbols(result: &Value) -> Vec<Value> {
    fn walk(items: &[Value], container: Option<&str>, out: &mut Vec<Value>) {
        for s in items {
            let Some(name) = s["name"].as_str() else {
                continue;
            };
            let location = &s["location"];
            let range = if !s["selectionRange"].is_null() {
                &s["selectionRange"]
            } else if !s["range"].is_null() {
                &s["range"]
            } else {
                &location["range"]
            };
            let mut row = json!({
                "name": name,
                "kind": kind_name(s["kind"].as_u64()),
                "line": range["start"]["line"].as_u64().unwrap_or(0),
                "character": range["start"]["character"].as_u64().unwrap_or(0),
            });
            if let Some(c) = s["containerName"]
                .as_str()
                .or(container)
                .filter(|c| !c.is_empty())
            {
                row["container"] = json!(c);
            }
            if let Some(uri) = location["uri"].as_str() {
                row["uri"] = json!(uri);
                row["path"] = json!(path_of(uri));
            }
            out.push(row);
            if let Some(children) = s["children"].as_array() {
                walk(children, Some(name), out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(items) = result.as_array() {
        walk(items, None, &mut out);
    }
    out
}

fn symbols_outcome(ctx: &CallCtx, found: Vec<Value>) -> Outcome {
    let surface = if found.is_empty() {
        ctx.ui.text("no symbols")
    } else {
        ctx.ui.table(
            ["line", "kind", "name"],
            found.iter().map(|s| {
                vec![
                    (s["line"].as_u64().unwrap_or(0) + 1).to_string(),
                    s["kind"].as_str().unwrap_or_default().to_owned(),
                    s["name"].as_str().unwrap_or_default().to_owned(),
                ]
            }),
        )
    };
    Outcome::Ok {
        surface: Some(surface),
        value: Some(json!(found)),
    }
}

/// The path a `file://` URI names, as the machine writes it: percent escapes
/// decoded, and `file:///C:/x` (or `c%3A`) as `C:\x`. Not a `file` URI: as it is.
#[must_use]
pub fn path_of(uri: &str) -> String {
    let Some(rest) = uri.strip_prefix("file://") else {
        return uri.to_owned();
    };
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && let (Some(Some(h)), Some(Some(l))) = (
                bytes.get(i + 1).map(|b| hex(*b)),
                bytes.get(i + 2).map(|b| hex(*b)),
            )
        {
            out.push(u8::try_from(h * 16 + l).unwrap_or(b'?'));
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8_lossy(&out).into_owned();
    let b = text.as_bytes();
    // `/C:/x`: a Windows drive, written the way that machine writes it.
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        let mut drive = text[1..].replace('/', "\\");
        drive[..1].make_ascii_uppercase();
        return drive;
    }
    text
}

fn locations_outcome(ctx: &CallCtx, found: &[Location]) -> Outcome {
    let surface = if found.is_empty() {
        ctx.ui.text("nothing found")
    } else {
        ctx.ui.table(
            ["uri", "line", "character"],
            found.iter().map(|l| {
                vec![
                    l.uri.clone(),
                    // One-based for a person, zero-based in `value` for the
                    // model: an editor counts from one and LSP counts from
                    // zero, and quietly picking one is how an off-by-one ships.
                    (l.line + 1).to_string(),
                    (l.character + 1).to_string(),
                ]
            }),
        )
    };
    Outcome::Ok {
        surface: Some(surface),
        value: Some(json!(
            found
                .iter()
                .map(|l| json!({
                    "uri": l.uri,
                    "path": path_of(&l.uri),
                    "line": l.line,
                    "character": l.character,
                }))
                .collect::<Vec<_>>()
        )),
    }
}

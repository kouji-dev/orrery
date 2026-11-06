//! The hooks of plan 40 (decisions 0078, 0080-0082, 0084) as RPC calls: each
//! W2.1 handler trait answered by the guest over its supervisor, with `at` set.
//!
//! Every call has a deadline from [`ExtLimits`]. What a missing answer means
//! is the hook's: a gate, or a rewrite at a point that may deny, **denies**
//! naming the extension (decision 0081 §5); a rewrite-only interceptor is
//! skipped; a driver gives no input; everything else falls back to core's
//! default. Each says so in the log.

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use orrery_ext_api::context::{ContextEdit, ContextView, EntryId};
use orrery_ext_api::hooks::{
    CompactorHandler, ContextBuilderHandler, ContextSectionHandler, InterceptorHandler,
    McpConnectorHandler, MemoryHandler, ToolSelectorHandler,
};
use orrery_ext_api::intercept::{InterceptMode, PHASES, ToolBefore, WirePhase};
use orrery_ext_api::offer::DriverHandler;
use orrery_ext_api::wire::{CallAt, ToolSelection, VerdictWire};
use orrery_proto::{ExtId, Outcome, ToolDescriptor};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use super::{Door, HOOK_DEADLINE};
use crate::protocol;
use crate::workflow::GuestCalls;

/// How long a compaction may take: it is a model call (decision 0080 §5).
// shortcut: one constant, not a key; make it `limits.compactMs` if a real
// compactor needs more.
pub const COMPACT_DEADLINE: Duration = Duration::from_secs(120);
/// How long one MCP call through a connector may take.
// shortcut: the connector trait carries no budget; pass the tool's ceiling
// through `McpConnectorHandler::call` when a server needs longer.
pub const MCP_CALL_DEADLINE: Duration = Duration::from_secs(120);

/// The `[limits]` keys a process extension runs under (decision 0077), as
/// numbers: the harness fills it from `orrery_config::limits::Limits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtLimits {
    /// `limits.interceptorMs.<phase>`: one interceptor's answer.
    pub interceptor_ms: BTreeMap<String, u64>,
    /// `limits.phaseMs.<phase>`: all of a phase's interceptors together. The
    /// harness's stage enforces it: [`ExtLimits::phase_deadline`].
    pub phase_ms: BTreeMap<String, u64>,
    /// `limits.interceptorsPerPhase`: interceptors from processes on one phase.
    pub interceptors_per_phase: usize,
    /// `limits.inFlight`: requests one extension has in flight.
    pub in_flight: usize,
    /// `limits.holdMs`: how long a timer's hold may keep a run alive.
    pub hold_ms: u64,
}

/// One point's single deadline, as decision 0077 sets it.
fn default_ms(phase: &str) -> u64 {
    match phase {
        "tool.before" | "provider.before" => 1000,
        _ => 2000,
    }
}

impl Default for ExtLimits {
    fn default() -> Self {
        let interceptor_ms: BTreeMap<String, u64> = PHASES
            .iter()
            .map(|p| ((*p).to_owned(), default_ms(p)))
            .collect();
        Self {
            phase_ms: interceptor_ms
                .iter()
                .map(|(p, ms)| (p.clone(), 3 * ms))
                .collect(),
            interceptor_ms,
            interceptors_per_phase: 8,
            in_flight: 16,
            hold_ms: 600_000,
        }
    }
}

impl ExtLimits {
    /// One interceptor's deadline at `phase`.
    #[must_use]
    pub fn interceptor_deadline(&self, phase: &str) -> Duration {
        Duration::from_millis(
            self.interceptor_ms
                .get(phase)
                .copied()
                .unwrap_or_else(|| default_ms(phase)),
        )
    }

    /// Every interceptor at `phase` together: what the harness's remote stage
    /// waits at most, the chain and the gates included.
    #[must_use]
    pub fn phase_deadline(&self, phase: &str) -> Duration {
        Duration::from_millis(
            self.phase_ms
                .get(phase)
                .copied()
                .unwrap_or_else(|| 3 * default_ms(phase)),
        )
    }
}

/// Why a hook got no usable answer, for the log and a denial.
fn ask_failed(e: impl std::fmt::Display) -> String {
    format!("could not answer ({e})")
}

/// Ask `method` of the guest behind `door`, parsing the reply as `R`.
async fn ask<R: DeserializeOwned>(
    door: &Door,
    method: &str,
    params: impl Serialize,
    within: Duration,
) -> Result<R, String> {
    let params =
        serde_json::to_value(params).map_err(|e| format!("its request would not encode ({e})"))?;
    match tokio::time::timeout(within, door.call(method, params, &CancellationToken::new())).await {
        Err(_) => Err(format!("did not answer within {}ms", within.as_millis())),
        Ok(Err(e)) => Err(ask_failed(e)),
        Ok(Ok(v)) => {
            serde_json::from_value(v).map_err(|e| format!("answered with something unusable ({e})"))
        }
    }
}

/// Log a hook that fell back to core's default.
fn fell_back(ext: &ExtId, kind: &str, name: &str, why: &str, instead: &str) {
    tracing::warn!(target: "orrery.host.rpc", ext = %ext, kind, hook = name, why, "an extension's hook did not decide; {instead}");
}

/// A guest's interceptor at one point, asked as `interceptor/run`.
pub struct RpcInterceptor {
    door: Door,
    ext: ExtId,
    name: String,
    phase: &'static str,
    mode: InterceptMode,
}

impl RpcInterceptor {
    /// Interceptor `name` of `ext` at `phase`, behind `door`.
    #[must_use]
    pub fn new(
        door: Door,
        ext: ExtId,
        name: &str,
        phase: &'static str,
        mode: InterceptMode,
    ) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
            phase,
            mode,
        }
    }

    /// Whether no answer is a denial: a gate, or a rewrite where a deny is possible.
    fn fails_closed(&self) -> bool {
        self.mode == InterceptMode::Gate || self.phase == ToolBefore::NAME
    }
}

#[async_trait]
impl InterceptorHandler for RpcInterceptor {
    async fn run(&self, at: &CallAt, payload: Value) -> VerdictWire {
        let params = protocol::InterceptorRunParams {
            name: self.name.clone(),
            phase: self.phase.to_owned(),
            at: at.clone(),
            payload,
        };
        let within = self.door.limits().interceptor_deadline(self.phase);
        let why = match ask::<protocol::InterceptorRunReply>(
            &self.door,
            protocol::INTERCEPTOR_RUN,
            params,
            within,
        )
        .await
        {
            Ok(reply) => return reply.verdict,
            Err(why) => why,
        };
        if self.fails_closed() {
            return VerdictWire::Deny {
                reason: format!(
                    "`{}`'s interceptor `{}` at `{}` {why}, so the call is refused (it fails closed); \
                     raise `limits.interceptorMs.{}` if it needs longer",
                    self.ext, self.name, self.phase, self.phase
                ),
            };
        }
        fell_back(&self.ext, "interceptor", &self.name, &why, "it is skipped");
        VerdictWire::Continue
    }
}

/// A guest's driver, asked as `driver/afterTask`. No answer in time is no input.
pub struct RpcDriver {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcDriver {
    /// Driver `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
        }
    }
}

#[async_trait]
impl DriverHandler for RpcDriver {
    async fn after_task(&self, last: &str, tasks: u32) -> Option<String> {
        let Some(at) = self.door.at("main") else {
            fell_back(
                &self.ext,
                "driver",
                &self.name,
                "no session to say where it runs",
                "the run ends",
            );
            return None;
        };
        self.after_task_at(&at, last, tasks).await
    }

    async fn after_task_at(&self, at: &CallAt, last: &str, tasks: u32) -> Option<String> {
        let params = protocol::DriverAfterTaskParams::new(&self.name, at.clone(), last, tasks);
        match ask::<protocol::DriverAfterTaskReply>(
            &self.door,
            protocol::DRIVER_AFTER_TASK,
            params,
            HOOK_DEADLINE,
        )
        .await
        {
            Ok(reply) => reply.next.map(|input| input.text),
            Err(why) => {
                fell_back(
                    &self.ext,
                    "driver",
                    &self.name,
                    &why,
                    "no input: the run ends",
                );
                None
            }
        }
    }
}

/// A guest's context builder, asked as `context/build` once per pass. No
/// answer is no edits.
pub struct RpcContextBuilder {
    door: Door,
    ext: ExtId,
    name: String,
    top: bool,
    every_turn: bool,
    top_only: bool,
}

impl RpcContextBuilder {
    /// Builder `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
            top: false,
            every_turn: false,
            top_only: false,
        }
    }

    /// What its offer said of the top.
    #[must_use]
    pub fn with_top(mut self, top: bool, every_turn: bool, top_only: bool) -> Self {
        self.top = top;
        self.every_turn = every_turn;
        self.top_only = top_only;
        self
    }
}

#[async_trait]
impl ContextBuilderHandler for RpcContextBuilder {
    fn builds(&self) -> bool {
        !self.top_only
    }

    fn answers_top(&self) -> bool {
        self.top
    }

    fn every_turn(&self) -> bool {
        self.every_turn
    }

    async fn top(
        &self,
        at: &CallAt,
        ask: protocol::ContextTopParams,
    ) -> Option<Vec<protocol::TopSection>> {
        let params = protocol::ContextTopParams {
            name: self.name.clone(),
            at: at.clone(),
            ..ask
        };
        let within = self.door.limits().interceptor_deadline("context.top");
        match ask_top(&self.door, params, within).await {
            Ok(reply) => reply.sections,
            Err(why) => {
                fell_back(&self.ext, "context", &self.name, &why, "the last top stays");
                None
            }
        }
    }

    async fn build(&self, at: &CallAt, view: ContextView) -> Vec<ContextEdit> {
        let params = protocol::ContextBuildParams {
            name: self.name.clone(),
            at: at.clone(),
            view,
        };
        let within = self.door.limits().interceptor_deadline("context.build");
        match ask::<protocol::ContextBuildReply>(
            &self.door,
            protocol::CONTEXT_BUILD,
            params,
            within,
        )
        .await
        {
            Ok(reply) => reply.edits,
            Err(why) => {
                fell_back(
                    &self.ext,
                    "context",
                    &self.name,
                    &why,
                    "the pass is sent unedited",
                );
                Vec::new()
            }
        }
    }
}

async fn ask_top(
    door: &Door,
    params: protocol::ContextTopParams,
    within: std::time::Duration,
) -> Result<protocol::ContextTopReply, String> {
    ask::<protocol::ContextTopReply>(door, protocol::CONTEXT_TOP, params, within).await
}

/// A guest's context section that is code, asked as `context/section`. No
/// answer is no text this pass.
pub struct RpcSection {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcSection {
    /// Section `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
        }
    }
}

#[async_trait]
impl ContextSectionHandler for RpcSection {
    async fn render(&self, at: &CallAt) -> Option<String> {
        let params = protocol::ContextSectionParams {
            name: self.name.clone(),
            at: at.clone(),
        };
        let within = self.door.limits().interceptor_deadline("context.build");
        match ask::<protocol::ContextSectionReply>(
            &self.door,
            protocol::CONTEXT_SECTION,
            params,
            within,
        )
        .await
        {
            Ok(reply) => reply.text,
            Err(why) => {
                fell_back(
                    &self.ext,
                    "section",
                    &self.name,
                    &why,
                    "the section is left out this pass",
                );
                None
            }
        }
    }
}

/// A guest's memory, asked as `memory/*`. A failed save, search or forget is
/// the tool's error; a failed recall recalls nothing.
pub struct RpcMemory {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcMemory {
    /// Memory `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
        }
    }

    fn named(&self, why: String) -> String {
        format!("`{}`'s memory `{}` {why}", self.ext, self.name)
    }
}

#[async_trait]
impl MemoryHandler for RpcMemory {
    async fn save(&self, at: &CallAt, text: &str, scope: &str) -> Result<String, String> {
        let params = protocol::MemorySaveParams {
            name: self.name.clone(),
            at: at.clone(),
            text: text.to_owned(),
            scope: scope.to_owned(),
        };
        ask::<protocol::MemorySaveReply>(&self.door, protocol::MEMORY_SAVE, params, HOOK_DEADLINE)
            .await
            .map(|r| r.id)
            .map_err(|why| self.named(why))
    }

    async fn search(
        &self,
        at: &CallAt,
        query: &str,
        scope: Option<&str>,
    ) -> Result<Vec<Value>, String> {
        let params = protocol::MemorySearchParams {
            name: self.name.clone(),
            at: at.clone(),
            query: query.to_owned(),
            scope: scope.map(str::to_owned),
        };
        ask::<protocol::MemoryEntriesReply>(
            &self.door,
            protocol::MEMORY_SEARCH,
            params,
            HOOK_DEADLINE,
        )
        .await
        .map(|r| r.entries)
        .map_err(|why| self.named(why))
    }

    async fn forget(&self, at: &CallAt, id: &str) -> Result<(), String> {
        let params = protocol::MemoryForgetParams {
            name: self.name.clone(),
            at: at.clone(),
            id: id.to_owned(),
        };
        ask::<Value>(&self.door, protocol::MEMORY_FORGET, params, HOOK_DEADLINE)
            .await
            .map(drop)
            .map_err(|why| self.named(why))
    }

    async fn recall(&self, at: &CallAt, query: &str) -> Result<Vec<Value>, String> {
        let params = protocol::MemorySearchParams {
            name: self.name.clone(),
            at: at.clone(),
            query: query.to_owned(),
            scope: None,
        };
        let within = self.door.limits().interceptor_deadline("memory.recall");
        match ask::<protocol::MemoryEntriesReply>(
            &self.door,
            protocol::MEMORY_RECALL,
            params,
            within,
        )
        .await
        {
            Ok(r) => Ok(r.entries),
            Err(why) => {
                fell_back(&self.ext, "memory", &self.name, &why, "nothing is recalled");
                Ok(Vec::new())
            }
        }
    }
}

/// A guest's compactor, asked as `compactor/compact`. A failure is an error
/// the kernel falls back from (it leaves the oldest turns out, as with none).
pub struct RpcCompactor {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcCompactor {
    /// Compactor `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
        }
    }
}

#[async_trait]
impl CompactorHandler for RpcCompactor {
    async fn compact(
        &self,
        at: &CallAt,
        plan: Value,
        upto: Option<EntryId>,
        focus: Option<String>,
        instructions: Option<String>,
    ) -> Result<Value, String> {
        let params = protocol::CompactorCompactParams {
            name: self.name.clone(),
            at: at.clone(),
            plan,
            upto,
            focus,
            instructions,
        };
        ask::<protocol::CompactorCompactReply>(
            &self.door,
            protocol::COMPACTOR_COMPACT,
            params,
            COMPACT_DEADLINE,
        )
        .await
        .map(|r| r.compacted)
        .map_err(|why| {
            fell_back(
                &self.ext,
                "compactor",
                &self.name,
                &why,
                "the kernel falls back",
            );
            format!("`{}`'s compactor `{}` {why}", self.ext, self.name)
        })
    }
}

/// A guest's tool selector, asked as `tools/select` once per turn. No answer
/// declares the whole visible set, as with none.
pub struct RpcSelector {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcSelector {
    /// Selector `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
        }
    }
}

#[async_trait]
impl ToolSelectorHandler for RpcSelector {
    async fn select(&self, at: &CallAt, visible: &[ToolDescriptor]) -> ToolSelection {
        let params = protocol::ToolsSelectParams {
            name: self.name.clone(),
            at: at.clone(),
            visible: visible.to_vec(),
        };
        match ask::<ToolSelection>(&self.door, protocol::TOOLS_SELECT, params, HOOK_DEADLINE).await
        {
            Ok(selection) => selection,
            Err(why) => {
                fell_back(
                    &self.ext,
                    "selector",
                    &self.name,
                    &why,
                    "every visible tool is declared",
                );
                ToolSelection::new(visible.iter().map(|t| t.name.clone()).collect(), Vec::new())
            }
        }
    }
}

/// A guest's MCP connector, asked as `mcp/*`.
pub struct RpcConnector {
    door: Door,
    ext: ExtId,
    name: String,
}

impl RpcConnector {
    /// Connector `name` of `ext`, behind `door`.
    #[must_use]
    pub fn new(door: Door, ext: ExtId, name: &str) -> Self {
        Self {
            door,
            ext,
            name: name.to_owned(),
        }
    }

    fn named(&self, why: String) -> String {
        format!("`{}`'s MCP connector `{}` {why}", self.ext, self.name)
    }

    fn link(&self, link: &str) -> protocol::McpLinkParams {
        protocol::McpLinkParams {
            name: self.name.clone(),
            link: link.to_owned(),
        }
    }
}

#[async_trait]
impl McpConnectorHandler for RpcConnector {
    async fn connect(&self, server: &Value) -> Result<String, String> {
        let params = protocol::McpConnectParams {
            name: self.name.clone(),
            server: server.clone(),
        };
        ask::<protocol::McpLinkReply>(&self.door, protocol::MCP_CONNECT, params, HOOK_DEADLINE)
            .await
            .map(|r| r.link)
            .map_err(|why| self.named(why))
    }

    async fn tools(&self, link: &str) -> Result<Vec<ToolDescriptor>, String> {
        ask::<protocol::McpToolsReply>(
            &self.door,
            protocol::MCP_TOOLS,
            self.link(link),
            HOOK_DEADLINE,
        )
        .await
        .map(|r| r.tools)
        .map_err(|why| self.named(why))
    }

    async fn call(&self, link: &str, tool: &str, input: Value, at: &CallAt) -> Outcome {
        let params = protocol::McpCallParams {
            name: self.name.clone(),
            link: link.to_owned(),
            tool: tool.to_owned(),
            input,
            at: at.clone(),
        };
        match ask::<protocol::CallReply>(&self.door, protocol::MCP_CALL, params, MCP_CALL_DEADLINE)
            .await
        {
            Ok(reply) => reply.outcome,
            Err(why) => Outcome::Failed {
                code: "mcp.connector".into(),
                message: self.named(why),
            },
        }
    }

    async fn prompts(&self, link: &str) -> Result<Vec<Value>, String> {
        ask::<protocol::McpPromptsReply>(
            &self.door,
            protocol::MCP_PROMPTS,
            self.link(link),
            HOOK_DEADLINE,
        )
        .await
        .map(|r| r.prompts)
        .map_err(|why| self.named(why))
    }

    async fn resources(&self, link: &str) -> Result<Vec<Value>, String> {
        ask::<protocol::McpResourcesReply>(
            &self.door,
            protocol::MCP_RESOURCES,
            self.link(link),
            HOOK_DEADLINE,
        )
        .await
        .map(|r| r.resources)
        .map_err(|why| self.named(why))
    }

    async fn disconnect(&self, link: &str) {
        if let Err(why) = ask::<Value>(
            &self.door,
            protocol::MCP_DISCONNECT,
            self.link(link),
            HOOK_DEADLINE,
        )
        .await
        {
            fell_back(
                &self.ext,
                "connector",
                &self.name,
                &why,
                "the link is dropped anyway",
            );
        }
    }
}

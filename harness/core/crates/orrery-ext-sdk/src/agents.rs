//! `ctx.agents_handle()` in a process extension: core's agent tree, each
//! method an `agents/*` request to the host, answered by its `BrokerBridge`
//! through the same core path a native extension takes (decision 0014 §6,
//! invariant 13).

use std::future::Future;

use async_trait::async_trait;
use orrery_ext_api::offer::{AgentsFacade, PersonAsker, SpawnRequest};
use orrery_ext_api::wire;
use orrery_jsonrpc::{Peer, RpcError};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

tokio::task_local! {
    /// The cancel token of the tool call this task runs: an `agents/*`
    /// request made during it stops when the call does.
    static CALL: CancellationToken;
}

/// Run `f` as the tool call `cancel` belongs to.
pub(crate) async fn scoped<F: Future>(cancel: CancellationToken, f: F) -> F::Output {
    CALL.scope(cancel, f).await
}

/// The current call's token; a fresh one outside a call (`register`, say).
pub(crate) fn current() -> CancellationToken {
    CALL.try_with(Clone::clone).unwrap_or_default()
}

/// The host's refusal, in the words it gave.
pub(crate) fn words(error: RpcError) -> String {
    match error {
        RpcError::Rpc { message, .. } => message,
        RpcError::Cancelled => "cancelled".to_owned(),
        other => other.to_string(),
    }
}

/// Wait for `fut` from one of the facade's sync methods. The facade is sync
/// where core's tree is; over the wire that is a blocking round trip, which
/// needs a worker free to drive the connection.
fn block<T>(fut: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    let handle = tokio::runtime::Handle::try_current()
        .map_err(|_| "the agent tree is reached from the extension's runtime only".to_owned())?;
    if handle.runtime_flavor() != tokio::runtime::RuntimeFlavor::MultiThread {
        return Err(
            "the agent tree needs a multi-thread runtime: serve with orrery_ext_sdk::serve"
                .to_owned(),
        );
    }
    tokio::task::block_in_place(|| handle.block_on(fut))
}

/// Core's agent tree, asked over the wire. The host knows which extension
/// asks, so every spawn is recorded as this one's whatever `spawn_as` says.
#[derive(Clone, Debug)]
pub struct RpcAgents {
    peer: Peer,
    ext: String,
}

impl RpcAgents {
    /// The tree behind `peer`, for extension `ext`.
    #[must_use]
    pub fn new(peer: Peer, ext: impl Into<String>) -> Self {
        Self {
            peer,
            ext: ext.into(),
        }
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        method: &str,
        params: Value,
        cancel: CancellationToken,
    ) -> Result<T, String> {
        let answer = self
            .peer
            .call(method, params, &cancel)
            .await
            .map_err(words)?;
        serde_json::from_value(answer)
            .map_err(|e| format!("the host answered `{method}` with something unusable: {e}"))
    }

    fn agent(id: &str) -> Value {
        json!(wire::AgentParams {
            id: id.to_owned(),
            text: None,
            thread: false
        })
    }
}

#[async_trait]
impl AgentsFacade for RpcAgents {
    async fn spawn(&self, parent: &str, request: SpawnRequest) -> Result<String, String> {
        let params = json!(wire::AgentSpawnParams::new(parent, request));
        let reply: wire::AgentSpawnReply = self.ask(wire::AGENTS_SPAWN, params, current()).await?;
        Ok(reply.id)
    }

    fn list(&self) -> Vec<orrery_proto::AgentInfo> {
        block(self.ask(wire::AGENTS_LIST, json!({}), current())).unwrap_or_else(|e| {
            eprintln!("orrery-ext-sdk: {}: agents/list: {e}", self.ext);
            Vec::new()
        })
    }

    fn limit_exceeded(&self, key: &str, asked: u64, limit: u64) {
        let params = wire::AgentLimitParams {
            key: key.to_owned(),
            asked,
            limit,
        };
        self.peer.notify(wire::AGENTS_LIMIT, json!(params));
    }

    async fn join(&self, id: &str) -> Result<String, String> {
        let reply: wire::AgentJoinReply = self
            .ask(wire::AGENTS_JOIN, Self::agent(id), current())
            .await?;
        Ok(reply.report)
    }

    fn owner(&self, id: &str) -> Option<String> {
        let mine: Vec<orrery_proto::AgentInfo> =
            block(self.ask(wire::AGENTS_CHILDREN, json!({}), current())).ok()?;
        mine.iter().any(|a| a.id == id).then(|| self.ext.clone())
    }

    async fn inspect(&self, id: &str, thread: bool) -> Result<Value, String> {
        let params = json!(wire::AgentParams {
            id: id.to_owned(),
            text: None,
            thread
        });
        self.ask(wire::AGENTS_INSPECT, params, current()).await
    }

    fn message(&self, _from: &str, id: &str, text: &str) -> Result<Value, String> {
        let params = json!(wire::AgentParams {
            id: id.to_owned(),
            text: Some(text.to_owned()),
            thread: false
        });
        block(self.ask(wire::AGENTS_MESSAGE, params, current()))
    }

    fn stop(&self, _by: &str, id: &str) -> Result<(), String> {
        block(self.ask::<Value>(wire::AGENTS_STOP, Self::agent(id), current())).map(|_| ())
    }
}

/// `ctx.ask_person` in a process extension: a `person/ask` request, put up by
/// the host's session as a native extension's question is. Cancelled with
/// the call.
#[async_trait]
impl PersonAsker for RpcAgents {
    async fn ask(&self, question: &str, choices: &[String]) -> Result<String, String> {
        let params = json!(wire::PersonAskParams {
            question: question.to_owned(),
            choices: choices.to_vec(),
            kind: None
        });
        self.ask(wire::PERSON_ASK, params, current()).await
    }
}

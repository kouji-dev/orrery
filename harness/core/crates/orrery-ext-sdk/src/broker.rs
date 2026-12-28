//! `ctx.broker` in a process extension: each method a `broker/*` request to
//! the host, answered by its `BrokerBridge`.

use async_trait::async_trait;
use orrery_ext_api::wire;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use orrery_ext_api::{
    BrokerError, BrokerFacade, BrokerResult, CredUse, FetchStream, ListEntry, ListRequest, Listing,
    NetRequest, NetResponse, ReadChunk, ReadRequest, SpawnOutput, SpawnRequest, WriteRequest,
};
use orrery_jsonrpc::{Peer, RpcError};
use orrery_proto::CancelReason;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

/// The code the host's bridge answers a denial with.
const DENIED: i64 = -32001;

/// A broker that asks the host. One per tool call: its requests carry that
/// call's cancel token, so stopping the call stops them.
#[derive(Clone, Debug)]
pub struct RpcBroker {
    peer: Peer,
    cancel: CancellationToken,
    /// The `tool/call` its requests are made for, named in each.
    call: Option<String>,
    /// The `provider/stream` its requests are made for, named in each.
    stream: Option<u64>,
}

impl RpcBroker {
    /// A broker over `peer`, its requests cancelled by `cancel`.
    #[must_use]
    pub fn new(peer: Peer, cancel: CancellationToken) -> Self {
        Self {
            peer,
            cancel,
            call: None,
            stream: None,
        }
    }

    /// Name `provider/stream` `stream` in every request
    /// ([`wire::PROVIDER_STREAM_FIELD`]), so the host signs with the
    /// configured instance that stream serves.
    #[must_use]
    pub fn in_provider_stream(mut self, stream: u64) -> Self {
        self.stream = Some(stream);
        self
    }

    /// Name `call` in every request ([`wire::CALL_FIELD`]), so the host answers
    /// with that call's own broker: its consent prompts and its cancel.
    #[must_use]
    pub fn in_call(mut self, call: String) -> Self {
        self.call = Some(call);
        self
    }

    async fn ask<T: DeserializeOwned>(&self, method: &str, mut params: Value) -> BrokerResult<T> {
        if let Value::Object(fields) = &mut params {
            if let Some(call) = &self.call {
                fields.insert(wire::CALL_FIELD.to_owned(), Value::String(call.clone()));
            }
            if let Some(stream) = self.stream {
                fields.insert(wire::PROVIDER_STREAM_FIELD.to_owned(), Value::from(stream));
            }
        }
        let answer = self
            .peer
            .call(method, params, &self.cancel)
            .await
            .map_err(from_rpc)?;
        serde_json::from_value(answer).map_err(|e| BrokerError::Io {
            message: format!("the host answered `{method}` with something unusable: {e}"),
        })
    }
}

/// The bridge's `to_rpc`, backwards: a denial stays a denial.
fn from_rpc(error: RpcError) -> BrokerError {
    match error {
        RpcError::Rpc {
            code: DENIED,
            message,
            data,
        } => match data
            .as_ref()
            .and_then(|d| d.get("rule"))
            .and_then(Value::as_str)
            .and_then(|r| r.parse().ok())
        {
            Some(rule) => BrokerError::Denied {
                rule,
                reason: message,
            },
            None => BrokerError::denied(message),
        },
        RpcError::Cancelled => BrokerError::Cancelled {
            reason: CancelReason::User,
        },
        other => BrokerError::Io {
            message: other.to_string(),
        },
    }
}

/// The wire carries text. Bytes that are not UTF-8 are refused rather than
/// mangled on their way to disk.
fn text(bytes: Vec<u8>, what: &str) -> BrokerResult<String> {
    String::from_utf8(bytes).map_err(|_| BrokerError::Io {
        message: format!("{what} is not UTF-8, and the process broker carries text only"),
    })
}

/// The `broker/fetchStream` bodies this process is reading, by the stream id
/// it picked: where `net/chunk` and `net/end` from the host go.
type Bodies = Mutex<HashMap<u64, mpsc::UnboundedSender<BrokerResult<Vec<u8>>>>>;
static BODIES: LazyLock<Bodies> = LazyLock::new(Bodies::default);
static NEXT_STREAM: AtomicU64 = AtomicU64::new(1);

/// Hand a host notification to the body it belongs to. `true` when it was a
/// `net/chunk` or `net/end`; the guest's handler calls this first.
pub fn net_notification(method: &str, params: &Value) -> bool {
    match method {
        wire::NET_CHUNK => {
            if let Ok(p) = serde_json::from_value::<wire::NetChunkParams>(params.clone()) {
                let bytes = wire::ReadReply::decode_b64(&p.bytes).map_err(|e| BrokerError::Io {
                    message: format!("the host sent a chunk that is not base64: {e}"),
                });
                if let Some(tx) = BODIES.lock().expect("bodies lock").get(&p.stream) {
                    let _ = tx.send(bytes);
                }
            }
            true
        }
        wire::NET_END => {
            if let Ok(p) = serde_json::from_value::<wire::NetEndParams>(params.clone()) {
                // Removing the sender ends the body once what is queued is read.
                if let Some(tx) = BODIES.lock().expect("bodies lock").remove(&p.stream) {
                    if let Some(message) = p.error {
                        let _ = tx.send(Err(BrokerError::Io { message }));
                    }
                }
            }
            true
        }
        _ => false,
    }
}

/// A body being read. Dropped before its end, it tells the host to stop.
struct Reading {
    peer: Peer,
    stream: u64,
}

impl Drop for Reading {
    fn drop(&mut self) {
        // Still listed means `net/end` has not come: the host is still sending.
        if BODIES
            .lock()
            .expect("bodies lock")
            .remove(&self.stream)
            .is_some()
        {
            let id = orrery_jsonrpc::Id::Text(wire::net_stream_id(self.stream));
            self.peer.notify(
                orrery_jsonrpc::cancel::METHOD,
                orrery_jsonrpc::cancel::params(&id),
            );
        }
    }
}

#[derive(serde::Deserialize)]
struct FetchReply {
    status: u16,
    #[serde(default)]
    headers: Vec<(String, String)>,
    #[serde(default)]
    body: String,
}

#[async_trait]
impl BrokerFacade for RpcBroker {
    async fn read(&self, req: ReadRequest) -> BrokerResult<ReadChunk> {
        let params = wire::ReadParams {
            path: req.path.display().to_string(),
            offset: req.offset,
            limit: req.limit,
        };
        let reply: wire::ReadReply = self.ask(wire::BROKER_READ, json!(params)).await?;
        let bytes = reply.bytes().map_err(|e| BrokerError::Io {
            message: e.to_string(),
        })?;
        Ok(ReadChunk {
            bytes,
            eof: reply.eof,
            total: reply.total,
        })
    }

    async fn list(&self, req: ListRequest) -> BrokerResult<Listing> {
        let params = wire::ListParams {
            path: req.path.display().to_string(),
            recursive: req.recursive,
            limit: req.limit,
        };
        let reply: wire::ListReply = self.ask(wire::BROKER_LIST, json!(params)).await?;
        Ok(Listing {
            entries: reply
                .entries
                .into_iter()
                .map(|e| ListEntry {
                    path: e.path.into(),
                    is_dir: e.is_dir,
                    size: e.size,
                })
                .collect(),
            truncated: reply.truncated,
        })
    }

    async fn write(&self, req: WriteRequest) -> BrokerResult<()> {
        let params = wire::WriteParams {
            path: req.path.display().to_string(),
            text: text(req.contents, "the contents")?,
            atomic: req.atomic,
        };
        let _: Value = self.ask(wire::BROKER_WRITE, json!(params)).await?;
        Ok(())
    }

    async fn check(
        &self,
        action: orrery_ext_api::CheckAction,
    ) -> BrokerResult<orrery_ext_api::CheckVerdict> {
        let reply: wire::CheckReply = self
            .ask(wire::BROKER_CHECK, json!(wire::CheckParams::of(&action)))
            .await?;
        Ok(reply.verdict())
    }

    async fn spawn(&self, req: SpawnRequest) -> BrokerResult<SpawnOutput> {
        let params = wire::SpawnParams {
            program: req.program,
            args: req.args,
            cwd: req.cwd.map(|c| c.display().to_string()),
            timeout_ms: req.timeout_ms,
            output_bytes: req.output_bytes,
            shell_line: req.shell_line,
            own: req.own,
            both_ends: req.both_ends,
        };
        let reply: wire::SpawnReply = self.ask(wire::BROKER_SPAWN, json!(params)).await?;
        Ok(SpawnOutput {
            status: reply.status,
            stdout: reply.stdout.into_bytes(),
            stderr: reply.stderr.into_bytes(),
            truncated: reply.truncated,
            timed_out: reply.timed_out,
        })
    }

    async fn fetch(&self, req: NetRequest) -> BrokerResult<NetResponse> {
        let body = req.body.map(|b| text(b, "the request body")).transpose()?;
        let params = json!({
            "method": req.method,
            "url": req.url,
            "headers": req.headers,
            "body": body,
        });
        let reply: FetchReply = self.ask(wire::BROKER_FETCH, params).await?;
        Ok(NetResponse {
            status: reply.status,
            headers: reply.headers,
            body: reply.body.into_bytes(),
        })
    }

    async fn fetch_stream(
        &self,
        req: NetRequest,
        cred: Option<CredUse>,
    ) -> BrokerResult<FetchStream> {
        let stream = NEXT_STREAM.fetch_add(1, Ordering::SeqCst);
        // Listening before asking: a chunk that overtakes the answer waits.
        let (tx, rx) = mpsc::unbounded_channel();
        BODIES.lock().expect("bodies lock").insert(stream, tx);
        let reading = Reading {
            peer: self.peer.clone(),
            stream,
        };
        let params = wire::FetchStreamParams {
            stream,
            request: wire::FetchRequestWire {
                method: req.method,
                url: req.url,
                headers: req.headers,
                body_b64: req.body.as_deref().map(wire::encode_b64),
            },
            cred,
        };
        // Refused or failed: dropping `reading` stops listening.
        let reply: wire::FetchStreamReply =
            self.ask(wire::BROKER_FETCH_STREAM, json!(params)).await?;
        let body = futures_util::stream::unfold((rx, reading), |(mut rx, reading)| async move {
            rx.recv().await.map(|chunk| (chunk, (rx, reading)))
        });
        Ok(FetchStream {
            status: reply.status,
            headers: reply.headers,
            body: Box::pin(body),
        })
    }

    async fn credential(&self, name: &str) -> BrokerResult<String> {
        let params = wire::CredentialParams {
            name: name.to_owned(),
        };
        let reply: wire::CredentialReply = self.ask(wire::BROKER_CREDENTIAL, json!(params)).await?;
        Ok(reply.value)
    }

    async fn has_credential(&self, name: &str) -> BrokerResult<bool> {
        let params = wire::CredentialParams {
            name: name.to_owned(),
        };
        let reply: wire::HasCredentialReply =
            self.ask(wire::BROKER_HAS_CREDENTIAL, json!(params)).await?;
        Ok(reply.has)
    }
}

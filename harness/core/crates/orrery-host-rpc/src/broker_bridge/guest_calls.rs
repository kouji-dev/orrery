//! A guest asking the host for its services (plan 40 W3.1): `session/*`,
//! `model/*`, `run/*`, `timer/*`, `tools/*`, `ui/*` and `person/ask` with a
//! kind. Each goes to the facade the harness wired on the registry, as the
//! calling extension (decisions 0074, 0075, 0078, 0079, 0082, 0083), so a
//! process extension gets exactly what [`ExtCtx`](orrery_ext_api::offer::ExtCtx)
//! gives a native one.

use std::sync::Arc;

use orrery_ext_api::offer::ExtRegistry;
use orrery_jsonrpc::RpcError;
use orrery_proto::Aspect;
use serde_json::Value;

use super::{BrokerBridge, bad_params};
use crate::protocol;

/// The methods answered here.
pub(super) const METHODS: &[&str] = &[
    protocol::SESSION_INFO,
    protocol::SESSION_READ,
    protocol::SESSION_APPEND,
    protocol::MODEL_COMPLETE,
    protocol::MODEL_LIST,
    protocol::RUN_SEND,
    protocol::RUN_STATUS,
    protocol::TIMER_SET,
    protocol::TIMER_CANCEL,
    protocol::TOOLS_HIDE,
    protocol::TOOLS_SHOW,
    protocol::UI_NOTIFY,
    protocol::UI_STATUS,
    protocol::UI_SHOW,
    protocol::UI_HIDE,
    protocol::UI_A2UI,
];

/// The code a missing grant travels under, as a broker denial's does.
const DENIED: i64 = -32001;

/// Whether this call is a grader's: `judge/complete`, or `session/read`
/// naming a grading. Outside grading `session/read` reads this session.
pub(super) fn is_grading(method: &str, params: &Value) -> bool {
    method == protocol::JUDGE_COMPLETE
        || (method == protocol::SESSION_READ && params.get("grade").is_some_and(|g| !g.is_null()))
}

/// A facade's refusal or failure. Nothing wired is the host's gap, in words
/// naming the setter.
fn failed(e: String) -> RpcError {
    if e.contains("is not wired here") {
        RpcError::internal(e)
    } else {
        RpcError::invalid_params(e)
    }
}

fn reply(value: impl serde::Serialize) -> Result<Value, RpcError> {
    serde_json::to_value(value).map_err(|e| RpcError::internal(e.to_string()))
}

impl BrokerBridge {
    fn registry(&self) -> Result<&Arc<ExtRegistry>, RpcError> {
        self.offers.as_ref().ok_or_else(|| {
            RpcError::internal("this host has no extension registry: no host services are wired")
        })
    }

    /// `method` needs `aspect` in the manifest's `[requires]`; the person
    /// granted it at install. The policy's rules are the facade's to check.
    fn require(&self, method: &str, aspect: Aspect) -> Result<(), RpcError> {
        let name = orrery_ext_api::broker::aspect_name(aspect);
        let asked = self
            .manifest
            .as_ref()
            .is_some_and(|m| m.capabilities().iter().any(|c| c.aspect == aspect));
        if asked {
            return Ok(());
        }
        let message = match &self.manifest {
            Some(_) => format!(
                "`{ext}` may not call `{method}`: it holds no `{name}` grant. Add `\"{name}\" = true` under \
                 `[requires]` in its orrery.toml and reinstall, so the person can grant it",
                ext = self.ext
            ),
            None => format!(
                "`{ext}` has no manifest on this host, so it holds no `{name}` grant and may not call `{method}`",
                ext = self.ext
            ),
        };
        Err(RpcError::Rpc {
            code: DENIED,
            message,
            data: Some(serde_json::json!({ "denied": true, "aspect": name })),
        })
    }

    /// One of [`METHODS`], through the registry's facades.
    pub(super) async fn guest_call(&self, method: &str, params: Value) -> Result<Value, RpcError> {
        let offers = self.registry()?;
        let ext = self.ext.as_str();
        match method {
            protocol::SESSION_INFO => reply(
                offers
                    .session_facade()
                    .map_err(failed)?
                    .info(ext)
                    .await
                    .map_err(failed)?,
            ),
            protocol::SESSION_READ => {
                self.require(method, Aspect::SessionRead)?;
                let p: protocol::SessionReadParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                reply(
                    offers
                        .session_facade()
                        .map_err(failed)?
                        .read(ext, p)
                        .await
                        .map_err(failed)?,
                )
            }
            protocol::SESSION_APPEND => {
                self.require(method, Aspect::SessionWrite)?;
                let p: protocol::SessionAppendParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let entry = offers
                    .session_facade()
                    .map_err(failed)?
                    .append(ext, p)
                    .await
                    .map_err(failed)?;
                Ok(serde_json::json!({ "entry": entry }))
            }
            protocol::MODEL_COMPLETE => self.complete(offers, params).await,
            protocol::MODEL_LIST => {
                let models = offers
                    .model_facade()
                    .map_err(failed)?
                    .list(ext)
                    .await
                    .map_err(failed)?;
                reply(protocol::ModelListReply { models })
            }
            protocol::RUN_SEND => {
                let p: protocol::RunSendParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                // Its own spawned agents are its to message (decision 0032 §2); main needs the grant.
                if p.to.as_deref().is_none_or(|to| to == "main") {
                    self.require(method, Aspect::RunSend)?;
                }
                reply(
                    offers
                        .run_facade()
                        .map_err(failed)?
                        .send(ext, p)
                        .await
                        .map_err(failed)?,
                )
            }
            protocol::RUN_STATUS => reply(
                offers
                    .run_facade()
                    .map_err(failed)?
                    .status(ext)
                    .await
                    .map_err(failed)?,
            ),
            protocol::TIMER_SET => {
                let p: protocol::TimerSetParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let timer = offers
                    .timer_facade()
                    .map_err(failed)?
                    .set(ext, p)
                    .await
                    .map_err(failed)?;
                reply(protocol::TimerSetReply { timer })
            }
            protocol::TIMER_CANCEL => {
                let p: protocol::TimerCancelParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let cancelled = offers
                    .timer_facade()
                    .map_err(failed)?
                    .cancel(ext, p.timer)
                    .await
                    .map_err(failed)?;
                Ok(serde_json::json!({ "cancelled": cancelled }))
            }
            protocol::TOOLS_HIDE | protocol::TOOLS_SHOW => {
                let p: protocol::ToolsParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                let tools = offers.tools_facade().map_err(failed)?;
                let visible = if method == protocol::TOOLS_HIDE {
                    tools.hide(ext, p.tools).await
                } else {
                    tools.show(ext, p.tools).await
                }
                .map_err(failed)?;
                reply(protocol::ToolsVisibleReply { visible })
            }
            protocol::UI_NOTIFY => {
                let p: protocol::UiNotifyParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                offers
                    .ui_facade()
                    .map_err(failed)?
                    .notify(ext, p)
                    .await
                    .map_err(failed)?;
                Ok(serde_json::json!({}))
            }
            protocol::UI_STATUS => {
                let p: protocol::UiStatusParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                offers
                    .ui_facade()
                    .map_err(failed)?
                    .status(ext, p)
                    .await
                    .map_err(failed)?;
                Ok(serde_json::json!({}))
            }
            protocol::UI_SHOW => {
                if let Some(why) = protocol::UiShowParams::removed_key(&params) {
                    return Err(RpcError::invalid_params(why));
                }
                // A button that sends a prompt is `run/send` by another door (decision 0124 §7).
                if orrery_proto::mods::names_event(&params, "prompt.send") {
                    self.require(method, Aspect::RunSend)?;
                }
                let p: protocol::UiShowParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                offers
                    .ui_facade()
                    .map_err(failed)?
                    .show(ext, p)
                    .await
                    .map_err(failed)?;
                Ok(serde_json::json!({}))
            }
            protocol::UI_HIDE => {
                let p: protocol::UiHideParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                offers
                    .ui_facade()
                    .map_err(failed)?
                    .hide(ext, p)
                    .await
                    .map_err(failed)?;
                Ok(serde_json::json!({}))
            }
            protocol::UI_A2UI => {
                if orrery_proto::mods::names_event(&params, "prompt.send") {
                    self.require(method, Aspect::RunSend)?;
                }
                let p: protocol::UiA2uiParams =
                    serde_json::from_value(params).map_err(bad_params)?;
                offers
                    .ui_facade()
                    .map_err(failed)?
                    .a2ui(ext, p)
                    .await
                    .map_err(failed)?;
                Ok(serde_json::json!({}))
            }
            other => Err(RpcError::method_not_found(other)),
        }
    }

    /// `model/complete`. With `stream`, each event goes down as a
    /// `model/event` as it arrives and the reply carries none. A `$/cancel`
    /// drops the future, and the provider's call with it. `at` (decision
    /// 0074) rides in the params.
    async fn complete(&self, offers: &Arc<ExtRegistry>, params: Value) -> Result<Value, RpcError> {
        self.require(protocol::MODEL_COMPLETE, Aspect::Model)?;
        let mut p: protocol::ModelCallParams =
            serde_json::from_value(params).map_err(bad_params)?;
        let at = p.at.take();
        let facade = offers.model_facade().map_err(failed)?;
        let peer = self.peer.lock().clone();
        let answer = match (p.stream, peer) {
            (Some(stream), Some(peer)) => {
                let chunk = move |event| {
                    if let Ok(params) =
                        serde_json::to_value(protocol::ModelEventParams { stream, event })
                    {
                        peer.notify(protocol::MODEL_EVENT, params);
                    }
                };
                facade
                    .complete_streaming(self.ext.as_str(), at.as_ref(), p, &chunk)
                    .await
            }
            _ => facade.complete(self.ext.as_str(), at.as_ref(), p).await,
        }
        .map_err(failed)?;
        reply(answer)
    }

    /// `person/ask`, its `kind` passed whole to the session's asker
    /// (decision 0083 §1). `many` and `form` answer JSON.
    pub(super) async fn person_ask(&self, params: Value) -> Result<Value, RpcError> {
        let Some(offers) = &self.offers else {
            return Err(RpcError::internal("this host has no person to ask"));
        };
        let p: protocol::PersonAskParams = serde_json::from_value(params).map_err(bad_params)?;
        let json = matches!(
            p.kind,
            Some(protocol::AskKind::Choose { many: true, .. } | protocol::AskKind::Form { .. })
        );
        let answer = offers
            .ask_person_kind(&p)
            .await
            .map_err(RpcError::invalid_params)?;
        if !json {
            return Ok(Value::String(answer));
        }
        serde_json::from_str(&answer).map_err(|e| {
            RpcError::internal(format!(
                "the asker answered `{answer}`, which is not JSON: {e}"
            ))
        })
    }
}

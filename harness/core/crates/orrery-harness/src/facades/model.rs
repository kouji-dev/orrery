//! `model/complete` and `model/list` (decision 0075): the host resolves the
//! model, signs and sends the request, charges, audits and records it.

use std::sync::Arc;

use futures_util::StreamExt;
use orrery_ext_api::facades::ModelFacade;
use orrery_ext_api::wire::{CallAt, Fallback, ModelCallParams, ModelCallReply, ModelRef};
use orrery_proto::{ContentBlock, Message, Outcome, Usage, Via};
use orrery_provider::{ModelEvent, ModelRequest};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use super::{HostFacades, ext_id};
use crate::segments::Segment;

/// Where each event goes as it arrives, when the caller streams.
type Chunk<'a> = Option<&'a (dyn Fn(ModelEvent) + Send + Sync)>;

#[async_trait::async_trait]
impl ModelFacade for HostFacades {
    async fn complete(
        &self,
        ext: &str,
        at: Option<&CallAt>,
        params: ModelCallParams,
    ) -> Result<ModelCallReply, String> {
        self.call(ext, at, params, None).await
    }

    async fn complete_streaming(
        &self,
        ext: &str,
        at: Option<&CallAt>,
        params: ModelCallParams,
        chunk: &(dyn Fn(ModelEvent) + Send + Sync),
    ) -> Result<ModelCallReply, String> {
        self.call(ext, at, params, Some(chunk)).await
    }

    async fn list(&self, ext: &str) -> Result<Vec<String>, String> {
        let mut models = vec![self.session_model()];
        models.extend(
            self.deps
                .named_models
                .get(ext)
                .into_iter()
                .flatten()
                .cloned(),
        );
        models.extend(self.deps.role_models.values().cloned());
        if let Some(own) = self.config_of(ext).get("model").and_then(|m| m.as_str()) {
            models.push(own.to_owned());
        }
        let mut seen = std::collections::BTreeSet::new();
        models.retain(|m| seen.insert(m.clone()));
        Ok(models)
    }
}

impl HostFacades {
    /// One `model/complete`, its events handed to `chunk` as they arrive when
    /// there is one (and then left out of the reply).
    async fn call(
        &self,
        ext: &str,
        at: Option<&CallAt>,
        params: ModelCallParams,
        chunk: Chunk<'_>,
    ) -> Result<ModelCallReply, String> {
        let at = at.cloned().or_else(|| params.at.clone());
        let at = at.as_ref();
        let id = ext_id(ext)?;
        self.count_call(ext, at)?;
        self.check_spend(ext)?;
        let caller = self.caller_model(at);
        let (asked, mut fell_back) = match self.resolve(ext, at, &params.model) {
            Ok(model) => (model, None),
            Err(why) if params.fallback == Fallback::Fail => return Err(why),
            Err(why) => (caller.clone(), Some(why)),
        };
        let system = params.system.clone();
        let effort = params.effort.as_deref();
        let max = params
            .max_output_tokens
            .unwrap_or_else(|| self.deps.kernel.output_limit(&asked));
        let segment = Segment::open(
            &self.ports,
            &id,
            Via::Model,
            at.and_then(|a| a.call),
            at.and_then(|a| a.turn),
            json!({ "system": system, "messages": params.messages, "asked": asked }),
            &last_text(&params.messages),
        );
        let mut answered = asked.clone();
        let mut result = self
            .stream(&asked, system.clone(), &params.messages, max, effort, chunk)
            .await;
        // The model asked for failed: the caller's answers instead, unless it asked to fail.
        if let Err(why) = &result
            && params.fallback == Fallback::Caller
            && asked != caller
        {
            fell_back = Some(format!("`{asked}` failed: {why}"));
            answered = caller.clone();
            // shortcut: a stream that failed part-way has already sent its
            // events; the caller's follow them on the same stream.
            result = self
                .stream(&caller, system, &params.messages, max, effort, chunk)
                .await;
        }
        let (events, usage) = match result {
            Ok(done) => done,
            Err(why) => {
                segment.close(
                    &self.ports,
                    &self.deps.recorder,
                    Outcome::Failed {
                        code: "model".into(),
                        message: why.clone(),
                    },
                    json!(null),
                    Usage::default(),
                );
                return Err(why);
            }
        };
        let usage = self.charge(ext, &answered, usage);
        self.deps
            .audit
            .append(orrery_audit::AuditEvent::ModelRequest {
                model: answered.clone(),
                input_tokens: usage.input_tokens,
                output_tokens: usage.output_tokens,
                micro_usd: usage.micro_usd,
            });
        segment.close(
            &self.ports,
            &self.deps.recorder,
            Outcome::ok(),
            json!({ "text": text_of(&events), "model": answered, "fellBack": fell_back }),
            usage,
        );
        // Streamed: the caller has every event already.
        let events = if chunk.is_some() { Vec::new() } else { events };
        let mut reply = ModelCallReply::new(answered, events, usage);
        reply.fell_back = fell_back;
        Ok(reply)
    }

    /// `limits.modelCalls` per extension per turn (decision 0077). A call
    /// outside any turn is not counted.
    fn count_call(&self, ext: &str, at: Option<&CallAt>) -> Result<(), String> {
        let Some(turn) = at.and_then(|a| a.turn) else {
            return Ok(());
        };
        let cap = self.deps.limits.model_calls;
        let mut calls = self.calls.lock();
        let entry = calls.entry(ext.to_owned()).or_insert((turn, 0));
        if entry.0 != turn {
            *entry = (turn, 0);
        }
        if entry.1 >= cap {
            return Err(format!(
                "`{ext}` has made {cap} model calls in this turn, the most `limits.modelCalls` allows; \
                 raise it in config.toml under `[limits]`"
            ));
        }
        entry.1 += 1;
        Ok(())
    }

    /// With no run paying, `extensions.<id>.maxUsd` caps it, when set.
    fn check_spend(&self, ext: &str) -> Result<(), String> {
        let Some(max) = self.deps.max_usd.get(ext) else {
            return Ok(());
        };
        let spent = self.spent.lock().get(ext).copied().unwrap_or(0);
        if spent >= *max {
            return Err(format!(
                "`{ext}` has spent ${:.4} on model calls no run paid for, its `extensions.{ext}.maxUsd`; \
                 raise it in config.toml under `[extensions.{ext}]`",
                spent as f64 / 1e6
            ));
        }
        Ok(())
    }

    /// Price `usage`, then charge it to the turn whose tool call led here, or
    /// else to the extension.
    fn charge(&self, ext: &str, model: &str, mut usage: Usage) -> Usage {
        let bare = self.bare(model);
        if usage.micro_usd.is_none() {
            usage.micro_usd = self.deps.kernel.prices().micro_usd(&bare, &usage);
        }
        // shortcut: only an in-process call inside a tool call reaches its run's
        // budget (a task-local); a process extension's call is charged to the
        // extension. Upgrade when `CallAt` carries the run.
        if !orrery_kernel::charge_call(&usage) {
            *self.spent.lock().entry(ext.to_owned()).or_default() += usage.micro_usd.unwrap_or(0);
        }
        usage
    }

    /// The model of the agent whose turn or call led here.
    fn caller_model(&self, at: Option<&CallAt>) -> String {
        let agent = at.map(|a| a.agent.as_str()).unwrap_or(orrery_agents::MAIN);
        if agent == orrery_agents::MAIN {
            return self.session_model();
        }
        let own = self
            .deps
            .agents
            .log()
            .into_iter()
            .rev()
            .find_map(|event| match event {
                orrery_agents::AgentEvent::Spawned { info, model, .. } if info.id == agent => {
                    Some(model)
                }
                _ => None,
            });
        own.flatten().unwrap_or_else(|| self.session_model())
    }

    /// The model a reference names, or why it cannot be called.
    fn resolve(&self, ext: &str, at: Option<&CallAt>, model: &ModelRef) -> Result<String, String> {
        match model {
            ModelRef::Session => Ok(self.session_model()),
            ModelRef::Config(key) => self
                .config_of(ext)
                .get(key)
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .ok_or_else(|| {
                    format!("`extensions.{ext}.{key}` is not set; set it in config.toml")
                }),
            ModelRef::Role(role) => {
                let word = orrery_router::roles::role_word(*role);
                self.deps.role_models.get(word).cloned().ok_or_else(|| {
                    format!("role `{word}` is bound to no model; bind it under `[roles]`")
                })
            }
            ModelRef::Named(name) => {
                if self
                    .deps
                    .named_models
                    .get(ext)
                    .is_some_and(|m| m.iter().any(|n| n == name))
                {
                    Ok(name.clone())
                } else {
                    Err(format!(
                        "`{ext}` may not name `{name}`: its orrery.toml does not ask for it under `[requires] model`"
                    ))
                }
            }
            _ => Ok(self.caller_model(at)),
        }
    }

    /// `model` in the provider's own vocabulary: `provider:` stripped when
    /// it names the provider in use.
    fn bare(&self, model: &str) -> String {
        let prefix = format!("{}:", self.deps.provider.id());
        model.strip_prefix(&prefix).unwrap_or(model).to_owned()
    }

    /// One completion, its events collected and its usage summed.
    async fn stream(
        &self,
        model: &str,
        system: Option<String>,
        messages: &[Message],
        max: u64,
        effort: Option<&str>,
        chunk: Chunk<'_>,
    ) -> Result<(Vec<ModelEvent>, Usage), String> {
        let mut request = ModelRequest::new(
            self.bare(model),
            Arc::from(messages.to_vec().into_boxed_slice()),
            max,
        );
        request.system = system.map(Arc::from);
        request.effort = effort.map(str::to_owned);
        let stop = CancellationToken::new();
        // Dropped mid-call (a `$/cancel`), the provider's request stops too.
        let _stop = stop.clone().drop_guard();
        let mut stream = self.deps.provider.stream(request, stop);
        let (mut events, mut usage) = (Vec::new(), Usage::default());
        while let Some(event) = stream.next().await {
            let event = event.map_err(|e| e.to_string())?;
            if let ModelEvent::Usage { usage: u } = &event {
                usage += *u;
            }
            if let Some(chunk) = chunk {
                chunk(event.clone());
            }
            events.push(event);
        }
        Ok((events, usage))
    }
}

/// What a model said, its text deltas joined.
fn text_of(events: &[ModelEvent]) -> String {
    events
        .iter()
        .filter_map(|e| match e {
            ModelEvent::TextDelta { text } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// The last message's text: what a segment is labelled with.
fn last_text(messages: &[Message]) -> String {
    messages
        .last()
        .map(|m| {
            m.content
                .iter()
                .filter_map(|b| match b {
                    ContentBlock::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default()
}

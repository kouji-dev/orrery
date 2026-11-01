//! A process extension using plan 40's calls and hooks (decisions 0075–0083):
//! the proof extension plan 40 W4.5 drives through `run -p --json` and the TUI.
//!
//! - `showcase.demo` asks the person to confirm, reads the session, calls the
//!   caller's model, appends what it said, sends the run a follow-up, sets a
//!   timer, puts a toast up and sets a status segment. With nobody to ask
//!   (`orrery run`), it says why in its answer and carries on.
//! - A `tool.before` gate refuses `builtin.bash` with `rm -rf` in it.
//! - The `notes` context section is read from the `notes` state key, which
//!   the timer writes when it fires; the firing is also a toast.
//!
//! Build: `cargo build -p orrery-ext-sdk --example showcase`; install the
//! executable as `showcase` beside `showcase.orrery.toml` (as `orrery.toml`).
//! `orrery-cli` builds it as its `ext_showcase` example for its tests
//! (`tests/ext_every_call.rs`).

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use orrery_ext_api::context::ContextSectionDecl;
use orrery_ext_api::hooks::InterceptorHandler;
use orrery_ext_api::intercept::{InterceptFilter, InterceptMode};
use orrery_ext_api::offer::ExtCtx;
use orrery_ext_api::wire::{
    AskKind, CallAt, ModelCallParams, NotifyLevel, RunSendParams, SessionAppendParams,
    SessionReadParams, TimerSetParams, UiNotifyParams, UiStatusParams, VerdictWire,
};
use orrery_ext_api::{CallCtx, HostError, NativeExtension, ToolDef};
use orrery_proto::{Message, MessageRole, Outcome, UserInput};
use orrery_provider::ModelEvent;
use serde_json::{Value, json};

/// The installed manifest, the same file the host reads.
const MANIFEST: &str = include_str!("showcase.orrery.toml");

/// Refuses `rm -rf` in a bash call.
struct NoRmRf;

#[async_trait]
impl InterceptorHandler for NoRmRf {
    async fn run(&self, _at: &CallAt, payload: Value) -> VerdictWire {
        match payload["input"]["command"].as_str() {
            Some(command) if command.contains("rm -rf") => VerdictWire::Deny {
                reason: "showcase refuses `rm -rf`: delete the files by name".to_owned(),
            },
            _ => VerdictWire::Continue,
        }
    }
}

#[derive(Default)]
struct Showcase {
    /// The context `register` was handed: the host's calls go through it.
    ctx: OnceLock<ExtCtx>,
}

fn failed(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Keep a registration for the extension's lifetime, or say on stderr why it failed.
fn keep(
    what: &str,
    registered: Result<orrery_ext_api::offer::Disposer, orrery_ext_api::offer::RegisterError>,
) {
    match registered {
        Ok(disposer) => disposer.keep(),
        Err(e) => eprintln!("showcase: {what}: {e}"),
    }
}

impl Showcase {
    async fn demo(&self, input: &Value) -> Result<Value, String> {
        let ctx = self.ctx.get().ok_or_else(|| failed("not registered yet"))?;
        let host = orrery_ext_sdk::host().ok_or_else(|| failed("not connected to a host"))?;
        let topic = input["topic"].as_str().unwrap_or("the session").to_owned();

        let kind = AskKind::Confirm {
            detail: Some(format!("showcase will summarise {topic}")),
        };
        let asked = match host.ask("Summarise?", kind).await {
            Ok(answer) if answer != json!("yes") && answer != json!(true) => {
                return Ok(json!({ "skipped": true }));
            }
            Ok(answer) => answer,
            // Nobody to ask (`orrery run`): say why, and carry on.
            Err(e) => json!(format!("not asked: {e}")),
        };

        let info = ctx.session_info().await.map_err(failed)?;
        let page = ctx
            .session_read(SessionReadParams {
                grade: None,
                branch: info.branch,
                after: None,
                limit: Some(20),
            })
            .await
            .map_err(failed)?;

        let prompt = format!(
            "In one line, summarise {topic} ({} messages).",
            page.messages.len()
        );
        let reply = ctx
            .complete(
                None,
                ModelCallParams::new(vec![Message::text(MessageRole::User, prompt)]),
            )
            .await
            .map_err(failed)?;
        let entry = ctx
            .session_append(SessionAppendParams::new(format!(
                "showcase asked {} for a summary",
                reply.model
            )))
            .await
            .map_err(failed)?;

        ctx.send(RunSendParams::new(UserInput::text(
            "Carry on from the summary.",
        )))
        .await
        .map_err(failed)?;
        let timer = ctx
            .timer(TimerSetParams::new(1_000, "notes"))
            .await
            .map_err(failed)?;
        ctx.ui_notify(UiNotifyParams {
            level: NotifyLevel::Info,
            text: format!("showcase: timer {timer} set"),
        })
        .await
        .map_err(failed)?;
        ctx.ui_status(UiStatusParams {
            key: "showcase".to_owned(),
            text: Some("summarised".to_owned()),
        })
        .await
        .map_err(failed)?;
        let said: String = reply
            .events
            .iter()
            .filter_map(|e| match e {
                ModelEvent::TextDelta { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        Ok(
            json!({ "asked": asked, "model": reply.model, "said": said, "entry": entry, "timer": timer }),
        )
    }
}

#[async_trait]
impl NativeExtension for Showcase {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef::new("demo")
                .described("confirm, read the session, call a model, append, send, set a timer"),
        ]
    }

    async fn register(&self, ctx: &ExtCtx) -> Result<(), HostError> {
        let _ = self.ctx.set(ctx.clone());
        keep("notes", ctx.state_private("notes", json!("")));
        keep(
            "notes section",
            ctx.context_section(ContextSectionDecl::from_state("notes", "notes"), None),
        );
        let filter = InterceptFilter {
            tools: vec!["builtin.bash".to_owned()],
            ..InterceptFilter::default()
        };
        keep(
            "no-rm-rf",
            ctx.interceptor(
                "no-rm-rf",
                "tool.before",
                InterceptMode::Gate,
                filter,
                Arc::new(NoRmRf),
            ),
        );
        let notes = ctx.clone();
        orrery_ext_sdk::on_timer(Arc::new(move |fired| {
            let said = format!("timer {} fired ({})", fired.timer, fired.tag);
            let _ = notes.state_set("notes", json!(said.clone()));
            let toast = notes.clone();
            tokio::spawn(async move {
                let _ = toast
                    .ui_notify(UiNotifyParams {
                        level: NotifyLevel::Info,
                        text: format!("showcase: {said}"),
                    })
                    .await;
            });
        }));
        Ok(())
    }

    async fn call(&self, tool: &str, input: Value, _ctx: &CallCtx) -> Result<Outcome, HostError> {
        match tool {
            "demo" => Ok(match self.demo(&input).await {
                Ok(value) => Outcome::Ok {
                    surface: None,
                    value: Some(value),
                },
                Err(message) => Outcome::Failed {
                    code: "failed".to_owned(),
                    message,
                },
            }),
            other => Ok(Outcome::Failed {
                code: "failed".to_owned(),
                message: format!("showcase has no tool `{other}`"),
            }),
        }
    }
}

fn main() {
    orrery_ext_sdk::serve(Showcase::default());
}

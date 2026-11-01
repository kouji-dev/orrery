//! `run/send` and `run/status` (decision 0078).

use orrery_ext_api::facades::RunFacade;
use orrery_ext_api::wire::{RunSendParams, RunStatusReply};
use orrery_proto::{InputSource, MessageMode, SendResult, SendTarget};

use super::HostFacades;

#[async_trait::async_trait]
impl RunFacade for HostFacades {
    async fn send(&self, ext: &str, params: RunSendParams) -> Result<SendResult, String> {
        // An agent it spawned is its to message (decision 0032 §2); nobody else's.
        if let Some(to) = params.to.as_deref().filter(|to| *to != orrery_agents::MAIN) {
            if self.deps.agents.owner(to).as_deref() != Some(ext) {
                return Err(format!(
                    "`{ext}` may send to main or to an agent it spawned; `{to}` is not one of its agents"
                ));
            }
            let mode = match params.target {
                SendTarget::Queue => MessageMode::Queue,
                SendTarget::Inject => MessageMode::Inject,
                _ => MessageMode::Steer,
            };
            let delivery = self
                .deps
                .agents
                .send(&format!("ext:{ext}"), to, &params.input.text, mode)
                .map_err(|e| e.to_string())?;
            return Ok(if delivery.as_asked {
                SendResult::Delivered
            } else {
                SendResult::Queued
            });
        }
        let port = self.ports.run()?;
        let source = InputSource::Extension { id: ext.to_owned() };
        let text = params.input.text.clone();
        let record = || {
            self.deps
                .recorder
                .record(orrery_session::EntryKind::ExtSend {
                    ext: ext.to_owned(),
                    text: text.clone(),
                    shown: serde_json::to_value(&params.shown).unwrap_or_default(),
                });
        };
        if port.send(params.input.clone(), source.clone(), params.target) {
            record();
            if let Some(ui) = self.ports.ui() {
                ui.shown(ext, &text, &params.shown);
            }
            return Ok(SendResult::Delivered);
        }
        // Idle: a run of its own, bounded by `limits.extensionRuns` until the
        // person speaks again (decision 0077).
        let cap = self.deps.limits.extension_runs;
        {
            let mut runs = self.ports.runs.lock();
            let started = runs.entry(ext.to_owned()).or_default();
            if *started >= cap {
                return Err(format!(
                    "`{ext}` has started {started} runs with no input from the person in between, the most \
                     `limits.extensionRuns` allows ({cap}); raise it in config.toml under `[limits]`, or type \
                     something to start the count again"
                ));
            }
            *started += 1;
        }
        if let Err(why) = port.start(params.input, source, &params.shown) {
            if let Some(n) = self.ports.runs.lock().get_mut(ext) {
                *n = n.saturating_sub(1);
            }
            return Err(why);
        }
        record();
        Ok(SendResult::Started)
    }

    async fn status(&self, _ext: &str) -> Result<RunStatusReply, String> {
        Ok(match self.ports.inbox() {
            Some(inbox) => {
                let (step, task) = inbox.pending();
                RunStatusReply::new("running", u32::try_from(step + task).unwrap_or(u32::MAX))
            }
            None => RunStatusReply::new("idle", 0),
        })
    }
}

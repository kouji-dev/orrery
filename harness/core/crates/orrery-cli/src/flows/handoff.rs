//! `/handoff [<machine>] [include | skip]`: move this session to another
//! machine on the account, with its uncommitted work (platform decision
//! 0014 §9). The machine picker, the untracked files' consent, then each step
//! of the move as a line, until the other machine holds the session or the
//! move fails saying why. The move itself is the node's (`cmd/handoff.rs`)
//! and Cloud's; this flow asks for it and follows it. A running turn refuses
//! the flow, as it refuses any flow (`Flows::run`): wait for it, or cancel it.

#[cfg(feature = "cloud")]
use orrery_proto::{Choice, TextStyle};

use super::{FlowError, Flows};

impl Flows {
    pub(super) async fn handoff(&self, arg: Option<&str>) -> Result<String, FlowError> {
        #[cfg(not(feature = "cloud"))]
        {
            let _ = arg;
            Err(FlowError::Said(
                "this `orrery` was built without the `cloud` feature: `/handoff` moves a session between machines on Orrery Cloud (harness decision 0059)".to_owned(),
            ))
        }
        #[cfg(feature = "cloud")]
        {
            self.handoff_cloud(arg).await
        }
    }

    #[cfg(feature = "cloud")]
    async fn handoff_cloud(&self, arg: Option<&str>) -> Result<String, FlowError> {
        use crate::cmd::handoff::{self as h, Untracked};
        // A short headline, and the detail as text that wraps at any width.
        let refuse = |headline: &str, detail: &str| {
            self.say(detail, TextStyle::Muted);
            FlowError::Said(headline.to_owned())
        };
        let not_here = || {
            refuse(
                "not on a joined node",
                "`/handoff` moves a session a joined node holds to another machine on your Orrery Cloud account, with its uncommitted work. To move this work: join this machine (`orrery node join <relay>`), open a session on its node (`orrery attach new`), then `/handoff` there.",
            )
        };
        let node = h::node().ok_or_else(not_here)?;
        let record = node.session_of(self.publisher.hub()).ok_or_else(not_here)?;
        let (mut to, mut untracked) = (None, None);
        for word in arg.unwrap_or_default().split_whitespace() {
            match Untracked::parse(word) {
                Some(u) if u != Untracked::Ask => untracked = Some(u),
                _ => to = Some(word.to_owned()),
            }
        }
        let machines = node.machines().await.map_err(FlowError::Said)?;
        if machines.is_empty() {
            return Err(refuse(
                "no other machine",
                "There is no other machine on this account to move to: join one (`orrery node join <relay>` on it), or add one in Orrery Cloud.",
            ));
        }
        let to = match to {
            Some(t) => t,
            None => {
                let choices = machines
                    .iter()
                    .map(|m| Choice {
                        value: m.id.clone(),
                        label: format!("{} · {}", m.name, m.presence),
                    })
                    .collect();
                self.choose("Move this session to", choices, None).await?
            }
        };
        let name = machines
            .iter()
            .find(|m| m.id == to || m.name.eq_ignore_ascii_case(&to))
            .map_or_else(|| to.clone(), |m| m.name.clone());
        // What it would carry, refused before anything moves.
        let ws = record.prepared.workspace.clone();
        let (configured, _) = h::settings(&ws).map_err(FlowError::Said)?;
        let policy = untracked.unwrap_or(configured);
        let planned = tokio::task::spawn_blocking(move || h::plan(&ws, policy))
            .await
            .map_err(|e| FlowError::Said(e.to_string()))?
            .map_err(FlowError::Said)?;
        if !planned.refused.is_empty() {
            let lines: Vec<String> = planned.refused.iter().map(h::Refusal::line).collect();
            return Err(refuse("not moved", &lines.join("\n")));
        }
        let untracked = if policy == Untracked::Ask && !planned.untracked.is_empty() {
            let n = planned.untracked.len();
            let mut shown: Vec<String> = planned.untracked.iter().take(8).cloned().collect();
            if n > 8 {
                shown.push(format!("… and {} more", n - 8));
            }
            let prompt = format!(
                "{n} untracked file{} here:\n  {}\nMove them too?",
                if n == 1 { "" } else { "s" },
                shown.join("\n  ")
            );
            let picked = self
                .choose(
                    &prompt,
                    vec![
                        Choice {
                            value: "include".to_owned(),
                            label: "Move them too".to_owned(),
                        },
                        Choice {
                            value: "skip".to_owned(),
                            label: "Leave them here".to_owned(),
                        },
                    ],
                    Some("include".to_owned()),
                )
                .await?;
            Untracked::parse(&picked)
        } else {
            untracked
        };
        let by = self
            .requester()
            .and_then(|r| r.client)
            .unwrap_or_else(|| "orrery".to_owned());
        let mut job = node
            .ask(&record.id, &to, untracked, &by)
            .await
            .map_err(|e| refuse("not moved", &e))?;
        let hid = job["id"].as_str().unwrap_or_default().to_owned();
        let mut said = String::new();
        loop {
            if let Some(step) = job["step"].as_str()
                && step != said
            {
                said = step.to_owned();
                self.say(step, TextStyle::Muted);
            }
            match job["state"].as_str() {
                Some("done") => {
                    return Ok(format!(
                        "moved to {name}: attach there with `orrery attach {name}/{}`",
                        record.id
                    ));
                }
                Some("failed") => {
                    let files: Vec<&str> = job["detail"]["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(serde_json::Value::as_str)
                        .collect();
                    let mut why = job["error"]
                        .as_str()
                        .unwrap_or("the move failed")
                        .to_owned();
                    if let Some(first) = files.first()
                        && !why.contains(first)
                    {
                        why.push_str(&format!("\n  {}", files.join("\n  ")));
                    }
                    return Err(refuse("not moved", &why));
                }
                _ => {}
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            if let Ok(fresh) = node.job(&hid).await {
                job = fresh;
            }
        }
    }
}

//! `session/info`, `session/read` and `session/append` (decisions 0074 §2,
//! 0079).

use std::time::Duration;

use orrery_ext_api::context::EntryId;
use orrery_ext_api::facades::SessionFacade;
use orrery_ext_api::wire::{SessionAppendParams, SessionInfo, SessionReadParams, SessionReadReply};
use orrery_proto::{BranchId, TokenBudget};
use orrery_session::{EntryKind, NewTurn, TurnKind, TurnRow};

use super::HostFacades;

/// A page when the extension names no `limit`.
const PAGE: usize = 100;

/// How long an append waits for the branch before it leaves the turn to land
/// once the turn in flight lets go.
const LEASE_WAIT: Duration = Duration::from_millis(50);

#[async_trait::async_trait]
impl SessionFacade for HostFacades {
    async fn info(&self, _ext: &str) -> Result<SessionInfo, String> {
        let (session, branch) = *self.deps.conversation.read();
        let handle = self
            .deps
            .store
            .open(session)
            .await
            .map_err(|e| e.to_string())?;
        let model = self.session_model();
        let bare = self.deps.kernel.model();
        let window = self
            .deps
            .window_of
            .as_ref()
            .and_then(|of| of(&bare))
            .or_else(|| self.deps.provider.context_window(&bare))
            .unwrap_or_else(|| self.deps.provider.capabilities().max_context);
        let used = self
            .deps
            .store
            .turns_shared(branch)
            .await
            .ok()
            .and_then(|rows| {
                rows.iter().rev().find_map(|r| match &r.kind {
                    TurnKind::Assistant { usage, .. } => Some(usage.total_tokens()),
                    _ => None,
                })
            });
        // shortcut: `SessionInfo` is non-exhaustive with no constructor, so it is
        // built through serde; replace once orrery-ext-api gives it a `new`.
        serde_json::from_value(serde_json::json!({
            "session": session,
            "branch": branch,
            "workspace": handle.workspace,
            "profile": handle.profile,
            "model": model,
            "window": window,
            "used": used,
        }))
        .map_err(|e| e.to_string())
    }

    async fn read(&self, ext: &str, params: SessionReadParams) -> Result<SessionReadReply, String> {
        if params.grade.is_some() {
            return Err(
                "`session/read` with `grade` is a grader's, served while it grades".to_owned(),
            );
        }
        self.readable(ext, params.branch)?;
        let rows = self
            .deps
            .store
            .turns(params.branch)
            .await
            .map_err(|e| e.to_string())?;
        let view = since_compaction(rows);
        let start = match &params.after {
            Some(after) => {
                view.iter()
                    .position(|r| r.id.to_string() == *after)
                    .ok_or_else(|| format!("no entry `{after}` on branch {}", params.branch))?
                    + 1
            }
            None => 0,
        };
        let limit = params.limit.map_or(PAGE, |l| l as usize).max(1);
        let page = &view[start.min(view.len())..view.len().min(start + limit)];
        let next = (start + page.len() < view.len())
            .then(|| page.last().map(|r| r.id.to_string()))
            .flatten();
        let whole = TokenBudget {
            max: u64::MAX,
            reserve: 0,
        };
        // shortcut: bodies come whole, not as previews with a blob hash
        // (decision 0079 §1); upgrade when the store keeps blobs.
        let messages = page
            .iter()
            .flat_map(|r| {
                orrery_session::materialise(
                    std::slice::from_ref(r),
                    None,
                    whole,
                    &orrery_session::CharsOverFour,
                )
                .messages
            })
            .collect::<Vec<_>>();
        let mut messages = messages;
        // The last page ends with what is placed now (decision 0088), as its
        // text form: a reader sees what the person sees.
        if next.is_none() {
            let session = self.deps.conversation.read().0;
            if let Ok(log) = self.deps.store.entries(session, None).await {
                if let Some(placed) = placed_text(&crate::resume::placements_of(&log)) {
                    messages.push(placed);
                }
            }
        }
        Ok(SessionReadReply { messages, next })
    }

    async fn append(&self, ext: &str, params: SessionAppendParams) -> Result<EntryId, String> {
        let (_, branch) = *self.deps.conversation.read();
        let shown = serde_json::to_value(&params.shown).map_err(|e| e.to_string())?;
        self.deps.recorder.record(EntryKind::ExtMessage {
            ext: ext.to_owned(),
            text: params.text.clone(),
            shown,
        });
        if let Some(ui) = self.ports.ui() {
            ui.shown(ext, &params.text, &params.shown);
        }
        let turn = NewTurn::new(TurnKind::ExtMessage {
            ext: ext.to_owned(),
            text: params.text,
        });
        let store = self.deps.store.clone();
        match tokio::time::timeout(LEASE_WAIT, store.lease(branch)).await {
            Ok(Ok(lease)) => store
                .append(&lease, turn)
                .await
                .map(|id| id.to_string())
                .map_err(|e| e.to_string()),
            Ok(Err(orrery_session::SessionError::BranchBusy { .. })) | Err(_) => {
                // A turn holds the branch, maybe the very one whose tool call
                // asked: the row lands when it lets go (`lease` does not wait).
                // shortcut: the model sees it from the next turn, not the next
                // pass, and the id answered is not the row's; upgrade when the
                // kernel takes ext messages mid-turn.
                tokio::spawn(async move {
                    for _ in 0..1200 {
                        match store.lease(branch).await {
                            Ok(lease) => {
                                let _ = store.append(&lease, turn).await;
                                return;
                            }
                            Err(orrery_session::SessionError::BranchBusy { .. }) => {
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                            }
                            Err(e) => {
                                tracing::warn!(target: "orrery.ext", %e, "an extension's message was not stored");
                                return;
                            }
                        }
                    }
                    tracing::warn!(target: "orrery.ext", "an extension's message was not stored: the branch stayed busy");
                });
                Ok(format!("pending-{}", orrery_proto::TurnId::new()))
            }
            Ok(Err(e)) => Err(e.to_string()),
        }
    }
}

impl HostFacades {
    /// Main's branch, or the branch of an agent `ext` spawned: an agent reads
    /// only its own chain, never a sibling's (invariant 7).
    fn readable(&self, ext: &str, branch: BranchId) -> Result<(), String> {
        if branch == self.deps.conversation.read().1 {
            return Ok(());
        }
        let agents = &self.deps.agents;
        let mine = agents.list().iter().any(|a| {
            agents.owner(&a.id).as_deref() == Some(ext)
                && orrery_agents::branch_of(agents, &a.id) == Some(branch)
        });
        if mine {
            Ok(())
        } else {
            Err(format!(
                "`{ext}` may read this session's branch and the branches of agents it spawned; {branch} is neither"
            ))
        }
    }
}

/// A branch's rows from its last compaction: the summary first, then what
/// came after it.
fn since_compaction(rows: Vec<TurnRow>) -> Vec<TurnRow> {
    let mark = rows
        .iter()
        .filter_map(|r| match &r.kind {
            TurnKind::Summary { covers, .. } => Some(covers.1.0),
            _ => None,
        })
        .max();
    let Some(mark) = mark else {
        return rows;
    };
    let (mut head, tail): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .filter(|r| match &r.kind {
            TurnKind::Summary { covers, .. } => covers.1.0 == mark,
            _ => r.seq.0 > mark,
        })
        .partition(|r| matches!(r.kind, TurnKind::Summary { .. }));
    head.extend(tail);
    head
}

/// One message holding every shown placed surface's text form, or `None`
/// with nothing shown (`hidden` is not drawn, so not read either).
fn placed_text(
    placed: &[(orrery_proto::Placed, orrery_proto::Surface)],
) -> Option<orrery_proto::Message> {
    let shown: Vec<_> = placed
        .iter()
        .filter(|(p, _)| p.placement != orrery_proto::Placement::Hidden)
        .collect();
    if shown.is_empty() {
        return None;
    }
    let body = shown
        .iter()
        .map(|(p, s)| {
            format!(
                "[placed {} · {} · {}]
{}",
                p.id,
                p.placement,
                p.owner,
                orrery_proto::surface::text_form(s)
            )
        })
        .collect::<Vec<_>>()
        .join(
            "

",
        );
    Some(orrery_proto::Message::text(
        orrery_proto::MessageRole::User,
        body,
    ))
}

//! `orrery attach <machine>/<session>` while the machine is offline: the
//! session as Orrery Cloud keeps it (platform decision 0013 §7, plan 12
//! step 2), read-only.
//!
//! The kept log is read a page at a time from `GET /sessions/:id/log`
//! (deduplicated on `(epoch, seq)`), its `turn` entries become the rows
//! `orrery replay` draws, and the screen says so first: "Node offline since
//! … · n not synced". At a terminal it is the whole TUI with the input off,
//! until the person leaves (Ctrl+D, as from any attach); with `--json` the frames are
//! printed, the first one `orrery.kept` with what Cloud said.

use std::collections::{HashSet, VecDeque};

use async_trait::async_trait;
use orrery_agui::Frame;
use orrery_client_host::{Control, Frames, NoControl, RenderCtx};
use orrery_proto::{BranchId, Seq, TurnId};
use orrery_session::{TurnKind, TurnRow};
use serde_json::{Value, json};

use crate::cmd::cloud::ClientCloud;
use orrery_cli_core::args::Cli;
use orrery_cli_core::exit::{Exit, fail, fail_with};
use orrery_cli_core::style::Report;
use orrery_cli_core::ui;

/// A machine found offline, and the session asked for on it.
pub struct Offline<'a> {
    pub login: &'a ClientCloud,
    pub machine_id: &'a str,
    pub machine: &'a str,
    pub session: &'a str,
}

/// `2026-10-18 14:02 UTC`.
fn utc(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Days to a civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rem / 3600,
        rem % 3600 / 60
    )
}

/// What the screen says above the transcript.
fn notice(machine: &str, since: Option<i64>, unsynced: Option<i64>) -> String {
    let mut line = match since {
        Some(at) => format!("**Node offline since {}**", utc(at)),
        None => "**Node offline**".to_owned(),
    };
    if let Some(n) = unsynced.filter(|n| *n > 0) {
        line.push_str(&format!(" · {n} not synced"));
    }
    line.push_str(&format!(
        " · read-only, kept in Orrery Cloud. `{machine}` holds the rest; start its node there (`orrery node up`) to carry on."
    ));
    line
}

/// The rows a kept log's `turn` entries are, on the session's root branch,
/// in order. An entry whose body does not read as a turn is skipped.
pub(crate) fn rows(entries: &[Value]) -> Vec<TurnRow> {
    let root = entries
        .iter()
        .find(|e| e["kind"] == "branch" && e["body"]["parent_branch"].is_null())
        .and_then(|e| e["body"]["id"].as_str().map(str::to_owned));
    let mut rows: Vec<TurnRow> = entries
        .iter()
        .filter(|e| e["kind"] == "turn")
        .filter_map(|e| {
            let b = &e["body"];
            Some(TurnRow {
                id: serde_json::from_value::<TurnId>(b["id"].clone()).ok()?,
                branch: serde_json::from_value::<BranchId>(b["branch"].clone()).ok()?,
                seq: Seq(b["seq"].as_u64()?),
                kind: serde_json::from_value::<TurnKind>(b["payload"].clone()).ok()?,
                created_at: b["created_at"].as_i64().unwrap_or(0),
            })
        })
        .collect();
    let root = root.or_else(|| rows.first().map(|r| r.branch.to_string()));
    rows.retain(|r| root.as_deref() == Some(r.branch.to_string().as_str()));
    rows.sort_by_key(|r| r.seq.0);
    rows
}

/// The whole kept log, page by page, each `(epoch, seq)` once.
async fn read_log(
    cloud: &orrery_relay::cloud::Cloud,
    token: &str,
    session: &str,
) -> Result<Vec<Value>, orrery_relay::cloud::CloudError> {
    let (mut all, mut seen, mut after) = (Vec::new(), HashSet::new(), None);
    loop {
        let page = cloud.session_log(token, session, after).await?;
        for e in page["entries"].as_array().into_iter().flatten() {
            if seen.insert((e["epoch"].as_i64(), e["seq"].as_i64())) {
                all.push(e.clone());
            }
        }
        match (page["next"]["epoch"].as_i64(), page["next"]["seq"].as_i64()) {
            (Some(e), Some(s)) if after != Some((e, s)) => after = Some((e, s)),
            _ => return Ok(all),
        }
    }
}

/// The history, then (`hold`) nothing until the person leaves.
struct Kept {
    frames: VecDeque<Frame>,
    hold: bool,
}

#[async_trait]
impl Frames for Kept {
    async fn next_frame(&mut self) -> Option<Frame> {
        match self.frames.pop_front() {
            Some(f) => Some(f),
            None if self.hold => std::future::pending().await,
            None => None,
        }
    }
}

/// Read the offline machine's session from Cloud and draw it, read-only.
pub fn read(cli: &Cli, at: &Offline<'_>) -> ! {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    let cloud = orrery_relay::cloud::Cloud::new(&at.login.cloud_url);
    let token = at.login.token.clone();
    let (kept, log) = runtime
        .block_on(async {
            let kept = cloud.kept_sessions(&token).await?;
            let row = kept["sessions"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|s| s["id"] == at.session && s["machine_id"] == at.machine_id)
                .cloned();
            let log = match &row {
                Some(_) => read_log(&cloud, &token, at.session).await?,
                None => Vec::new(),
            };
            Ok::<_, orrery_relay::cloud::CloudError>((row, log))
        })
        .unwrap_or_else(|e| {
            fail_with(
                Exit::Kernel,
                &Report::failure(format!(
                    "`{}` is offline, and Orrery Cloud could not be read ({e})",
                    at.machine
                ))
                .step(
                    "sign in again if the token was revoked",
                    "orrery login https://<relay>",
                ),
            )
        });
    let Some(kept) = kept else {
        fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{}` is offline, and Orrery Cloud keeps no copy of `{}`",
                at.machine, at.session
            ))
            .note("a joined node keeps its sessions in Cloud from the first turn on (platform decision 0013)")
            .step("start its node there", "orrery node up")
            .step("see what Cloud keeps", "orrery sessions"),
        );
    };
    let since = kept["offline_since"].as_i64();
    let unsynced = kept["unsynced"].as_i64();
    let line = notice(at.machine, since, unsynced);
    let about = json!({
        "machine": at.machine, "machine_id": at.machine_id, "session": at.session,
        "presence": "offline", "offline_since": since, "unsynced": unsynced,
        "epoch": kept["epoch"], "entries": log.len(), "read_only": true,
    });
    let frames = orrery_cli_core::cmd::replay::encode_kept(at.session, &rows(&log), &line, about)
        .unwrap_or_else(|e| {
            fail(
                Exit::Kernel,
                format!("could not draw the kept session: {e}"),
            )
        });

    let catalog = orrery_cli_core::cmd::layers::clients(cli);
    let def = ui::resolve(
        cli.ui.as_deref(),
        orrery_cli_core::cmd::layers::ui_default(cli).as_deref(),
        cli.json,
        ui::stdout_is_tty(),
        &catalog,
    )
    .unwrap_or_else(|e| fail(Exit::Usage, e));
    let person = !matches!(def.role, orrery_client_host::Role::Machine)
        && ui::stdin_is_tty()
        && ui::stdout_is_tty();
    if !person {
        Report::warning(line.replace("**", "")).eprint();
    }
    let mut frames = Kept {
        frames: frames.into(),
        hold: person,
    };
    // A package's client is started as a process and served the kept session,
    // read-only (plan 39 P6).
    // shortcut: the linked renderer runs only while ratatui's `process` package
    // is not installed; drop that branch when P9 unlinks it.
    let Some(factory) = def.factory().cloned() else {
        let admitted = ui::admit(&def, &catalog).unwrap_or_else(|e| fail(Exit::Usage, e));
        let (Some(declared), Some(admitted)) = (def.declared(), admitted) else {
            fail(
                Exit::Usage,
                format!("`{}` has no renderer to draw with", def.label()),
            );
        };
        let opts = admitted.opts(orrery_client_host::Answerers::new());
        orrery_cli_core::cmd::interactive::exit_with(runtime.block_on(
            orrery_cli_core::cmd::interactive::spawned(
                &def.id,
                declared,
                opts,
                at.session,
                person,
                Box::new(frames),
                std::sync::Arc::new(NoControl),
            ),
        ));
    };
    let ctx = RenderCtx {
        tty: person || ui::stdout_is_tty(),
        interactive: person,
        conn: orrery_proto::ConnId::LOCAL,
    };
    if person {
        orrery_cli_core::logging::divert();
    }
    let mut renderer = factory
        .open(ctx)
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start the renderer: {e}")));
    let outcome = runtime.block_on(async move {
        if !person {
            return renderer
                .render(&mut frames, &NoControl)
                .await
                .map_err(|e| e.to_string());
        }
        // Nothing to send to: every key that would reach the session is refused.
        let control = std::sync::Arc::new(NoControl) as std::sync::Arc<dyn Control>;
        let opts = orrery_client_host::wire::ServeOpts::linked()
            .with_anims(orrery_client_host::anim::builtin().to_vec());
        let (mut frames, linked) = orrery_client_host::wire::link_as(
            Box::new(frames),
            control,
            opts,
            orrery_ext_api::client::AttachParams::new(),
        )
        .await
        .map_err(|e| format!("the client channel did not attach: {e}"))?;
        tokio::select! {
            outcome = renderer.render(&mut frames, &linked) => outcome.map_err(|e| e.to_string()),
            () = orrery_cli_core::cmd::interactive::quit_signal(false) => Ok(()),
        }
    });
    match outcome {
        Ok(()) => Exit::Ok.exit(),
        Err(e) => fail(Exit::Kernel, e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_reads_as_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00 UTC");
        assert_eq!(utc(1_792_281_600), "2026-10-18 00:00 UTC");
        assert_eq!(utc(951_825_600 + 3_661), "2000-02-29 13:01 UTC");
    }

    #[test]
    fn the_notice_says_since_when_and_what_is_not_synced() {
        let n = notice("pc", Some(0), Some(4));
        assert!(
            n.starts_with("**Node offline since 1970-01-01 00:00 UTC** · 4 not synced · read-only"),
            "{n}"
        );
        assert!(!notice("pc", None, Some(0)).contains("not synced"));
    }

    #[test]
    fn kept_turn_entries_become_the_root_branchs_rows_in_order() {
        let (root, child) = (BranchId::new(), BranchId::new());
        let turn = |seq: u64, branch: BranchId, text: &str| {
            json!({ "epoch": 1, "seq": seq + 1, "kind": "turn", "body": {
                "id": TurnId::new(), "branch": branch, "seq": seq, "kind": "user", "created_at": 1,
                "payload": { "t": "user", "input": { "text": text } } } })
        };
        let log = vec![
            json!({ "epoch": 1, "seq": 1, "kind": "branch", "body": { "id": root, "parent_branch": null } }),
            turn(2, root, "second"),
            turn(1, root, "first"),
            turn(1, child, "a sub-agent's"),
            json!({ "epoch": 1, "seq": 9, "kind": "entry", "body": { "seq": 1 } }),
        ];
        let texts: Vec<String> = rows(&log)
            .into_iter()
            .map(|r| match r.kind {
                TurnKind::User { input, .. } => input.text,
                _ => String::new(),
            })
            .collect();
        assert_eq!(texts, ["first", "second"]);
    }
}

//! Starting a package's client (plan 36 task 2): the facade's door to the
//! child-process host, so the CLI names no extension runtime.

use std::path::Path;

use orrery_ext_api::ExtensionManifest;
use orrery_ext_api::manifest::RuntimeKind;

pub use orrery_host_rpc::client::ClientProcess;

/// Start `entry` of the package at `root`, contained. `tty` hands it the
/// terminal (stdio inherited); `env` is added to its environment.
///
/// # Errors
///
/// A sentence a person can act on: no such runtime in this build, a `native`
/// package (linked, not spawned), or the program would not start.
pub fn start_client(
    manifest: &ExtensionManifest,
    root: &Path,
    entry: &str,
    tty: bool,
    env: &[(&str, String)],
) -> Result<ClientProcess, String> {
    let runtime: &RuntimeKind = &manifest.runtime;
    let def = crate::features::runtime_def(runtime).ok_or_else(|| {
        format!(
            "extension `{}` needs a `{runtime}` runtime and this build has none registered",
            manifest.name
        )
    })?;
    let mut command = orrery_host_rpc::client::client_command(&def, manifest, root, entry)?;
    for (k, v) in env {
        command.env(k, v);
    }
    ClientProcess::start(command, tty).map_err(|e| {
        format!(
            "could not start client `{entry}` of `{}`: {e}. Is the `{runtime}` runtime on PATH?",
            manifest.name
        )
    })
}

/// How long the probe waits for a client's answers before counting the rest as
/// unanswered. `ORRERY_PROBE_TIMEOUT_MS` overrides it (the tests do).
const PROBE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Run a client's fixtures (plan 36 gap 2, decisions 0039 §5, 0040 §5).
///
/// The client's `entry` is started contained, with `ORRERY_CONFORMANCE=1` and
/// its stdio as the channel. Each [`ProbeCase`] is one JSON line to it,
/// `{ "element", "case", "props" }`; it answers one line each,
/// `{ "element", "case", "ok": true }` or `{ …, "ok": false, "error": "…" }`,
/// and leaves when its input ends. A case it fails, or never answers, fails
/// its element (the first reason is kept).
///
/// A `native` package is linked, not spawned; its own suite proves its claims,
/// so it has nothing to run here.
///
/// # Errors
///
/// A sentence when the client cannot be started at all.
pub fn probe_client(
    manifest: &ExtensionManifest,
    root: &Path,
    client: &orrery_ext_api::manifest::ClientDecl,
    cases: &[orrery_ext_api::elements::ProbeCase],
) -> Result<orrery_ext_api::elements::Proof, String> {
    use std::collections::BTreeMap;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let mut proof = orrery_ext_api::elements::Proof::default();
    if cases.is_empty() || manifest.runtime == RuntimeKind::Native {
        return Ok(proof);
    }
    let wait = std::env::var("ORRERY_PROBE_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(PROBE_WAIT, std::time::Duration::from_millis);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("could not start a runtime to run the fixtures: {e}"))?;
    runtime.block_on(async {
        let env = [("ORRERY_CONFORMANCE", "1".to_owned())];
        let mut process = start_client(manifest, root, &client.entry, false, &env)?;
        let Some((out, mut input)) = process.take_stdio() else {
            return Err("the client's stdio was not piped".to_owned());
        };
        for case in cases {
            let line = serde_json::json!({ "element": case.element, "case": case.case, "props": case.props });
            input
                .write_all(format!("{line}\n").as_bytes())
                .await
                .map_err(|e| format!("could not hand the client its fixtures: {e}"))?;
        }
        // The end of the input is the client's cue to leave.
        drop(input);

        let mut answers: BTreeMap<(String, String), Result<(), String>> = BTreeMap::new();
        let mut lines = BufReader::new(out).lines();
        let read = async {
            while answers.len() < cases.len() {
                let Ok(Some(line)) = lines.next_line().await else { break };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
                let (Some(element), Some(case)) = (v["element"].as_str(), v["case"].as_str()) else { continue };
                let result = if v["ok"].as_bool() == Some(true) {
                    Ok(())
                } else {
                    Err(v["error"].as_str().unwrap_or("it could not draw the fixture").to_owned())
                };
                answers.insert((element.to_owned(), case.to_owned()), result);
            }
        };
        let _ = tokio::time::timeout(wait, read).await;
        // What it said on stderr, for the failure that has no other reason.
        let said = process.stderr_tail();
        process.kill();
        let said = said.trim();
        let said = if said.is_empty() {
            String::new()
        } else {
            let tail: String = said.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
            format!(" (the client said: {tail})")
        };

        for case in cases {
            let why = match answers.get(&(case.element.clone(), case.case.clone())) {
                Some(Ok(())) => continue,
                Some(Err(why)) => format!("case `{}`: {why}", case.case),
                None => format!("no answer for case `{}`{said}", case.case),
            };
            proof.failed.entry(case.element.clone()).or_insert(why);
        }
        Ok(proof)
    })
}

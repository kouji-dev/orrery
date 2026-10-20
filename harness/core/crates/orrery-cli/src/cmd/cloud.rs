//! Orrery Cloud and the relay, from this machine (platform plans 02 and 04,
//! harness decision 0045).
//!
//! ```text
//! orrery node join <relay>   enrol this machine: device code, then the node
//!                            dials the relay whenever it runs
//! orrery login <relay>       sign this terminal in: device code
//! orrery machines [--json]   the machines on your account
//! orrery sessions [--json]   the sessions on them
//! orrery attach <machine>/<session>   through the relay
//! ```
//!
//! # Where it keeps things
//!
//! - `~/.orrery/node/cloud.json` (owner-only): the node's enrolment: cloud
//!   URL, relay URL, machine id and node token.
//! - `~/.orrery/node/cloud-keys.json`: each `config.toml` key the cloud
//!   delivered, with its value's hash (`orrery_config::cloud`).
//! - `~/.orrery/config-writes.json`: the write journal, kept on a joined
//!   machine so a setup flow's write is told from a hand edit
//!   (`orrery_config::journal`, harness decision 0055).
//! - `~/.orrery/cloud.json` (owner-only): this terminal's sign-in: cloud URL,
//!   relay URL and client token.
//!
//! # What a joined node does while it runs
//!
//! It dials `<relay>/node` and keeps the socket ([`orrery_relay::link`]);
//! heartbeats `/node/heartbeat` every 30 s with its sessions; fetches
//! `/node/config` at start, every 5 min and when the relay hints, merging it
//! into the user layer (`~/.orrery/config.toml`). A node token the cloud
//! refuses is traded for a fresh one with a signature by the node's key
//! (`/node/auth`). It runs what the cloud queued (`/node/commands`): a
//! session's start and stop, a restart, a session's log, and "Install from a
//! source" — its own `orrery install <source>`, the output posted as it comes
//! (`/node/commands/:id/progress`), the inventory after it in the ack.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use orrery_relay::cloud::{Cloud, CloudError, ExtensionReport, Issued, PairStart, SessionReport};
use orrery_transport::auth::NodeKey;
use orrery_transport::node::Sessions;
use serde::{Deserialize, Serialize};

use crate::args::Cli;
use crate::exit::{Exit, fail, fail_with};
use crate::style::Report;

/// How often a joined node heartbeats.
pub const HEARTBEAT: Duration = Duration::from_secs(30);

/// How often a joined node looks for a session whose state changed, to
/// heartbeat at once.
pub const CHANGE_TICK: Duration = Duration::from_secs(1);

/// How often a joined node fetches its configuration without a hint.
pub const CONFIG_REFRESH: Duration = Duration::from_secs(300);

/// How often a joined node looks at its own `config.toml`: a key typed or
/// removed there by hand fetches the cloud's configuration at once, so a
/// delivered key no longer overridden lands in seconds, not at the next
/// [`CONFIG_REFRESH`].
pub const LOCAL_TICK: Duration = Duration::from_secs(2);

/// A node's enrolment (`~/.orrery/node/cloud.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeCloud {
    /// The control plane.
    pub cloud_url: String,
    /// The relay it dials.
    pub relay_url: String,
    /// Its machine id there.
    pub machine_id: String,
    /// Its account.
    #[serde(default)]
    pub account_id: Option<String>,
    /// Its node token.
    pub token: String,
}

/// A terminal's sign-in (`~/.orrery/cloud.json`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientCloud {
    /// The control plane.
    pub cloud_url: String,
    /// The relay its attaches go through.
    pub relay_url: String,
    /// Its client token.
    pub token: String,
    /// Its account.
    #[serde(default)]
    pub account_id: Option<String>,
}

fn node_cloud_file(dir: &Path) -> PathBuf {
    dir.join("cloud.json")
}

fn cloud_keys_file(dir: &Path) -> PathBuf {
    dir.join("cloud-keys.json")
}

fn client_file() -> Option<PathBuf> {
    orrery_config::layer::user_dir().map(|d| d.join("cloud.json"))
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    orrery_config::cloud::write_private(path, &text).map_err(|e| e.to_string())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// This node's enrolment, if it joined.
#[must_use]
pub fn node_cloud(dir: &Path) -> Option<NodeCloud> {
    read_json(&node_cloud_file(dir))
}

/// This terminal's sign-in, if it has one.
#[must_use]
pub fn client_login() -> Option<ClientCloud> {
    read_json(&client_file()?)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")))
}

pub(crate) use super::host_name;

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn cloud_failed(e: &CloudError) -> ! {
    fail_with(
        Exit::Kernel,
        &Report::failure(e.to_string()).note(
            "check the URL, and that the machine can reach it (`curl <cloud>/api/v1/health`)",
        ),
    )
}

/// The control plane: `--cloud`, or the one the relay names.
async fn cloud_of(relay: &str, cloud: Option<&str>) -> String {
    if let Some(cloud) = cloud {
        return cloud.trim().to_owned();
    }
    match orrery_relay::cloud::relay_info(relay).await {
        Ok(info) => info.cloud_url,
        Err(e) => fail_with(
            Exit::Kernel,
            &Report::failure(format!("the relay did not say where its cloud is ({e})"))
                .step("name the cloud yourself", "--cloud https://<cloud>"),
        ),
    }
}

/// Show the code, poll until it is approved, denied or expired.
async fn pair(cloud: &Cloud, cli: &Cli, start: PairStart, what: &str) -> Issued {
    let shown = start
        .verification_uri_complete
        .clone()
        .unwrap_or_else(|| start.verification_uri.clone());
    if cli.json {
        println!(
            "{}",
            serde_json::json!({
                "user_code": start.user_code,
                "verification_uri": start.verification_uri,
                "verification_uri_complete": start.verification_uri_complete,
                "expires_in": start.expires_in,
            })
        );
    }
    Report::success(format!(
        "to pair {what}, approve the code {}",
        start.user_code
    ))
    .step("open", shown)
    .note(format!(
        "waiting for approval (the code lasts {} min; ^C to stop)",
        (start.expires_in / 60).max(1)
    ))
    .eprint();
    let mut interval = Duration::from_secs(start.interval.max(1));
    loop {
        tokio::time::sleep(interval).await;
        match cloud.pair_poll(&start.device_code).await {
            Ok(issued) => return issued,
            Err(e) => match e.code() {
                Some("authorization_pending") => {}
                Some("slow_down") => interval += Duration::from_secs(5),
                Some("access_denied") => fail(
                    Exit::Usage,
                    "the pairing was denied in the web app; run the command again to start over",
                ),
                Some("expired_token" | "invalid_grant") => fail(
                    Exit::Usage,
                    "the code expired before it was approved; run the command again for a new one",
                ),
                _ => tracing::debug!(error = %e, "pairing poll failed; retrying"),
            },
        }
    }
}

fn parse_env_file(path: &Path) -> std::collections::HashMap<String, String> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|e| fail(Exit::Usage, format!("{}: {e}", path.display())));
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                return None;
            }
            let (k, v) = l.split_once('=')?;
            Some((
                k.trim().to_owned(),
                v.trim().trim_matches('"').trim_matches('\'').to_owned(),
            ))
        })
        .collect()
}

/// Fetch `/node/config`, merge it into the user layer and act on the
/// person's answers (platform plan 11): "Use Cloud's" keys take the cloud's
/// value in the merge; "Sync to Cloud" keys are posted to
/// `/node/config/upload` after it, over this HTTPS channel, never the relay.
///
/// A joined machine keeps the write journal beside its `config.toml`, so a
/// setup flow's write is told from a hand edit (harness decision 0055).
///
/// # Errors
///
/// The cloud's error, or why the file could not be written. A failed
/// upload is logged; the change stays and is asked about again.
pub async fn fetch_config(
    cloud: &Cloud,
    token: &str,
    dir: &Path,
) -> Result<orrery_config::cloud::Applied, String> {
    let fetched = cloud
        .node_config_answers(token)
        .await
        .map_err(|e| e.to_string())?;
    let user = user_config_file().ok_or("no home directory for the user layer")?;
    if let Err(e) = orrery_config::journal::enable(&user) {
        tracing::debug!(error = %e, "the write journal could not be started");
    }
    let applied = orrery_config::cloud::apply_delivery(
        &user,
        &cloud_keys_file(dir),
        &orrery_config::cloud::Delivery {
            config: &fetched.config,
            secrets: fetched.secrets.as_deref(),
            use_cloud: &fetched.answers.use_cloud,
        },
    )
    .map_err(|e| e.to_string())?;
    if !applied.taken.is_empty() {
        tracing::info!(keys = %applied.taken.join(", "), "took Orrery Cloud's value, as answered");
    }
    let upload = &fetched.answers.upload;
    if !upload.is_empty() {
        let keys = orrery_config::cloud::values(&user, upload).map_err(|e| e.to_string())?;
        match cloud.node_config_upload(token, &keys).await {
            Ok(_) => {
                tracing::info!(keys = %upload.join(", "), "synced to Orrery Cloud, as answered")
            }
            Err(e) => {
                tracing::warn!(error = %e, keys = %upload.join(", "), "could not sync to Orrery Cloud; asked again at the next fetch")
            }
        }
    }
    Ok(applied)
}

/// The sections Orrery Cloud keeps for a machine (platform decision 0012):
/// a local key elsewhere (`ui.theme`, …) is this machine's own and is not
/// offered.
/// Platform decision 0017 adds `profile`, `mcp_servers` and `skills`;
/// `profiles` and `cloud` each sync one key ([`SYNCED_ONE_KEY`]).
pub const SYNCED_SECTIONS: &[&str] = &[
    "providers",
    "extensions",
    "agents",
    "permissions",
    "profile",
    "mcp_servers",
    "skills",
    "profiles",
    "cloud",
];

/// The one key that syncs from a section that is otherwise this machine's:
/// `[profiles] default` (harness decision 0061) and `[cloud.retention] days`
/// (decision 0013 §9). The node's own `[cloud]` (its token, the relay) never
/// leaves it.
const SYNCED_ONE_KEY: &[(&str, &str)] = &[
    ("profiles", "profiles.default"),
    ("cloud", "cloud.retention.days"),
];

/// The most local changes one heartbeat carries.
const MAX_CHANGES: usize = 256;

/// The longest `shown` a heartbeat carries, in characters.
const MAX_SHOWN: usize = 1024;

/// A key Cloud can hold: a synced section, then plain segments.
fn syncable(key: &str) -> bool {
    let parts: Vec<&str> = key.split('.').collect();
    parts.len() >= 2
        && SYNCED_SECTIONS.contains(&parts[0])
        && SYNCED_ONE_KEY
            .iter()
            .all(|(section, only)| parts[0] != *section || key == *only)
        && parts.iter().all(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// A profile's `env` written as a value rather than a `$VAR` (platform
/// decision 0017 §2): this machine's own, never offered to Cloud.
fn literal_env(c: &orrery_config::cloud::LocalChange) -> bool {
    // A secret-named one is shown masked: Cloud's upload check decides it.
    let literal = orrery_config::profile::is_env_key(&c.key)
        && !c.secret
        && c.shown
            .as_deref()
            .is_some_and(|v| orrery_config::profile::reference(v).is_none());
    if literal {
        tracing::warn!(key = %c.key, "not synced: use `$VAR` or a key in the vault");
    }
    literal
}

/// A value as one line of at most [`MAX_SHOWN`] characters.
fn one_line(shown: &str) -> String {
    let line: String = shown
        .chars()
        .map(|c| if c.is_control() && c != '\t' { ' ' } else { c })
        .collect();
    if line.chars().count() <= MAX_SHOWN {
        return line;
    }
    let mut cut: String = line.chars().take(MAX_SHOWN - 1).collect();
    cut.push('…');
    cut
}

/// The heartbeat's `local_changes` (platform plan 11, Wire): each change to
/// a key Cloud can hold ([`SYNCED_SECTIONS`]), as JSON, a secret's value
/// already masked, a plain one on one line.
#[must_use]
pub fn local_changes(applied: &orrery_config::cloud::Applied) -> Vec<serde_json::Value> {
    applied
        .local
        .iter()
        .filter(|c| syncable(&c.key))
        .filter(|c| !literal_env(c))
        .take(MAX_CHANGES)
        .filter_map(|c| {
            let mut c = c.clone();
            c.shown = c.shown.as_deref().map(one_line);
            serde_json::to_value(c).ok()
        })
        .collect()
}

/// The user layer's `config.toml`, where delivered keys land.
fn user_config_file() -> Option<PathBuf> {
    Some(orrery_config::layer::user_dir()?.join(orrery_config::CONFIG_FILE))
}

/// What the user layer's file looks like from outside: its size and when it
/// last changed. A different stamp is an edit (by hand, or `orrery config`).
fn user_config_stamp() -> Option<(u64, std::time::SystemTime)> {
    let meta = std::fs::metadata(user_config_file()?).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// The delivered keys this machine's own layer keeps over the cloud's
/// (platform decision 0007 §4), sorted: what the heartbeat reports.
#[must_use]
pub fn overridden(applied: &orrery_config::cloud::Applied) -> Vec<String> {
    let mut keys = applied.kept_local.clone();
    keys.sort();
    keys.dedup();
    keys
}

/// The node's log line when what it overrides changed (`None`: no change).
/// Key names only, never a value: a key may be a secret.
#[must_use]
pub fn override_notice(before: &[String], now: &[String], file: &str) -> Option<String> {
    if before == now {
        return None;
    }
    if now.is_empty() {
        return Some(
            "this machine's own config.toml no longer overrides what Orrery Cloud delivers"
                .to_owned(),
        );
    }
    let unset = now
        .iter()
        .map(|k| format!("`orrery config unset {k}`"))
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!(
        "this machine's own config.toml overrides what Orrery Cloud delivers for {}: \
         its value here wins and Cloud's is not used. To take Cloud's, remove it from {file}, \
         or run {unset}",
        now.join(", ")
    ))
}

/// `orrery node join`.
pub fn join(
    cli: &Cli,
    relay: Option<&str>,
    cloud: Option<&str>,
    name: Option<&str>,
    env_file: Option<&Path>,
) -> ! {
    let dir = crate::cmd::node::node_dir();
    let key = NodeKey::load_or_create(&dir).unwrap_or_else(|e| fail(Exit::Kernel, e));
    let public_key = base64::engine::general_purpose::STANDARD.encode(key.public());
    let os = std::env::consts::OS;
    let version = env!("CARGO_PKG_VERSION");
    let rt = runtime();
    let (enrolment, applied) = rt.block_on(async {
        let (cloud_url, relay_url, issued) = if let Some(file) = env_file {
            let env = parse_env_file(file);
            let need = |k: &str| {
                env.get(k).cloned().unwrap_or_else(|| {
                    fail(Exit::Usage, format!("{} has no `{k}`", file.display()))
                })
            };
            let (cloud_url, relay_url, join_token) = (
                need("ORRERY_CLOUD_URL"),
                need("ORRERY_RELAY_URL"),
                need("ORRERY_JOIN_TOKEN"),
            );
            let issued = Cloud::new(&cloud_url)
                .instance_join(&join_token, &public_key, Some(os), Some(version))
                .await
                .unwrap_or_else(|e| cloud_failed(&e));
            (cloud_url, relay_url, issued)
        } else {
            let Some(relay) = relay else {
                fail_with(
                    Exit::Usage,
                    &Report::failure("join which relay?")
                        .step(
                            "pair with a device code",
                            "orrery node join https://<relay>",
                        )
                        .step(
                            "a cloud instance",
                            "orrery node join --env-file /etc/orrery/join.env",
                        ),
                );
            };
            let cloud_url = cloud_of(relay, cloud).await;
            let api = Cloud::new(&cloud_url);
            let name = name.map_or_else(host_name, str::to_owned);
            let start = api
                .pair_start("node", &name, Some(os), Some(&public_key))
                .await
                .unwrap_or_else(|e| cloud_failed(&e));
            let issued = pair(&api, cli, start, &format!("`{name}`")).await;
            (cloud_url, relay.trim().to_owned(), issued)
        };
        let Some(machine_id) = issued.machine_id.clone() else {
            fail(
                Exit::Kernel,
                "the cloud issued a token without a machine id",
            );
        };
        let enrolment = NodeCloud {
            cloud_url,
            relay_url,
            machine_id,
            account_id: issued.account_id.clone(),
            token: issued.access_token,
        };
        let api = Cloud::new(&enrolment.cloud_url);
        let _ = api
            .register(
                &enrolment.token,
                &serde_json::json!({ "os": os, "node_version": version }),
            )
            .await;
        let applied = fetch_config(&api, &enrolment.token, &dir).await;
        (enrolment, applied)
    });
    write_json(&node_cloud_file(&dir), &enrolment).unwrap_or_else(|e| fail(Exit::Kernel, e));

    if cli.json {
        println!(
            "{}",
            serde_json::json!({
                "machine_id": enrolment.machine_id,
                "relay_url": enrolment.relay_url,
                "cloud_url": enrolment.cloud_url,
                "config": applied.as_ref().ok(),
                "config_error": applied.as_ref().err(),
                "local_changes": applied.as_ref().map(local_changes).unwrap_or_default(),
            })
        );
    }
    let mut report = Report::success(format!("joined as machine {}", enrolment.machine_id));
    let offered = applied.as_ref().map(local_changes).unwrap_or_default();
    if !offered.is_empty() {
        // The import (platform decision 0012 §2): offered in Cloud, never
        // sent before the person confirms there.
        report = report.note(format!(
            "this machine has {} setting(s) Orrery Cloud does not hold the same ({}); the node \
             offers them in Cloud when it runs, to sync or to replace with Cloud's",
            offered.len(),
            offered
                .iter()
                .filter_map(|c| c["key"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    match &applied {
        Ok(a) if !a.written.is_empty() || !a.kept_local.is_empty() => {
            report = report.note(format!(
                "configuration from the cloud: {} key(s) written to ~/.orrery/config.toml{}",
                a.written.len(),
                if a.kept_local.is_empty() {
                    String::new()
                } else {
                    format!("; kept what you typed here for {}", a.kept_local.join(", "))
                }
            ));
        }
        Ok(_) => {}
        Err(e) => {
            report = report.note(format!(
                "the configuration was not fetched yet ({e}); the node fetches it when it runs"
            ));
        }
    }
    // A cloud instance's join file: the instance has nobody to type the next
    // command, so joining also starts the node and installs it to start at
    // every boot (cloud-init runs this one line).
    if env_file.is_some() && crate::cmd::node::running(&dir).is_none() {
        report.eprint();
        let workspaces = dir.join("workspaces");
        let _ = std::fs::create_dir_all(&workspaces);
        crate::cmd::node::up_with(
            cli,
            true,
            vec![
                "--workspace".to_owned(),
                workspaces.display().to_string(),
                "node".to_owned(),
                "up".to_owned(),
            ],
        );
    }
    report = if crate::cmd::node::running(&dir).is_some() {
        report.step(
            "restart the node so it dials the relay",
            "orrery node down && orrery node up",
        )
    } else {
        report.step(
            "start the node; it dials the relay",
            "orrery node up --install",
        )
    };
    report.eprint();
    Exit::Ok.exit()
}

/// `orrery login`.
pub fn login(cli: &Cli, relay: &str, cloud: Option<&str>, name: Option<&str>) -> ! {
    let rt = runtime();
    let saved = rt.block_on(async {
        let cloud_url = cloud_of(relay, cloud).await;
        let api = Cloud::new(&cloud_url);
        let name = name.map_or_else(|| format!("orrery CLI on {}", host_name()), str::to_owned);
        let start = api
            .pair_start("client", &name, Some(std::env::consts::OS), None)
            .await
            .unwrap_or_else(|e| cloud_failed(&e));
        let issued = pair(&api, cli, start, "this terminal").await;
        ClientCloud {
            cloud_url,
            relay_url: relay.trim().to_owned(),
            token: issued.access_token,
            account_id: issued.account_id,
        }
    });
    let path = client_file().unwrap_or_else(|| {
        fail(
            Exit::Usage,
            "no home directory to keep the sign-in in (set HOME or USERPROFILE)",
        )
    });
    write_json(&path, &saved).unwrap_or_else(|e| fail(Exit::Kernel, e));
    if cli.json {
        println!(
            "{}",
            serde_json::json!({ "signed_in": true, "cloud_url": saved.cloud_url, "relay_url": saved.relay_url })
        );
    }
    Report::success("signed in to Orrery Cloud")
        .step("see your machines", "orrery machines")
        .step(
            "attach to a session on one",
            "orrery attach <machine>/<session>",
        )
        .eprint();
    Exit::Ok.exit()
}

/// `orrery logout`.
pub fn logout() -> ! {
    if let Some(path) = client_file()
        && path.is_file()
    {
        let _ = std::fs::remove_file(&path);
        Report::success("signed out; revoke the token in the web app to end it there too").eprint();
    } else {
        Report::success("not signed in").eprint();
    }
    Exit::Ok.exit()
}

fn signed_in() -> ClientCloud {
    client_login().unwrap_or_else(|| {
        fail_with(
            Exit::Usage,
            &Report::failure("not signed in to Orrery Cloud")
                .step("sign in", "orrery login https://<relay>"),
        )
    })
}

fn person_call(e: &CloudError) -> ! {
    if e.is_unauthorized() {
        let why = if e.code() == Some("token_expired") {
            "token expired: this terminal's Orrery Cloud sign-in went unused for 30 days"
        } else {
            "Orrery Cloud refused this terminal's token (revoked or expired)"
        };
        fail_with(
            Exit::Usage,
            &Report::failure(why).step("sign in again", "orrery login https://<relay>"),
        );
    }
    cloud_failed(e)
}

/// The machines on the account, as `GET /machines` answers.
pub async fn list_machines(login: &ClientCloud) -> Result<serde_json::Value, CloudError> {
    Cloud::new(&login.cloud_url).machines(&login.token).await
}

/// The machine `name` names: its id, or its name (any case).
///
/// # Errors
///
/// None found, or more than one, in words that say what to do.
pub fn pick_machine(machines: &serde_json::Value, name: &str) -> Result<serde_json::Value, String> {
    let all = machines["machines"].as_array().cloned().unwrap_or_default();
    if let Some(m) = all.iter().find(|m| m["id"].as_str() == Some(name)) {
        return Ok(m.clone());
    }
    let named: Vec<&serde_json::Value> = all
        .iter()
        .filter(|m| {
            m["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .collect();
    match named.as_slice() {
        [one] => Ok((*one).clone()),
        [] => Err(format!(
            "no machine called `{name}` on your account; `orrery machines` lists them"
        )),
        _ => Err(format!(
            "{} machines are called `{name}`; name one by its id (`orrery machines`)",
            named.len()
        )),
    }
}

/// `orrery machines`.
pub fn machines(cli: &Cli) -> ! {
    let login = signed_in();
    let body = runtime()
        .block_on(list_machines(&login))
        .unwrap_or_else(|e| person_call(&e));
    if cli.json {
        println!("{body}");
        Exit::Ok.exit()
    }
    let rows = body["machines"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        Report::success("no machines on your account yet")
            .step("enrol this one", "orrery node join https://<relay>")
            .eprint();
        Exit::Ok.exit()
    }
    println!(
        "{:<24} {:<8} {:<8} {:>8}  ID",
        "NAME", "PRESENCE", "OS", "ACTIVE"
    );
    for m in rows {
        println!(
            "{:<24} {:<8} {:<8} {:>8}  {}",
            m["name"].as_str().unwrap_or("?"),
            m["presence"].as_str().unwrap_or("?"),
            m["os"].as_str().unwrap_or("-"),
            m["active_sessions"].as_i64().unwrap_or(0),
            m["id"].as_str().unwrap_or("?"),
        );
    }
    Exit::Ok.exit()
}

/// `orrery sessions`.
pub fn sessions(cli: &Cli) -> ! {
    let login = signed_in();
    let (body, machines) = runtime().block_on(async {
        let api = Cloud::new(&login.cloud_url);
        let body = api
            .sessions(&login.token)
            .await
            .unwrap_or_else(|e| person_call(&e));
        let machines = api.machines(&login.token).await.unwrap_or_default();
        (body, machines)
    });
    if cli.json {
        println!("{body}");
        Exit::Ok.exit()
    }
    let rows = body["sessions"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        Report::success("no sessions on your machines").eprint();
        Exit::Ok.exit()
    }
    let name_of = |id: &str| {
        machines["machines"]
            .as_array()
            .and_then(|all| all.iter().find(|m| m["id"].as_str() == Some(id)))
            .and_then(|m| m["name"].as_str())
            .unwrap_or(id)
            .to_owned()
    };
    println!("{:<20} {:<38} {:<8} TITLE", "MACHINE", "SESSION", "STATE");
    for s in rows {
        let state = if s["needs_you"].as_bool() == Some(true) {
            "needs"
        } else {
            s["state"].as_str().unwrap_or("?")
        };
        println!(
            "{:<20} {:<38} {:<8} {}",
            name_of(s["machine_id"].as_str().unwrap_or("?")),
            s["id"].as_str().unwrap_or("?"),
            state,
            s["title"].as_str().unwrap_or(""),
        );
    }
    Exit::Ok.exit()
}

// ---------------------------------------------------------------- the daemon

/// What a joined node runs beside its listeners; dropping it stops them.
pub struct Joined {
    _link: orrery_relay::link::Link,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Joined {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// Sign in with the node's key over the control plane's challenge; the
/// token it answers with (the held one while valid, else its replacement) is
/// saved. A control plane without challenges gets the pre-nonce signature.
async fn reauth(cloud: &Cloud, key: &NodeKey, dir: &Path, machine_id: &str) -> Option<String> {
    let current = node_cloud(dir).map(|saved| saved.token);
    let nonce = match cloud.node_auth_challenge().await {
        Ok(challenge) => challenge.map(|c| c.nonce),
        Err(e) => {
            tracing::warn!(error = %e, "the node could not get a sign-in challenge; it tries again");
            return None;
        }
    };
    let ts = unix_now();
    let message = match &nonce {
        Some(nonce) => orrery_relay::node_auth_message(nonce, machine_id, ts),
        None => format!("orrery-node-auth:{machine_id}:{ts}"),
    };
    let sig = base64::engine::general_purpose::STANDARD.encode(key.sign(message.as_bytes()));
    match cloud
        .node_auth(machine_id, ts, nonce.as_deref(), &sig, current.as_deref())
        .await
    {
        Ok(issued) => {
            if let Some(mut saved) = node_cloud(dir)
                && saved.token != issued.access_token
            {
                saved.token.clone_from(&issued.access_token);
                let _ = write_json(&node_cloud_file(dir), &saved);
            }
            Some(issued.access_token)
        }
        Err(e) if e.code() == Some("clock_skew") => {
            tracing::warn!(error = %e, "the node could not sign in: check the machine clock");
            None
        }
        Err(e) => {
            tracing::warn!(error = %e, "the node could not renew its token; pair again with `orrery node join`");
            None
        }
    }
}

/// Start the relay link, the heartbeat and the config refresh, when this
/// node has joined. Call it on the node's runtime.
#[must_use]
pub fn start(
    dir: &Path,
    sessions: Arc<Sessions>,
    tick: Duration,
    extensions: Vec<ExtensionReport>,
    install: NodeInstall,
) -> Option<Joined> {
    let enrolment = node_cloud(dir)?;
    let key = match NodeKey::load_or_create(dir) {
        Ok(key) => Arc::new(key),
        Err(e) => {
            tracing::warn!(error = %e, "joined, but the node key is unreadable: not dialling the relay");
            return None;
        }
    };
    let cloud = Cloud::new(&enrolment.cloud_url);
    let token = Arc::new(Mutex::new(enrolment.token.clone()));
    let fetch_now = Arc::new(tokio::sync::Notify::new());
    let commands_now = Arc::new(tokio::sync::Notify::new());
    // The delivered keys this machine's own layer overrides, as the last
    // fetch found them: the heartbeat carries them.
    let overrides: Arc<Mutex<Vec<String>>> = Arc::default();
    // This machine's local changes, as the last fetch found them.
    let changes: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
    let dir = dir.to_path_buf();
    let installs = Arc::new(Installs {
        node: install,
        extensions: Arc::new(Mutex::new(extensions)),
        running: Mutex::default(),
    });

    let renew = {
        let (cloud, key, dir, machine) = (
            cloud.clone(),
            Arc::clone(&key),
            dir.clone(),
            enrolment.machine_id.clone(),
        );
        Arc::new(move || {
            let (cloud, key, dir, machine) = (
                cloud.clone(),
                Arc::clone(&key),
                dir.clone(),
                machine.clone(),
            );
            Box::pin(async move { reauth(&cloud, &key, &dir, &machine).await })
                as std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send>>
        })
    };
    let link = orrery_relay::link::spawn(orrery_relay::link::LinkConfig {
        relay_url: enrolment.relay_url.clone(),
        machine_id: enrolment.machine_id.clone(),
        token: Arc::clone(&token),
        key: Arc::clone(&key),
        sessions: Arc::clone(&sessions),
        tick,
        reauth: Some(renew.clone()),
        on_hint: Some({
            let (fetch_now, commands_now) = (Arc::clone(&fetch_now), Arc::clone(&commands_now));
            Arc::new(move |what: &str| match what {
                "config" => fetch_now.notify_one(),
                "commands" => commands_now.notify_one(),
                _ => {}
            })
        }),
        // A client attaching before the node holds its session is told
        // what the node is doing about it (relay `link::open_channel`).
        pending: Some(Arc::new(|id: &str| {
            crate::cmd::node_limits::starting().state(id)
        })),
        backoff: Duration::from_secs(1),
    });

    // Moving sessions between machines (platform decision 0014).
    #[cfg(feature = "cloud")]
    let handoffs = crate::cmd::handoff::spawn(
        &enrolment.cloud_url,
        Arc::clone(&token),
        dir.clone(),
        Arc::clone(&sessions),
    );
    let commands = {
        let (cloud, token, sessions, commands_now, installs) = (
            cloud.clone(),
            Arc::clone(&token),
            Arc::clone(&sessions),
            Arc::clone(&commands_now),
            Arc::clone(&installs),
        );
        tokio::spawn(async move {
            loop {
                let held = token.lock().expect("token").clone();
                run_commands(&cloud, &held, &sessions, &installs).await;
                tokio::select! {
                    () = tokio::time::sleep(CONFIG_REFRESH) => {}
                    () = commands_now.notified() => {}
                }
            }
        })
    };
    let heartbeat = {
        let (cloud, token, renew) = (cloud.clone(), Arc::clone(&token), renew.clone());
        let commands_now = Arc::clone(&commands_now);
        let inventory = Arc::clone(&installs.extensions);
        let overrides = Arc::clone(&overrides);
        let changes = Arc::clone(&changes);
        tokio::spawn(async move {
            // Every HEARTBEAT, and at once when a session's state changes
            // (a consent opens: the machine shows `needs` now, not in 30 s)
            // or what this machine overrides does.
            type Sent = (
                Vec<SessionReport>,
                Vec<String>,
                Vec<serde_json::Value>,
                std::time::Instant,
            );
            let mut sent: Option<Sent> = None;
            let mut seen: Option<std::collections::HashMap<String, (String, bool)>> = None;
            loop {
                // A session that moved away is the other machine's to report (decision 0014).
                let list: Vec<_> = sessions
                    .list()
                    .into_iter()
                    .filter(|s| s.state != crate::cmd::node::MOVED_STATE)
                    .collect();
                let reports = session_reports(&list);
                let activity = crate::cmd::node_sessions::activity();
                activity.retain(&list.iter().map(|s| s.id.as_str()).collect::<Vec<_>>());
                for r in &reports {
                    activity.note_waiting(&r.id, r.needs_you);
                }
                let held = token.lock().expect("token").clone();
                // What a diagnosis asked to push (decision 0009 §5), even
                // with someone attached: it needs the person.
                for (id, kind) in activity.take_notices() {
                    if !activity.may_push(&id, kind, false) {
                        continue;
                    }
                    tracing::info!(session = %id, kind, "push (diagnosis)");
                    if let Err(e) = cloud.notify(&held, &id, kind).await {
                        tracing::debug!(error = %e, "notify failed");
                    }
                }
                if let Some(before) = &seen {
                    for (info, report) in list.iter().zip(&reports) {
                        if let Some(kind) = notice(before.get(&report.id), report, info.clients)
                            && activity.may_push(&report.id, kind, true)
                        {
                            tracing::info!(session = %report.id, kind, "push");
                            if let Err(e) = cloud.notify(&held, &report.id, kind).await {
                                tracing::debug!(error = %e, "notify failed");
                            }
                        }
                    }
                }
                seen = Some(
                    reports
                        .iter()
                        .map(|r| (r.id.clone(), (r.state.clone(), r.needs_you)))
                        .collect(),
                );
                let overridden = overrides.lock().expect("overrides").clone();
                let local = changes.lock().expect("changes").clone();
                let due = sent.as_ref().is_none_or(|(last, over, ch, at)| {
                    *last != reports
                        || *over != overridden
                        || *ch != local
                        || at.elapsed() >= HEARTBEAT
                });
                if due {
                    // The numbers ride along, but only a change of state
                    // makes a heartbeat early (CPU moves every sample).
                    let full = with_activity(reports.clone(), activity);
                    let extensions = inventory.lock().expect("inventory").clone();
                    let answered = cloud
                        .heartbeat(&held, &full, &extensions, &overridden, &local)
                        .await;
                    // A node that missed a hint learns from the heartbeat's answer.
                    if let Ok(answer) = &answered
                        && pending(&answer["pending_commands"])
                    {
                        commands_now.notify_one();
                    }
                    if let Err(e) = &answered {
                        if e.is_unauthorized() {
                            if let Some(fresh) = renew().await {
                                *token.lock().expect("token") = fresh;
                            }
                        } else {
                            tracing::debug!(error = %e, "heartbeat failed");
                        }
                    }
                    // A failed one is tried again at the next beat, not every tick.
                    sent = Some((reports, overridden, local, std::time::Instant::now()));
                }
                tokio::time::sleep(CHANGE_TICK).await;
            }
        })
    };
    // Session replication (platform decision 0013): the `cloud` feature's.
    #[cfg(feature = "cloud")]
    let replication =
        crate::cmd::cloud_sync::spawn(&enrolment.cloud_url, Arc::clone(&token), dir.clone());
    let config = {
        let (token, fetch_now) = (Arc::clone(&token), Arc::clone(&fetch_now));
        tokio::spawn(async move {
            let file = user_config_file().map_or_else(
                || "~/.orrery/config.toml".to_owned(),
                |f| f.display().to_string(),
            );
            loop {
                let held = token.lock().expect("token").clone();
                match fetch_config(&cloud, &held, &dir).await {
                    Ok(applied) => {
                        if !applied.written.is_empty() || !applied.removed.is_empty() {
                            tracing::info!(
                                written = applied.written.len(),
                                removed = applied.removed.len(),
                                "configuration from the cloud applied; new sessions use it"
                            );
                        }
                        *changes.lock().expect("changes") = local_changes(&applied);
                        let now = overridden(&applied);
                        let mut held = overrides.lock().expect("overrides");
                        if let Some(line) = override_notice(&held, &now, &file) {
                            if now.is_empty() {
                                tracing::info!("{line}");
                            } else {
                                tracing::warn!("{line}");
                            }
                        }
                        *held = now;
                    }
                    Err(e) => tracing::debug!(error = %e, "config fetch failed"),
                }
                // Until the refresh, a hint, or the file edited here.
                let stamp = user_config_stamp();
                let refresh = tokio::time::sleep(CONFIG_REFRESH);
                tokio::pin!(refresh);
                loop {
                    tokio::select! {
                        () = &mut refresh => break,
                        () = fetch_now.notified() => break,
                        () = tokio::time::sleep(LOCAL_TICK) => {
                            if user_config_stamp() != stamp {
                                tracing::debug!("config.toml changed here; fetching the cloud's again");
                                break;
                            }
                        }
                    }
                }
            }
        })
    };
    #[cfg_attr(not(feature = "cloud"), allow(unused_mut))]
    let mut tasks = vec![heartbeat, config, commands];
    #[cfg(feature = "cloud")]
    tasks.push(replication);
    #[cfg(feature = "cloud")]
    tasks.push(handoffs);
    Some(Joined { _link: link, tasks })
}

/// How an `install_extension` runs on this node: this binary, with the
/// global flags the node itself runs with, so the install lands in the layers
/// the node reads.
#[derive(Clone, Debug)]
pub struct NodeInstall {
    /// This `orrery` binary.
    pub exe: PathBuf,
    /// The node's workspace (the install's working directory, and where the
    /// inventory is read again).
    pub workspace: PathBuf,
    /// `--state-dir`, when the node has one.
    pub state_dir: Option<PathBuf>,
    /// `--profile`, when the node has one.
    pub profile: Option<String>,
}

impl NodeInstall {
    /// From the node's own flags.
    #[must_use]
    pub fn of(cli: &Cli) -> Self {
        Self {
            exe: std::env::current_exe().unwrap_or_else(|_| PathBuf::from("orrery")),
            workspace: cli
                .workspace
                .clone()
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from(".")),
            state_dir: cli.state_dir.clone(),
            profile: cli.profile.clone(),
        }
    }

    /// `orrery [--workspace W] [--state-dir S] [--profile P] install <source>`.
    /// No `--yes`: nothing is granted without the person on the machine
    /// (platform invariant 3); requests are denied by default, as for any
    /// `orrery install` without a terminal, and the output says how to grant
    /// them.
    #[must_use]
    pub fn args(&self, source: &str) -> Vec<String> {
        let mut out = vec![
            "--workspace".to_owned(),
            self.workspace.display().to_string(),
        ];
        if let Some(s) = &self.state_dir {
            out.extend(["--state-dir".to_owned(), s.display().to_string()]);
        }
        if let Some(p) = &self.profile {
            out.extend(["--profile".to_owned(), p.clone()]);
        }
        out.extend(["install".to_owned(), source.to_owned()]);
        out
    }
}

/// The node's installs: how to run one, the inventory its heartbeat sends,
/// and the commands running now.
pub struct Installs {
    node: NodeInstall,
    extensions: Arc<Mutex<Vec<ExtensionReport>>>,
    running: Mutex<std::collections::HashSet<String>>,
}

/// How long an install may run on the node (the cloud calls it failed after
/// 15 minutes).
const INSTALL_LIMIT: Duration = Duration::from_secs(14 * 60);

/// A line of `orrery install`'s output, without colour codes.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(ch);
    }
    out.trim_end().to_owned()
}

/// "Install from a source": run `orrery install <source>` here, post its
/// output as it comes, and acknowledge with the result and the inventory
/// after it. The command is marked running first, so it is not handed out
/// again.
async fn install_extension(
    cloud: Cloud,
    token: String,
    id: String,
    source: String,
    installs: Arc<Installs>,
) {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};

    let args = installs.node.args(&source);
    if let Err(e) = cloud
        .node_progress(&token, &id, &[format!("orrery install {source}")])
        .await
    {
        tracing::warn!(command = %id, error = %e, "could not mark the install started");
    }
    tracing::info!(command = %id, %source, "install from the cloud");
    let mut cmd = orrery_ext_api::proc::tokio_command(&installs.node.exe);
    cmd.args(&args)
        .current_dir(&installs.node.workspace)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let failed: Option<String> = match cmd.spawn() {
        Err(e) => Some(format!(
            "could not run `orrery install` on the machine: {e}"
        )),
        Ok(mut child) => {
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(bool, String)>();
            if let Some(out) = child.stdout.take() {
                let tx = tx.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(out).lines();
                    while let Ok(Some(l)) = lines.next_line().await {
                        let _ = tx.send((false, plain(&l)));
                    }
                });
            }
            if let Some(err) = child.stderr.take() {
                let tx = tx.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(err).lines();
                    while let Ok(Some(l)) = lines.next_line().await {
                        let _ = tx.send((true, plain(&l)));
                    }
                });
            }
            drop(tx);
            // The output, posted in batches; stderr kept for the reason.
            let forward = async {
                let mut errors: Vec<String> = Vec::new();
                let mut batch: Vec<String> = Vec::new();
                loop {
                    tokio::select! {
                        line = rx.recv() => match line {
                            Some((is_err, l)) => {
                                if l.trim().is_empty() {
                                    continue;
                                }
                                if is_err {
                                    errors.push(l.clone());
                                }
                                batch.push(l);
                            }
                            None => break,
                        },
                        () = tokio::time::sleep(Duration::from_millis(300)), if !batch.is_empty() => {
                            let _ = cloud.node_progress(&token, &id, &batch).await;
                            batch.clear();
                        }
                    }
                }
                if !batch.is_empty() {
                    let _ = cloud.node_progress(&token, &id, &batch).await;
                }
                errors
            };
            match tokio::time::timeout(INSTALL_LIMIT, async { tokio::join!(child.wait(), forward) })
                .await
            {
                Err(_) => Some(format!(
                    "`orrery install {source}` ran past {} minutes and was stopped",
                    INSTALL_LIMIT.as_secs() / 60
                )),
                Ok((Err(e), _)) => Some(format!("`orrery install` did not finish: {e}")),
                Ok((Ok(status), _)) if status.success() => None,
                Ok((Ok(status), errors)) => {
                    let why = errors
                        .iter()
                        .rev()
                        .take(6)
                        .rev()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n");
                    Some(if why.is_empty() {
                        format!("`orrery install {source}` failed ({status})")
                    } else {
                        why
                    })
                }
            }
        }
    };
    // What the node has now, for the ack and every heartbeat after it.
    let (workspace, profile) = (
        installs.node.workspace.clone(),
        installs.node.profile.clone(),
    );
    let now = tokio::task::spawn_blocking(move || {
        crate::cmd::ext::inventory_at(&workspace, profile.as_deref())
    })
    .await
    .unwrap_or_default();
    if !now.is_empty() {
        *installs.extensions.lock().expect("inventory") = now.clone();
    }
    if let Err(e) = cloud
        .node_ack_install(&token, &id, failed.as_deref(), &now)
        .await
    {
        tracing::warn!(command = %id, error = %e, "could not acknowledge an install");
    }
    installs.running.lock().expect("installs").remove(&id);
}

/// Whether a heartbeat's `pending_commands` says there is work: a count, or
/// a list.
fn pending(v: &serde_json::Value) -> bool {
    v.as_u64().is_some_and(|n| n > 0) || v.as_array().is_some_and(|a| !a.is_empty())
}

/// Do what the control plane queued (platform plan 07, harness decision
/// 0046 §2): `start_session` is `sessions.new` under the id the cloud gave
/// it, `stop_session` is `sessions.end`. Each is acknowledged, with the
/// reason when it failed.
pub async fn run_commands(
    cloud: &Cloud,
    token: &str,
    sessions: &Arc<Sessions>,
    installs: &Arc<Installs>,
) {
    let list = match cloud.node_commands(token).await {
        Ok(list) => list,
        Err(e) => {
            tracing::debug!(error = %e, "could not fetch the node's commands");
            return;
        }
    };
    for c in list["commands"].as_array().cloned().unwrap_or_default() {
        let Some(id) = c["id"].as_str() else { continue };
        let session = c["session_id"].as_str().map(str::to_owned);
        let text = |k: &str| {
            c["args"][k]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let failed: Option<String> = match c["kind"].as_str() {
            Some("start_session") => {
                let spec = orrery_transport::node::NewSession {
                    session,
                    repo: text("repo"),
                    branch: text("branch"),
                    // The profile Cloud's picker named (decision 0061 §4):
                    // `sessions.new`'s `agent` is the profile the node runs.
                    agent: text("profile"),
                    prompt: c["prompt"].as_str().map(str::to_owned),
                };
                // Until it is in the table, an early attach is told this.
                let id = spec.session.clone();
                if let Some(id) = &id {
                    crate::cmd::node_limits::starting()
                        .begin(id, "its start was fetched; starting it");
                }
                let failed = sessions.start(spec).await.err();
                if let Some(id) = &id {
                    match &failed {
                        Some(why) => crate::cmd::node_limits::starting().fail(id, why),
                        None => crate::cmd::node_limits::starting().done(id),
                    }
                }
                failed
            }
            Some("logs") => {
                // The lines after `since`, the container's `serve` stderr read first.
                let Some(s) = session else {
                    let _ = cloud
                        .node_ack(token, id, Some("logs names no session"))
                        .await;
                    continue;
                };
                let activity = crate::cmd::node_sessions::activity();
                if let Some(read) = activity.refresh(&s) {
                    let _ = tokio::time::timeout(Duration::from_secs(5), read).await;
                }
                let since = c["args"]["since"].as_u64();
                match activity.lines_since(&s, since) {
                    Some(lines) => {
                        let lines = serde_json::to_value(lines).unwrap_or_default();
                        if let Err(e) = cloud.node_ack_logs(token, id, &lines).await {
                            tracing::warn!(command = id, error = %e, "could not send a session's log");
                        }
                        continue;
                    }
                    None => Some(format!("this node holds no session `{s}`")),
                }
            }
            Some("install_extension") => match text("source") {
                None => Some("install_extension names no source".to_owned()),
                // Never an option to `orrery install` (the cloud refuses one too).
                Some(source) if source.starts_with('-') => Some(format!(
                    "`{source}` is not a source: a path, a git URL or a registry name"
                )),
                Some(source) => {
                    // Fetched again while it runs (a hint, a heartbeat): run it once.
                    if installs
                        .running
                        .lock()
                        .expect("installs")
                        .insert(id.to_owned())
                    {
                        tokio::spawn(install_extension(
                            cloud.clone(),
                            token.to_owned(),
                            id.to_owned(),
                            source,
                            Arc::clone(installs),
                        ));
                    }
                    continue;
                }
            },
            Some("stop_session") => match session {
                Some(s) => sessions.end(&s).err(),
                None => Some("stop_session names no session".to_owned()),
            },
            Some("restart") => {
                // Acknowledged first: the node is gone a moment later.
                if let Err(e) = cloud.node_ack(token, id, None).await {
                    tracing::warn!(command = id, error = %e, "could not acknowledge the restart");
                }
                if !crate::cmd::node::request_restart(sessions) {
                    tracing::warn!(
                        "asked to restart, but this node cannot be stopped over the wire"
                    );
                }
                return;
            }
            Some(other) => Some(format!(
                "`{other}` is not something this node does; update it (`orrery update`) or restart it on the machine (`orrery node down && orrery node up`)"
            )),
            None => Some("a command with no kind".to_owned()),
        };
        if let Err(e) = cloud.node_ack(token, id, failed.as_deref()).await {
            tracing::warn!(command = id, error = %e, "could not acknowledge a command");
        }
    }
}

/// The sessions of a heartbeat: what each is doing, read off its frames
/// (`running`, `waiting`, `done`, `failed`, `idle`), whether it waits for
/// the person, and what it has cost and how full its context is.
#[must_use]
pub fn session_reports(list: &[orrery_transport::node::SessionInfo]) -> Vec<SessionReport> {
    list.iter()
        .map(|s| SessionReport {
            id: s.id.clone(),
            title: s
                .repo
                .as_ref()
                .map(|r| format!("{} · {}", r.repo, r.branch))
                .or_else(|| s.label.clone()),
            repo: s.repo.as_ref().map(|r| r.repo.clone()),
            branch: s.repo.as_ref().map(|r| r.branch.clone()),
            state: if s.state.is_empty() {
                "idle".to_owned()
            } else {
                s.state.clone()
            },
            needs_you: s.needs_you,
            tokens: None,
            cost_usd: s.cost_usd,
            ctx_pct: s.ctx_pct,
            metrics: None,
            unsynced: crate::cmd::cloud_sync::unsynced(&s.id),
        })
        .collect()
}

/// The heartbeat's sessions with what [`Activity`](crate::cmd::node_sessions::Activity)
/// counted for each: tokens, cost, turns, times, CPU and memory, last error.
#[must_use]
pub fn with_activity(
    mut reports: Vec<SessionReport>,
    activity: &crate::cmd::node_sessions::Activity,
) -> Vec<SessionReport> {
    for r in &mut reports {
        if let Some((tokens, cost, metrics)) = activity.report(&r.id) {
            r.tokens = Some(tokens);
            r.cost_usd = cost.or(r.cost_usd);
            r.metrics = Some(metrics);
        }
    }
    reports
}

/// Whether a session's change is worth a push to the person's devices, when
/// nobody is attached to it: it started to wait for them (`needs`), or a run
/// ended (`done`, `failed`). `before` is what the last look saw (none: a new
/// session, seen idle).
#[must_use]
pub fn notice(
    before: Option<&(String, bool)>,
    now: &SessionReport,
    clients: usize,
) -> Option<&'static str> {
    if clients > 0 {
        return None;
    }
    let (state, needs) = before.map_or(("idle", false), |(s, n)| (s.as_str(), *n));
    if now.needs_you && !needs {
        return Some("needs");
    }
    match (state, now.state.as_str()) {
        ("running" | "waiting", "done") => Some("done"),
        (s, "failed") if s != "failed" => Some("failed"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Platform decision 0007 §4: a hand key wins, and the node says so once
    /// per change, by key name, with the way out.
    #[test]
    fn an_override_is_said_once_per_change_by_name_only() {
        let applied = orrery_config::cloud::Applied {
            written: vec!["providers.gemini.apiKey".into()],
            removed: Vec::new(),
            kept_local: vec!["providers.gemini.model".into(), "providers.default".into()],
            ..Default::default()
        };
        let now = overridden(&applied);
        assert_eq!(now, ["providers.default", "providers.gemini.model"]);
        let line = override_notice(&[], &now, "/h/.orrery/config.toml").expect("a change");
        assert!(
            line.contains("providers.default, providers.gemini.model"),
            "{line}"
        );
        assert!(line.contains("/h/.orrery/config.toml"), "{line}");
        assert!(
            line.contains("`orrery config unset providers.default`"),
            "{line}"
        );
        assert_eq!(
            override_notice(&now, &now, "f"),
            None,
            "the same set is not said again"
        );
        let cleared = override_notice(&now, &[], "f").expect("cleared");
        assert!(cleared.contains("no longer overrides"), "{cleared}");
        assert_eq!(override_notice(&[], &[], "f"), None);
    }

    #[test]
    fn a_heartbeat_carries_state_and_the_inventory() {
        let info = orrery_transport::node::SessionInfo {
            id: "s1".into(),
            label: Some("/w".into()),
            clients: 0,
            last_seq: Some(4),
            started_ms: 1,
            state: "waiting".into(),
            needs_you: true,
            cost_usd: Some(0.25),
            ctx_pct: Some(40),
            repo: None,
            default: false,
        };
        let reports = session_reports(&[info]);
        let body = orrery_relay::cloud::heartbeat_body(
            &reports,
            &[ExtensionReport {
                id: "git".into(),
                version: "0.1.0".into(),
                source: "builtin".into(),
            }],
            &["providers.default".to_owned()],
            &[
                serde_json::json!({ "key": "providers.default", "kind": "changed",
                "shown": "ollama", "secret": false, "origin": "hand" }),
            ],
        );
        assert_eq!(
            body,
            serde_json::json!({
                "sessions": [{ "id": "s1", "title": "/w", "state": "waiting", "needs_you": true,
                    "cost_usd": 0.25, "ctx_pct": 40 }],
                "extensions": [{ "id": "git", "version": "0.1.0", "source": "builtin" }],
                "overrides": ["providers.default"],
                "local_changes": [{ "key": "providers.default", "kind": "changed",
                    "shown": "ollama", "secret": false, "origin": "hand" }],
            })
        );
    }

    #[test]
    fn a_session_on_a_repo_reports_it() {
        let info = orrery_transport::node::SessionInfo {
            id: "s2".into(),
            label: None,
            clients: 1,
            last_seq: None,
            started_ms: 1,
            state: String::new(),
            needs_you: false,
            cost_usd: None,
            ctx_pct: None,
            repo: Some(orrery_transport::node::RepoInfo {
                repo: "https://github.com/k/o".into(),
                branch: "agent/s2".into(),
                workspace: "/w/s2".into(),
            }),
            default: false,
        };
        let body = serde_json::to_value(&session_reports(&[info])[0]).unwrap();
        assert_eq!(
            body,
            serde_json::json!({ "id": "s2", "title": "https://github.com/k/o · agent/s2",
                "repo": "https://github.com/k/o", "branch": "agent/s2", "state": "idle", "needs_you": false })
        );
    }

    #[test]
    fn nobody_watching_a_prompt_or_an_end_is_pushed() {
        let r = |state: &str, needs: bool| SessionReport {
            id: "s".into(),
            title: None,
            repo: None,
            branch: None,
            state: state.into(),
            needs_you: needs,
            tokens: None,
            cost_usd: None,
            ctx_pct: None,
            metrics: None,
            unsynced: None,
        };
        let was = |s: &str, n: bool| (s.to_owned(), n);
        assert_eq!(
            notice(Some(&was("running", false)), &r("waiting", true), 0),
            Some("needs")
        );
        assert_eq!(
            notice(Some(&was("running", false)), &r("waiting", true), 1),
            None,
            "someone is attached"
        );
        assert_eq!(
            notice(Some(&was("waiting", true)), &r("waiting", true), 0),
            None,
            "once"
        );
        assert_eq!(
            notice(Some(&was("running", false)), &r("done", false), 0),
            Some("done")
        );
        assert_eq!(
            notice(Some(&was("idle", false)), &r("done", false), 0),
            None
        );
        assert_eq!(
            notice(Some(&was("running", false)), &r("failed", false), 0),
            Some("failed")
        );
        assert_eq!(
            notice(None, &r("waiting", true), 0),
            Some("needs"),
            "a new session that waits"
        );
    }

    #[test]
    fn a_machine_is_picked_by_id_or_name() {
        let all = serde_json::json!({ "machines": [
            { "id": "m-1", "name": "Laptop" },
            { "id": "m-2", "name": "box" },
            { "id": "m-3", "name": "box" },
        ]});
        assert_eq!(pick_machine(&all, "laptop").unwrap()["id"], "m-1");
        assert_eq!(pick_machine(&all, "m-3").unwrap()["id"], "m-3");
        assert!(pick_machine(&all, "box").unwrap_err().contains("by its id"));
        assert!(
            pick_machine(&all, "nope")
                .unwrap_err()
                .contains("orrery machines")
        );
    }
    #[test]
    fn only_keys_cloud_keeps_are_offered_on_one_line() {
        use orrery_config::cloud::{Applied, Kind, LocalChange};
        let change = |key: &str, shown: &str| LocalChange {
            key: key.into(),
            kind: Kind::Added,
            shown: Some(shown.into()),
            secret: false,
            origin: "hand".into(),
        };
        let applied = Applied {
            local: vec![
                change("ui.theme", "dark"),
                change("notify.needs", "true"),
                change("providers.default", "ollama"),
                change("permissions.shell", "a\nb"),
                change("agents.x y", "z"),
                change("providers.long", &"x".repeat(2000)),
            ],
            ..Applied::default()
        };
        let out = local_changes(&applied);
        let keys: Vec<&str> = out.iter().filter_map(|c| c["key"].as_str()).collect();
        assert_eq!(
            keys,
            ["providers.default", "permissions.shell", "providers.long"]
        );
        assert_eq!(out[1]["shown"], "a b");
        assert_eq!(out[2]["shown"].as_str().unwrap().chars().count(), 1024);
    }

    /// Platform decision 0017: profiles, MCP servers and skills sync; a
    /// profile's literal `env` value does not.
    #[test]
    fn profiles_mcp_and_skills_sync_but_a_literal_env_does_not() {
        use orrery_config::cloud::{Applied, Kind, LocalChange};
        let change = |key: &str, shown: &str| LocalChange {
            key: key.into(),
            kind: Kind::Added,
            shown: Some(shown.into()),
            secret: false,
            origin: "hand".into(),
        };
        let applied = Applied {
            local: vec![
                change("profile.work.model", "m"),
                change("profile.work.env.GH", "$GH"),
                change("profile.work.env.REGION", "eu"),
                change("mcp_servers.jira.command", "jira-mcp"),
                change("skills.enabled", "true"),
                change("profiles.default", "work"),
                change("cloud.retention.days", "30"),
                change("cloud.token", "never-offered"),
                change("cloud.relay", "wss://x"),
            ],
            ..Applied::default()
        };
        let out = local_changes(&applied);
        let keys: Vec<&str> = out.iter().filter_map(|c| c["key"].as_str()).collect();
        assert_eq!(
            keys,
            [
                "profile.work.model",
                "profile.work.env.GH",
                "mcp_servers.jira.command",
                "skills.enabled",
                "profiles.default",
                "cloud.retention.days",
            ]
        );
    }
}

//! Acting on a selection in `/extensions` (decision 0107 §4 §5, 0100 §3 §4):
//! the intent `act` with `{ "do": "install" | "update" | "remove" | "load",
//! "ids": [...] }`, run as one batch.
//!
//! Install and update fetch and verify every extension first, then ask one
//! consent listing each one's asks (decision 0099 §6: nothing is installed or
//! run before it), then install what the person kept. Remove turns one of
//! Orrery's own off (`[extensions.<id>] enabled = false`, as `orrery remove`)
//! and deletes any other, keeping its `[extensions.<id>]` config. Load flips
//! `enabled`. Each step is the view's `batch`, republished as it moves; one
//! failure never stops the others.
//!
//! # Limits
//!
//! - Only a folder or zip in `[registry] extensionSources` and a `github:`
//!   release zip are fetched here; any other source (`npm:`, `crate:`, git)
//!   fails with `orrery install <id>` as its fix.
//! - Into the user layer only; `--to workspace` is the command's.
//! - The consent is the batch's: "install all", "choose which", or cancel.

use std::path::PathBuf;
use std::str::FromStr;

use orrery_registry::browse::Row;
use orrery_registry::{GrantDiff, Layout, Source, Target};
use serde::Serialize;
use serde_json::Value;

use crate::cmd::install;

/// What an act does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// `i`.
    Install,
    /// `u`.
    Update,
    /// `x`.
    Remove,
    /// `l`: load or unload.
    Load,
}

/// One act: what, on which ids, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Act {
    /// What.
    pub what: Do,
    /// The ids, each once.
    pub ids: Vec<String>,
}

const SHAPE: &str =
    r#"an act is { "do": "install" | "update" | "remove" | "load", "ids": ["<id>", ...] }"#;

impl Act {
    /// The intent's value.
    ///
    /// # Errors
    ///
    /// Not that shape, or no ids: the sentence names the shape.
    pub fn parse(value: &Value) -> Result<Self, String> {
        let what = match value.get("do").and_then(Value::as_str) {
            Some("install") => Do::Install,
            Some("update") => Do::Update,
            Some("remove") => Do::Remove,
            Some("load") => Do::Load,
            other => return Err(format!("`do` is {other:?}: {SHAPE}")),
        };
        let mut ids: Vec<String> = Vec::new();
        for id in value
            .get("ids")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            if !ids.iter().any(|i| i == id) {
                ids.push(id.to_owned());
            }
        }
        if ids.is_empty() {
            return Err(format!("no ids: {SHAPE}"));
        }
        Ok(Self { what, ids })
    }
}

/// One extension's line of the batch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    /// Its id.
    pub id: String,
    /// `download`, `verify`, `consent` or `install`.
    pub step: &'static str,
    /// `running`, `done` or `failed`.
    pub state: &'static str,
    /// Why it failed and what to do, when it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

/// The view's `batch`: a line per extension, and a summary once it ends.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Batch {
    /// In the act's order.
    pub items: Vec<Item>,
    /// `3 installed, 1 failed: see its fix`, once every item is done or failed.
    pub summary: Option<String>,
}

/// One extension's asks, for the consent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// Its id.
    pub id: String,
    /// The version fetched.
    pub version: String,
    /// What it asks for, one line each.
    pub grants: Vec<String>,
}

/// Where a batch acts.
#[derive(Clone, Debug)]
pub struct Env {
    /// The layers.
    pub layout: Layout,
    /// Where fetches are staged (`registry/batch/<id>`) and verified packages cached.
    pub state: PathBuf,
    /// `[registry] extensionSources`.
    pub sources: Vec<PathBuf>,
    /// Each id turned off, and the file whose `enabled = false` wins.
    pub off: Vec<(String, PathBuf)>,
}

impl Env {
    /// Where an act writes for `workspace`, as the TUI's `/extensions` and an
    /// editor's (`orrery acp`) both act: the user layer, `[registry]
    /// extensionSources` and what is turned off where, from `resolved`.
    #[must_use]
    pub fn of(
        user_dir: PathBuf,
        workspace: PathBuf,
        resolved: Option<&orrery_config::ResolvedConfig>,
    ) -> Env {
        let off = resolved
            .map(|r| {
                r.manifest
                    .disabled
                    .iter()
                    .filter_map(|d| {
                        let file = r
                            .values
                            .winner(&format!("extensions.{}.enabled", d.name))?
                            .origin
                            .file
                            .clone();
                        Some((d.name.to_string(), file))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Env {
            layout: Layout::new(user_dir.clone(), workspace),
            // shortcut: staged under the user directory, not `--state-dir`, as the list's cache is; pass the session's state directory when it carries one.
            state: user_dir,
            sources: resolved
                .and_then(|r| r.extension_sources().ok().flatten())
                .unwrap_or_default(),
            off,
        }
    }

    fn user_config(&self) -> PathBuf {
        self.layout
            .layer_root(Target::User)
            .join(orrery_config::CONFIG_FILE)
    }
}

/// The fix of an extension the person unticked or cancelled.
pub const DECLINED: &str = "declined at the consent; select it and act again to be asked again";

/// Run `act` over `rows` (the list as drawn). `consent` is asked once with
/// every fetched extension's asks and answers the ids to install (`Err`: no
/// one could be asked, and why); `publish` sees the batch after every move.
pub fn run(
    env: &Env,
    act: &Act,
    rows: &[Row],
    consent: impl FnOnce(&[Ask]) -> Result<Vec<String>, String>,
    publish: &dyn Fn(&Batch),
) -> Batch {
    let first = match act.what {
        Do::Install | Do::Update => "download",
        Do::Remove | Do::Load => "install",
    };
    let mut batch = Batch {
        items: act
            .ids
            .iter()
            .map(|id| Item {
                id: id.clone(),
                step: first,
                state: "running",
                fix: None,
            })
            .collect(),
        summary: None,
    };
    publish(&batch);
    let row = |id: &str| rows.iter().find(|r| r.id == id);
    match act.what {
        Do::Remove | Do::Load => {
            for (i, id) in act.ids.iter().enumerate() {
                let done = if act.what == Do::Remove {
                    remove(env, id, row(id))
                } else {
                    toggle(env, id, row(id))
                };
                settle(&mut batch.items[i], done);
                publish(&batch);
            }
        }
        Do::Install | Do::Update => {
            let mut fetched: Vec<(usize, Fetched)> = Vec::new();
            for (i, id) in act.ids.iter().enumerate() {
                match fetch(env, act.what, id, row(id)) {
                    Ok(Some(f)) => {
                        batch.items[i].step = "verify";
                        publish(&batch);
                        match verify(id, f) {
                            Ok(f) => fetched.push((i, f)),
                            Err(fix) => settle(&mut batch.items[i], Err(fix)),
                        }
                    }
                    Ok(None) => settle(&mut batch.items[i], Ok(())),
                    Err(fix) => settle(&mut batch.items[i], Err(fix)),
                }
                publish(&batch);
            }
            if !fetched.is_empty() {
                for (i, _) in &fetched {
                    batch.items[*i].step = "consent";
                }
                publish(&batch);
                let asks: Vec<Ask> = fetched.iter().map(|(_, f)| f.ask.clone()).collect();
                let kept = consent(&asks);
                for (i, f) in &fetched {
                    let item = &mut batch.items[*i];
                    match &kept {
                        Ok(kept) if kept.contains(&f.ask.id) => {
                            item.step = "install";
                            publish(&batch);
                            let done = install::install_fetched(
                                &env.layout,
                                &env.state,
                                &f.dir,
                                &f.source,
                                &env.sources,
                            )
                            .map(|_| ())
                            .map_err(|e| format!("{e}; `orrery install {}` says more", f.ask.id));
                            settle(&mut batch.items[*i], done);
                        }
                        Ok(_) => settle(item, Err(DECLINED.to_owned())),
                        Err(why) => settle(item, Err(why.clone())),
                    }
                    publish(&batch);
                }
            }
            for (_, f) in &fetched {
                if let Some(staged) = &f.staged {
                    let _ = std::fs::remove_dir_all(staged);
                }
            }
        }
    }
    batch.summary = Some(summary(act.what, &batch.items));
    publish(&batch);
    batch
}

fn settle(item: &mut Item, done: Result<(), String>) {
    match done {
        Ok(()) => item.state = "done",
        Err(fix) => {
            item.state = "failed";
            item.fix = Some(fix);
        }
    }
}

/// `3 installed, 1 failed: see its fix`; the declined counted apart.
#[must_use]
pub fn summary(what: Do, items: &[Item]) -> String {
    let verb = match what {
        Do::Install => "installed",
        Do::Update => "updated",
        Do::Remove => "removed",
        Do::Load => "loaded or unloaded",
    };
    let done = items.iter().filter(|i| i.state == "done").count();
    let declined = items
        .iter()
        .filter(|i| i.fix.as_deref() == Some(DECLINED))
        .count();
    let failed = items.iter().filter(|i| i.state == "failed").count() - declined;
    let mut out = format!("{done} {verb}");
    if declined > 0 {
        out.push_str(&format!(", {declined} declined"));
    }
    match failed {
        0 => {}
        1 => out.push_str(", 1 failed: see its fix"),
        n => out.push_str(&format!(", {n} failed: see their fixes")),
    }
    // Nothing attaches by itself (decision 0108): say how, where it is needed.
    if done > 0 && what != Do::Remove {
        out.push_str(". ");
        out.push_str(ATTACH_HINT);
    }
    out
}

/// What attaches an installed, updated or turned-on extension to the session.
pub const ATTACH_HINT: &str = "Type /extensions reload to attach them.";

/// Whether the act left something to attach: an install, an update or a
/// turn-on that went through.
#[must_use]
pub fn installed_any(act: &Act, done: &Batch) -> bool {
    act.what != Do::Remove && done.items.iter().any(|i| i.state == "done")
}

/// What `/extensions reload` says: what changed, each by id, or that nothing
/// needed it.
#[must_use]
pub fn reload_report(done: Option<&orrery_harness::Reloaded>) -> String {
    let Some(done) = done.filter(|d| {
        !(d.attached.is_empty()
            && d.reloaded.is_empty()
            && d.detached.is_empty()
            && d.failed.is_empty())
    }) else {
        return "Every installed extension is attached; nothing to reload.
"
        .to_owned();
    };
    let mut lines = Vec::new();
    for (ids, what) in [
        (&done.attached, "Attached"),
        (&done.reloaded, "Restarted (updated)"),
        (&done.detached, "Detached"),
    ] {
        if !ids.is_empty() {
            lines.push(format!("{what}: {}.", ids.join(", ")));
        }
    }
    if !done.failed.is_empty() {
        lines.push(format!(
            "Did not start: {}. `orrery ext ps` says why; fix it and reload again.",
            done.failed.join(", ")
        ));
    }
    lines.join(
        "
",
    ) + "
"
}

/// A package on this machine, not yet installed.
struct Fetched {
    /// Its files.
    dir: PathBuf,
    /// Where it came from, recorded as `[extensions.<id>] source`.
    source: Source,
    /// A folder this batch made, removed when it ends.
    staged: Option<PathBuf>,
    /// Filled by [`verify`].
    ask: Ask,
}

/// Download (or find) one: `None` when there is nothing to fetch (it was
/// turned off and is turned back on).
fn fetch(env: &Env, what: Do, id: &str, row: Option<&Row>) -> Result<Option<Fetched>, String> {
    let installed = row.is_some_and(|r| r.installed);
    match what {
        Do::Install if installed => {
            // A bare install of one turned off turns it back on, as `orrery install` does.
            if let Some((_, file)) = env.off.iter().find(|(o, _)| o == id) {
                install::write_enabled(file, id, true).map_err(|e| e.to_string())?;
                return Ok(None);
            }
            return Err(format!(
                "`{id}` is installed already: `u` updates it, `x` removes it"
            ));
        }
        Do::Update if !installed => {
            return Err(format!("`{id}` is not installed: `i` installs it"));
        }
        Do::Update if row.is_some_and(|r| r.update.is_none()) => {
            return Err(format!(
                "`{id}` has no update in the list: `r` reads the list again"
            ));
        }
        _ => {}
    }
    let source = match orrery_registry::local::find(&env.sources, id) {
        Ok(path) if !env.sources.is_empty() => Source::Path { path },
        _ if install::is_builtin(id) => {
            install::builtin_source(id, None).map_err(|e| e.to_string())?
        }
        _ => {
            let listed = row.and_then(|r| r.source.as_deref()).ok_or_else(|| {
                format!(
                    "`{id}` is not in the list: `r` reads it again, or `orrery install <source>`"
                )
            })?;
            Source::from_str(listed).map_err(|e| format!("its list entry's source: {e}"))?
        }
    };
    let into = env.state.join("registry").join("batch").join(id);
    if into.exists() {
        std::fs::remove_dir_all(&into).map_err(|e| format!("{}: {e}", into.display()))?;
    }
    let ask = Ask {
        id: id.to_owned(),
        version: String::new(),
        grants: Vec::new(),
    };
    match &source {
        Source::Path { path } => {
            match orrery_registry::local::resolve(path).map_err(|e| e.to_string())? {
                orrery_registry::local::Local::Folder(dir) => Ok(Some(Fetched {
                    dir,
                    source,
                    staged: None,
                    ask,
                })),
                orrery_registry::local::Local::Zip(zip) => {
                    orrery_registry::local::stage_zip(
                        &zip,
                        &orrery_registry::github::this_target(),
                        &into,
                    )
                    .map_err(|e| e.to_string())?;
                    Ok(Some(Fetched {
                        dir: into.clone(),
                        source,
                        staged: Some(into),
                        ask,
                    }))
                }
            }
        }
        Source::GitHub { .. } => {
            let mut github = orrery_registry::GitHub::new(&install::Https);
            // The test seam `orrery install` reads too.
            if let Ok(api) = std::env::var("ORRERY_GITHUB_API") {
                github.api = api;
            }
            github.stage(&source, &into).map_err(|e| e.to_string())?;
            Ok(Some(Fetched {
                dir: into.clone(),
                source,
                staged: Some(into),
                ask,
            }))
        }
        // shortcut: npm, crates.io and git sources are not staged before the consent here; fetch them here when a listed extension uses one.
        other => Err(format!(
            "`{}` installs from the command line: orrery install {id}",
            other.label()
        )),
    }
}

/// Read what was fetched: its manifest is `id`'s, its program is there, and
/// what it asks for.
fn verify(id: &str, mut f: Fetched) -> Result<Fetched, String> {
    let m = orrery_ext_api::ExtensionManifest::from_path(
        f.dir.join(orrery_registry::install::MANIFEST_FILE),
    )
    .map_err(|e| format!("{e}; report it to its author"))?;
    if m.name.as_str() != id {
        return Err(format!(
            "the package is `{}`, not `{id}`: report it to its author",
            m.name
        ));
    }
    if matches!(f.source, Source::Path { .. }) {
        orrery_registry::local::check_folder(&f.dir, &m).map_err(|e| e.to_string())?;
    }
    f.ask.version = m.version.to_string();
    f.ask.grants = GrantDiff::fresh(m.name.clone(), m.version.clone(), &m.capabilities())
        .rows
        .iter()
        .map(orrery_registry::GrantRow::text)
        .collect();
    // Each mod's reach card, in the same consent (decision 0124 §11).
    for card in crate::cmd::install::reach_cards(&f.dir) {
        f.ask.grants.push(match card {
            Ok((head, lines)) => format!("{head}: {}", crate::cmd::install::one_line(&lines)),
            Err(why) => format!("refused at load: {why}"),
        });
    }
    Ok(f)
}

/// `x`: one of Orrery's own is turned off; any other is deleted, its config kept.
fn remove(env: &Env, id: &str, row: Option<&Row>) -> Result<(), String> {
    let elsewhere = env
        .layout
        .installed(id)
        .iter()
        .any(|(t, _)| *t != Target::User);
    let ours = row.is_some_and(|r| r.builtin)
        || install::ours_folder(&env.layout, id).is_some()
        || (install::is_builtin(id) && env.layout.installed(id).is_empty());
    if ours && !elsewhere {
        return turn_off(env, id);
    }
    install::remove_folder(&env.layout, id, None)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn turn_off(env: &Env, id: &str) -> Result<(), String> {
    if install::REQUIRED_SHIPPED.contains(&id) {
        return Err(format!(
            "`{id}` is the terminal client and stays on: install a replacement with the same id in a workspace to shadow it"
        ));
    }
    install::write_enabled(&env.user_config(), id, false)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// `l`: an unloaded one is turned on where it was turned off; a loaded one off.
fn toggle(env: &Env, id: &str, row: Option<&Row>) -> Result<(), String> {
    let Some(row) = row.filter(|r| r.installed) else {
        return Err(format!("`{id}` is not installed: `i` installs it"));
    };
    if row.loaded {
        return turn_off(env, id);
    }
    let file = env
        .off
        .iter()
        .find(|(o, _)| o == id)
        .map_or_else(|| env.user_config(), |(_, f)| f.clone());
    install::write_enabled(&file, id, true)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// What the consent says: each extension, its version and its asks.
#[must_use]
pub fn consent_text(asks: &[Ask]) -> String {
    let mut out = if asks.len() == 1 {
        "Install 1 extension? It asks for:".to_owned()
    } else {
        format!("Install {} extensions? They ask for:", asks.len())
    };
    for a in asks {
        let grants = if a.grants.is_empty() {
            "nothing".to_owned()
        } else {
            a.grants.join(" · ")
        };
        out.push_str(&format!("\n  {} {}: {grants}", a.id, a.version));
    }
    out
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::Path;

    use super::*;

    /// An extension folder as `pnpm orrery:build` lays one out: a program-only
    /// tools manifest and its program.
    fn package(sources: &Path, id: &str) {
        let dir = sources.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        for exe in ["", ".exe"] {
            std::fs::write(dir.join(format!("prog-{id}{exe}")), b"").unwrap();
        }
        std::fs::write(
            dir.join("orrery.toml"),
            format!(
                "[extension]\napi = \"orrery-ext/1\"\nname = \"{id}\"\nversion = \"0.1.0\"\n\
                 runtime = \"process\"\n\n[provides]\ntools = [\"t\"]\n\n[process]\n\
                 command = \"./prog-{id}\"\n\n[listing]\ntitle = \"Tools {id}\"\n"
            ),
        )
        .unwrap();
    }

    fn env(root: &Path) -> Env {
        let sources = root.join("sources");
        package(&sources, "alpha");
        package(&sources, "beta");
        Env {
            layout: Layout::new(root.join("home"), root.join("work")),
            state: root.join("state"),
            sources: vec![sources],
            off: Vec::new(),
        }
    }

    fn act(what: Do, ids: &[&str]) -> Act {
        Act {
            what,
            ids: ids.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// Every batch the view would have drawn.
    fn seen() -> RefCell<Vec<Batch>> {
        RefCell::new(Vec::new())
    }

    #[test]
    fn the_intent_value_parses_or_names_its_shape() {
        let a = Act::parse(&serde_json::json!({ "do": "update", "ids": ["git", "git", "jira"] }))
            .unwrap();
        assert_eq!(a, act(Do::Update, &["git", "jira"]));
        assert!(
            Act::parse(&serde_json::json!({ "do": "nuke", "ids": ["git"] }))
                .unwrap_err()
                .contains("\"do\": \"install\"")
        );
        assert!(Act::parse(&serde_json::json!({ "do": "load", "ids": [] })).is_err());
    }

    /// A mod's reach card, worked out from its files, is in the batch consent
    /// with what it requests (decision 0124 §11, audit #7).
    #[test]
    fn the_consent_lists_each_mods_reach_card() {
        let root = tempfile::tempdir().unwrap();
        let env = env(root.path());
        let dir = env.sources[0].join("board");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]
api = \"orrery-ext/2\"
name = \"board\"
version = \"0.1.0\"
runtime = \"none\"

             [listing]
title = \"Board\"

[surface.list]
path = \"./list.json\"
",
        )
        .unwrap();
        let surface = serde_json::json!({
            "place": "pane.right",
            "feeds": { "items": { "http": { "url": "https://api.example.com/items" }, "every": 60 } },
            "a2ui": { "version": "1.0", "createSurface": { "surfaceId": "list", "catalogId": orrery_proto::a2ui::CATALOG_ID,
                "components": [{ "id": "root", "component": "Text", "text": "items" }] } }
        });
        std::fs::write(dir.join("list.json"), surface.to_string()).unwrap();
        let asked = RefCell::new(Vec::new());
        run(
            &env,
            &act(Do::Install, &["board"]),
            &[],
            |asks| {
                asked.borrow_mut().extend(asks.to_vec());
                Err("cancelled".into())
            },
            &|_| {},
        );
        let asked = asked.into_inner();
        assert_eq!(asked.len(), 1, "{asked:?}");
        let card = asked[0]
            .grants
            .iter()
            .find(|g| g.starts_with("[surface.list] reaches"))
            .expect("the card");
        assert!(
            card.contains("fetches from api.example.com") && card.contains("never sends a prompt"),
            "{card}"
        );
        assert!(
            consent_text(&asked).contains("[surface.list] reaches: fetches from api.example.com")
        );
    }

    /// Fetched and verified first, one consent for both, then each installed
    /// from its `extensionSources` folder and recorded; an unknown id fails
    /// with its fix and does not stop the others. Offline.
    #[test]
    fn install_fetches_asks_once_then_installs_each() {
        let root = tempfile::tempdir().unwrap();
        let env = env(root.path());
        let asked = RefCell::new(Vec::new());
        let seen = seen();
        let b = run(
            &env,
            &act(Do::Install, &["alpha", "nope", "beta"]),
            &[],
            |asks| {
                asked.borrow_mut().push(asks.to_vec());
                Ok(asks.iter().map(|a| a.id.clone()).collect())
            },
            &|b| seen.borrow_mut().push(b.clone()),
        );
        let asked = asked.into_inner();
        assert_eq!(asked.len(), 1, "one consent for the batch");
        assert_eq!(asked[0].len(), 2);
        assert_eq!(asked[0][0].version, "0.1.0");
        assert_eq!(b.items[0].state, "done", "{b:?}");
        assert_eq!(b.items[1].state, "failed");
        assert!(
            b.items[1]
                .fix
                .as_deref()
                .unwrap()
                .contains("not in the list")
        );
        assert_eq!(b.items[2].state, "done");
        assert_eq!(
            b.summary.as_deref(),
            Some("2 installed, 1 failed: see its fix. Type /extensions reload to attach them.")
        );
        let home = root.path().join("home");
        assert!(home.join("extensions/alpha/orrery.toml").is_file());
        let config = std::fs::read_to_string(home.join("config.toml")).unwrap();
        assert!(config.contains("[extensions.alpha]") && config.contains("version = \"0.1.0\""));
        // The steps moved in order and the consent came before any install.
        let steps: Vec<&str> = seen.borrow().iter().map(|b| b.items[0].step).collect();
        let at = |s: &str| steps.iter().position(|x| *x == s).unwrap();
        assert!(at("download") < at("verify") && at("verify") < at("consent"));
        assert!(at("consent") < at("install"));
        assert!(
            seen.borrow()[..seen.borrow().len() - 1]
                .iter()
                .all(|b| b.summary.is_none())
        );
    }

    /// Declined at the consent, nothing is installed.
    #[test]
    fn a_declined_consent_installs_nothing() {
        let root = tempfile::tempdir().unwrap();
        let env = env(root.path());
        let b = run(
            &env,
            &act(Do::Install, &["alpha", "beta"]),
            &[],
            |_| Ok(Vec::new()),
            &|_| {},
        );
        assert!(b.items.iter().all(|i| i.fix.as_deref() == Some(DECLINED)));
        assert_eq!(b.summary.as_deref(), Some("0 installed, 2 declined"));
        assert!(!root.path().join("home/extensions/alpha").exists());
        assert!(!root.path().join("home/extensions/beta").exists());
    }

    /// One unticked: the other installs.
    #[test]
    fn an_unticked_one_is_left_out() {
        let root = tempfile::tempdir().unwrap();
        let env = env(root.path());
        let b = run(
            &env,
            &act(Do::Install, &["alpha", "beta"]),
            &[],
            |_| Ok(vec!["beta".to_owned()]),
            &|_| {},
        );
        assert_eq!(
            b.summary.as_deref(),
            Some("1 installed, 1 declined. Type /extensions reload to attach them.")
        );
        assert!(!root.path().join("home/extensions/alpha").exists());
        assert!(root.path().join("home/extensions/beta").exists());
    }

    /// Decision 0108: `/extensions reload` names what changed, each by id, the
    /// failed with the command that says why; nothing changed says so.
    #[test]
    fn the_reload_report_names_what_changed() {
        let none = reload_report(None);
        assert!(none.contains("nothing to reload"), "{none}");
        assert_eq!(
            reload_report(Some(&orrery_harness::Reloaded::default())),
            none
        );
        let done = orrery_harness::Reloaded {
            attached: vec!["anthropic".into(), "git".into()],
            reloaded: vec!["lsp".into()],
            detached: vec!["old".into()],
            failed: vec!["broken".into()],
        };
        let said = reload_report(Some(&done));
        assert!(said.contains("Attached: anthropic, git."), "{said}");
        assert!(said.contains("Restarted (updated): lsp."), "{said}");
        assert!(said.contains("Detached: old."), "{said}");
        assert!(
            said.contains("Did not start: broken. `orrery ext ps` says why"),
            "{said}"
        );
    }

    /// A removal attaches nothing, so it says nothing about reloading; an
    /// install that went through is left to attach.
    #[test]
    fn only_what_needs_attaching_asks_for_a_reload() {
        let item = |state: &'static str| Item {
            id: "a".into(),
            step: "install",
            state,
            fix: None,
        };
        assert!(!summary(Do::Remove, &[item("done")]).contains("reload"));
        assert!(!summary(Do::Install, &[item("failed")]).contains("reload"));
        let batch = |state| Batch {
            items: vec![item(state)],
            summary: None,
        };
        assert!(installed_any(&act(Do::Install, &["a"]), &batch("done")));
        assert!(!installed_any(&act(Do::Install, &["a"]), &batch("failed")));
        assert!(!installed_any(&act(Do::Remove, &["a"]), &batch("done")));
    }

    /// `x` on one of Orrery's own turns it off by the key `orrery remove`
    /// writes; the terminal client is refused with its fix.
    #[test]
    fn removing_a_builtin_turns_it_off() {
        let root = tempfile::tempdir().unwrap();
        let env = env(root.path());
        let row = |id: &str| Row {
            id: id.into(),
            installed: true,
            loaded: true,
            builtin: true,
            ..Row::default()
        };
        let b = run(
            &env,
            &act(Do::Remove, &["builtin", "ratatui"]),
            &[row("builtin"), row("ratatui")],
            |_| unreachable!("a removal asks nothing"),
            &|_| {},
        );
        assert_eq!(b.items[0].state, "done", "{b:?}");
        assert_eq!(b.items[1].state, "failed");
        let config = std::fs::read_to_string(root.path().join("home/config.toml")).unwrap();
        assert!(config.contains("[extensions.builtin]") && config.contains("enabled = false"));
        assert_eq!(
            b.summary.as_deref(),
            Some("1 removed, 1 failed: see its fix")
        );
    }

    /// `x` on a third-party one deletes its folder and keeps its config.
    #[test]
    fn removing_one_keeps_its_config() {
        let root = tempfile::tempdir().unwrap();
        let env = env(root.path());
        run(
            &env,
            &act(Do::Install, &["alpha"]),
            &[],
            |a| Ok(vec![a[0].id.clone()]),
            &|_| {},
        );
        let row = Row {
            id: "alpha".into(),
            installed: true,
            loaded: true,
            ..Row::default()
        };
        let b = run(
            &env,
            &act(Do::Remove, &["alpha"]),
            &[row],
            |_| Ok(vec![]),
            &|_| {},
        );
        assert_eq!(b.items[0].state, "done", "{b:?}");
        assert!(!root.path().join("home/extensions/alpha").exists());
        let config = std::fs::read_to_string(root.path().join("home/config.toml")).unwrap();
        assert!(config.contains("[extensions.alpha]"));
    }

    /// `l` flips `enabled`.
    #[test]
    fn load_toggles_enabled() {
        let root = tempfile::tempdir().unwrap();
        let env = env(root.path());
        let row = |loaded| Row {
            id: "alpha".into(),
            installed: true,
            loaded,
            ..Row::default()
        };
        run(
            &env,
            &act(Do::Load, &["alpha"]),
            &[row(true)],
            |_| Ok(vec![]),
            &|_| {},
        );
        let config = root.path().join("home/config.toml");
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("enabled = false")
        );
        run(
            &env,
            &act(Do::Load, &["alpha"]),
            &[row(false)],
            |_| Ok(vec![]),
            &|_| {},
        );
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("enabled = true")
        );
    }

    #[test]
    fn the_consent_lists_each_ask() {
        let text = consent_text(&[Ask {
            id: "jira".into(),
            version: "0.4.2".into(),
            grants: vec!["network: api.atlassian.com".into()],
        }]);
        assert_eq!(
            text,
            "Install 1 extension? It asks for:\n  jira 0.4.2: network: api.atlassian.com"
        );
    }
}

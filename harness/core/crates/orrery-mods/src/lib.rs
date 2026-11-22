//! JSON surfaces (decision 0124) without a session: what the harness's mods
//! and the app's JSON surfaces (decision 0155) both do, in one place.
//!
//! - [`load`] and [`check`]: a `[surface.<id>] path` file read and checked,
//!   refused naming the JSON path and the fix.
//! - [`shape`]: a feed's answer as rows (`select`, `map`, `limit`).
//! - [`place_settings`]: `${/settings/<key>}` in a feed's URL.
//! - [`state_event`]: `state.set`, `state.inc`, `state.append` on a model.
//! - [`rule_actions`]: whether a rule fires, and its actions' contexts.
//! - [`state_file`]: where a mod's `/state` is kept for a workspace.
//!
//! Who fetches, reads and watches is the host's: the harness under its
//! policy, the app through the node (`view.read`, `view.watch`,
//! `view.fetch`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use orrery_ext_api::{ExtensionManifest, RuntimeKind};
use orrery_proto::Placement;
use orrery_proto::mods::{Feed, ModFile, Rule};
use serde_json::{Value, json};

/// The host's own events, run by the host whoever owns the surface.
pub const HOST_EVENTS: &[&str] = &[
    "state.set",
    "state.inc",
    "state.append",
    "prompt.stage",
    "prompt.send",
    "feed.refresh",
    "surface.open",
    "surface.close",
    "notify",
];

/// A remote feed's default interval, and `localhost`'s floor.
pub const EVERY: u64 = 60;
/// The least seconds between two fetches of `localhost`.
pub const LOCAL_FLOOR: u64 = 3;

/// How long an `http` feed waits between fetches: its `every` (default
/// [`EVERY`]), at least `remote_floor` for a remote host and
/// [`LOCAL_FLOOR`] for `localhost`.
#[must_use]
pub fn every(feed: &Feed, url: &str, remote_floor: u64) -> Duration {
    let floor = if orrery_proto::mods::is_local_url(url) {
        LOCAL_FLOOR
    } else {
        remote_floor
    };
    Duration::from_secs(feed.every.unwrap_or(EVERY).max(floor))
}

/// The path to a mod file's error: the file, the JSON path, and why.
fn refused(ext: &str, id: &str, path: &str, at: &str, why: &str) -> String {
    let at = if at.is_empty() { "/" } else { at };
    format!("`{ext}` [surface.{id}] `{path}` is refused at `{at}`: {why}")
}

/// Read and check `[surface.<id>]`'s file; the refusal names the JSON path.
///
/// # Errors
///
/// The file cannot be read, is not JSON, or [`check`] refuses it; a button
/// that sends a prompt without `run.send`; a secret field with no process.
pub fn load(
    root: &Path,
    ext: &str,
    id: &str,
    path: &str,
    runtime: &RuntimeKind,
    limits: &orrery_config::Limits,
) -> Result<ModFile, String> {
    let rel = Path::new(path.trim_start_matches("./"));
    if rel.is_absolute()
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "`{ext}` [surface.{id}] `{path}` leaves the extension's folder: fix `path` under [surface.{id}] in its orrery.toml"
        ));
    }
    let full = root.join(rel);
    let text = std::fs::read_to_string(&full).map_err(|e| {
        format!("`{ext}` [surface.{id}] `{path}` could not be read ({e}): put the JSON file next to its orrery.toml, or fix `path` under [surface] in orrery.toml")
    })?;
    let raw: Value = serde_json::from_str(&text).map_err(|e| {
        format!("`{ext}` [surface.{id}] `{path}` is not valid JSON: {e}: fix the JSON there")
    })?;
    let file: ModFile = serde_path_to_error::deserialize(&raw).map_err(|e| {
        let at = e
            .path()
            .to_string()
            .replace(['.', '['], "/")
            .replace(']', "");
        refused(
            ext,
            id,
            path,
            &format!("/{at}").replace("//", "/"),
            &e.inner().to_string(),
        )
    })?;
    check(&file, *runtime == RuntimeKind::Declared, limits)
        .map_err(|(at, why)| refused(ext, id, path, &at, &why))?;
    // A button that sends a prompt needs the grant a process needs for `run/send` (decision 0124 §7).
    if file.reach().prompts
        && let Ok(manifest) = ExtensionManifest::from_path(root.join("orrery.toml"))
        && !manifest
            .capabilities()
            .iter()
            .any(|c| c.aspect == orrery_proto::Aspect::RunSend)
    {
        return Err(refused(
            ext,
            id,
            path,
            "/a2ui",
            "a button sends a prompt (`prompt.send`), which needs `\"run.send\" = true` under [requires] in orrery.toml, so the person grants it at install",
        ));
    }
    // A secret goes to the extension that asked, and a mod with no process has
    // nobody to receive it (decision 0127).
    if *runtime == RuntimeKind::Declared
        && file
            .create()
            .is_some_and(|c| orrery_bind::holds_secret(&c.structure()))
    {
        return Err(refused(
            ext,
            id,
            path,
            "/a2ui",
            "a secret `TextField` goes only to the extension that asked, and this one has no process to receive it: ask for it from a process extension (`ui/a2ui`)",
        ));
    }
    Ok(file)
}

/// Everything about a mod file the types cannot say, as `(json path, why)`.
///
/// # Errors
///
/// The first problem, at its JSON path.
pub fn check(
    file: &ModFile,
    no_process: bool,
    limits: &orrery_config::Limits,
) -> Result<(), (String, String)> {
    if let Some(place) = file.place
        && place == Placement::Hidden
    {
        return Err(("/place".into(), "a mod is drawn somewhere: use inline, pane.left, pane.right, band, footer, after.tool or after.message".into()));
    }
    if file.matches.is_some() && file.place != Some(Placement::AfterTool) {
        return Err(("/match".into(), "`match` goes with `\"place\": \"after.tool\"`: drop it, or attach the surface under tools".into()));
    }
    if file.a2ui.is_none() && file.on.is_empty() {
        return Err((
            String::new(),
            "the file has neither `a2ui` (a surface) nor `on` (rules): give it one".into(),
        ));
    }
    if let Some(msg) = &file.a2ui {
        msg.check().map_err(|e| ("/a2ui".to_owned(), e))?;
        let c = msg.create_surface.as_ref().ok_or_else(|| {
            (
                "/a2ui".to_owned(),
                "a mod file's message is a `createSurface`".to_owned(),
            )
        })?;
        orrery_bind::check_structure(&c.structure(), orrery_proto::CATALOG_IDS)
            .map_err(|e| (format!("/a2ui/createSurface{}", e.path), e.message))?;
        if no_process {
            for (i, comp) in c.components.iter().enumerate() {
                for k in ["action", "rowAction"] {
                    if let Some(name) = comp
                        .pointer(&format!("/{k}/event/name"))
                        .and_then(Value::as_str)
                        && !HOST_EVENTS.contains(&name)
                    {
                        return Err((
                            format!("/a2ui/createSurface/components/{i}/{k}/event/name"),
                            format!(
                                "`{name}` is not one of the host's events ({}), and this extension has no process to answer it: use one of them, or give the extension a runtime",
                                HOST_EVENTS.join(", ")
                            ),
                        ));
                    }
                }
            }
        }
    }
    for (fid, feed) in &file.feeds {
        check_feed(feed).map_err(|(k, why)| (format!("/feeds/{fid}{k}"), why))?;
    }
    if file.on.len() as u64 > limits.rules_per_extension {
        return Err((
            "/on".into(),
            format!(
                "{} rules, over `limits.rulesPerExtension` ({}): keep fewer, or raise [limits] rulesPerExtension",
                file.on.len(),
                limits.rules_per_extension
            ),
        ));
    }
    for (i, rule) in file.on.iter().enumerate() {
        for (j, a) in rule.actions.iter().enumerate() {
            let at = format!("/on/{i}/do/{j}");
            let name = a
                .pointer("/event/name")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    (
                        at.clone(),
                        r#"an action is {"event": {"name": "…", "context": {…}}}"#.to_owned(),
                    )
                })?;
            if name == "prompt.send" {
                return Err((format!("{at}/event/name"), "a rule never sends a prompt (decision 0124 §8): use `prompt.stage`, and the person sends it".into()));
            }
            if !HOST_EVENTS.contains(&name) {
                return Err((
                    format!("{at}/event/name"),
                    format!(
                        "a rule runs the host's events only: {}",
                        HOST_EVENTS.join(", ")
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// A feed: exactly one source, an address we take, an interval at its floor.
///
/// # Errors
///
/// `(json path under the feed, why)`.
pub fn check_feed(feed: &Feed) -> Result<(), (String, String)> {
    match (&feed.http, &feed.file) {
        (Some(h), None) => {
            if let Some(why) = orrery_proto::mods::url_problem(&h.url) {
                return Err(("/http/url".into(), why));
            }
            let local = orrery_proto::mods::is_local_url(&h.url);
            let floor = if local { LOCAL_FLOOR } else { 15 };
            if feed.every.is_some_and(|e| e < floor) {
                return Err((
                    "/every".into(),
                    format!(
                        "at least {floor} seconds between fetches {}",
                        if local {
                            "of localhost"
                        } else {
                            "of a remote host"
                        }
                    ),
                ));
            }
        }
        (None, Some(f)) => {
            if f.starts_with('/') || f.contains(':') || f.split(['/', '\\']).any(|s| s == "..") {
                return Err(("/file".into(), "a file feed reads inside the workspace: a relative path like `.ci/status.json`".into()));
            }
        }
        _ => {
            return Err((
                String::new(),
                "a feed has exactly one of `http` or `file`".into(),
            ));
        }
    }
    if let Some(s) = &feed.select
        && !(s.is_empty() || s.starts_with('/'))
    {
        return Err((
            "/select".into(),
            "`select` is a JSON Pointer, like \"/workflow_runs\"".into(),
        ));
    }
    Ok(())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::SystemTime::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// `select`, then `map` over each item, then `limit` (and `cap`).
///
/// # Errors
///
/// Nothing is at `select` in what came back.
pub fn shape(feed: &Feed, v: Value, cap: u64) -> Result<Value, String> {
    let picked = match &feed.select {
        Some(p) if !p.is_empty() => v
            .pointer(p)
            .cloned()
            .ok_or_else(|| format!("nothing is at `select` `{p}` in what came back"))?,
        _ => v,
    };
    let mut items = match picked {
        Value::Array(a) => a,
        Value::Null => Vec::new(),
        one => vec![one],
    };
    if feed.newest {
        items.reverse();
    }
    let cap = usize::try_from(cap)
        .unwrap_or(usize::MAX)
        .min(feed.limit.unwrap_or(usize::MAX));
    Ok(Value::Array(
        items
            .into_iter()
            .take(cap)
            .map(|item| match &feed.map {
                Some(map) => Value::Object(
                    map.iter()
                        .map(|(k, e)| (k.clone(), orrery_bind::eval(e, &item, "", now_ms())))
                        .collect(),
                ),
                None => item,
            })
            .collect(),
    ))
}

/// What `/feeds/<id>` holds before the first answer.
#[must_use]
pub fn loading() -> Value {
    json!({ "rows": [], "count": 0, "status": "loading", "error": null, "at": null })
}

/// `/feeds/<id>` after an answer: its rows, or the last rows kept and why.
#[must_use]
pub fn feed_value(got: Result<Value, String>, before: &Value) -> Value {
    match got {
        Ok(rows) => {
            json!({ "rows": rows, "count": rows.as_array().map_or(0, Vec::len), "status": "ok", "error": null, "at": now_ms() })
        }
        Err(why) => {
            json!({ "rows": before["rows"], "count": before["count"], "status": "error", "error": why, "at": before["at"] })
        }
    }
}

/// `url` with each `${/settings/<key>}` replaced by that key of `[extensions.<ext>]`,
/// percent-encoded except `/` (so `repo = "owner/name"` stays a path). The host is
/// literal ([`check_feed`]), so the reach card still names it.
///
/// # Errors
///
/// A setting the URL needs is not set, with the key to add.
pub fn place_settings(url: &str, ext: &str, settings: Option<&Value>) -> Result<String, String> {
    let mut out = url.to_owned();
    for k in orrery_proto::mods::settings_in(url) {
        let v = match settings.and_then(|s| s.get(&k)) {
            Some(Value::String(v)) if !v.trim().is_empty() => v.clone(),
            Some(v @ (Value::Number(_) | Value::Bool(_))) => v.to_string(),
            _ => {
                return Err(format!(
                    "the feed needs the setting `{k}`: add `{k} = …` under [extensions.{ext}] in config.toml"
                ));
            }
        };
        let enc: String = v
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect();
        out = out.replace(&format!("${{/settings/{k}}}"), &enc);
    }
    Ok(out)
}

/// `*` matches any run of characters within a name.
#[must_use]
pub fn wildcard(pat: &str, name: &str) -> bool {
    let parts: Vec<&str> = pat.split('*').collect();
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else {
                return false;
            };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else if let Some(at) = rest.find(part) {
            rest = &rest[at + part.len()..];
        } else {
            return false;
        }
    }
    rest.is_empty()
}

/// A file feed's pattern as `(folder, name)`: `.ci/*.json` is `(".ci", "*.json")`.
#[must_use]
pub fn split_glob(pattern: &str) -> (String, String) {
    let pattern = pattern.replace('\\', "/");
    match pattern.rsplit_once('/') {
        Some((d, n)) => (d.to_owned(), n.to_owned()),
        None => (String::new(), pattern),
    }
}

/// A Markdown note as a row: its file, its name without `.md`, its text, and each
/// heading's bullets (`- ` or `* `) as `{text}` rows under the heading in lower case.
#[must_use]
pub fn note_row(file: &str, text: &str) -> Value {
    let name = file
        .rsplit('/')
        .next()
        .unwrap_or(file)
        .trim_end_matches(".md");
    let mut sections = serde_json::Map::new();
    let mut at: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(h) = l.strip_prefix('#') {
            let h = h.trim_start_matches('#').trim().to_lowercase();
            sections
                .entry(h.clone())
                .or_insert_with(|| Value::Array(Vec::new()));
            at = Some(h);
        } else if let (Some(item), Some(h)) =
            (l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")), &at)
            && let Some(Value::Array(rows)) = sections.get_mut(h)
        {
            rows.push(json!({ "text": item.trim() }));
        }
    }
    json!({ "file": file, "name": name, "text": text, "sections": sections })
}

/// A file feed's text as JSON: a `.md` note as [`note_row`], else its JSON.
///
/// # Errors
///
/// Not JSON, with the fix.
pub fn file_value(file: &str, text: &str) -> Result<Value, String> {
    if file.ends_with(".md") {
        return Ok(note_row(file, text));
    }
    serde_json::from_str(text)
        .map_err(|e| format!("`{file}` is not valid JSON ({e}): fix the file"))
}

/// Set (`Some`) or remove (`None`) the value at JSON Pointer `path`, making
/// the objects on the way.
///
/// # Errors
///
/// `path` is not a pointer, or goes through a value that is not an object
/// or a list with that item.
pub fn set_at(doc: &mut Value, path: &str, value: Option<Value>) -> Result<(), String> {
    let path = if path == "/" { "" } else { path };
    if path.is_empty() {
        *doc = value.unwrap_or_else(|| json!({}));
        return Ok(());
    }
    if !path.starts_with('/') {
        return Err(format!("`{path}` is not a JSON Pointer: start it with `/`"));
    }
    let tokens: Vec<String> = path[1..]
        .split('/')
        .map(|t| t.replace("~1", "/").replace("~0", "~"))
        .collect();
    let (last, parents) = tokens.split_last().ok_or("an empty path")?;
    let mut at = doc;
    for t in parents {
        if at.is_null() {
            *at = json!({});
        }
        at = match at {
            Value::Object(m) => m.entry(t.clone()).or_insert(Value::Null),
            Value::Array(a) => {
                let i: usize = t
                    .parse()
                    .map_err(|_| format!("`{t}` in `{path}` is not an index of that list"))?;
                a.get_mut(i)
                    .ok_or_else(|| format!("`{path}`: the list has no item {i}"))?
            }
            _ => {
                return Err(format!(
                    "`{path}` goes through a value that is not an object"
                ));
            }
        };
    }
    if at.is_null() {
        *at = json!({});
    }
    match (at, value) {
        (Value::Object(m), Some(v)) => {
            m.insert(last.clone(), v);
        }
        (Value::Object(m), None) => {
            m.remove(last);
        }
        (Value::Array(a), v) => {
            let i = if last == "-" {
                a.len()
            } else {
                last.parse()
                    .map_err(|_| format!("`{last}` in `{path}` is not an index of that list"))?
            };
            match v {
                Some(v) if i < a.len() => a[i] = v,
                Some(v) if i == a.len() => a.push(v),
                None if i < a.len() => {
                    a.remove(i);
                }
                _ => return Err(format!("`{path}`: the list has no item {i}")),
            }
        }
        _ => {
            return Err(format!(
                "`{path}` goes through a value that is not an object"
            ));
        }
    }
    Ok(())
}

/// Where a host event's `path` lands: under `/state` (`/reviewed` or
/// `/state/reviewed` are the same).
///
/// # Errors
///
/// The event has no `path`.
pub fn state_path(context: &Value) -> Result<String, String> {
    let p = context
        .get("path")
        .and_then(Value::as_str)
        .ok_or("a state event needs `path`, like {\"path\": \"/reviewed\"}")?;
    let p = p.strip_prefix("/state").unwrap_or(p);
    Ok(if p.starts_with('/') || p.is_empty() {
        format!("/state{p}")
    } else {
        format!("/state/{p}")
    })
}

/// `state.set`, `state.inc` or `state.append` applied to `model` (which
/// holds `/state`). Answers the path it changed.
///
/// # Errors
///
/// No `path`, or one that does not land.
pub fn state_event(model: &mut Value, name: &str, context: &Value) -> Result<String, String> {
    let path = state_path(context)?;
    let now = model.pointer(&path).cloned().unwrap_or(Value::Null);
    let next = match name {
        "state.set" => context.get("value").cloned().unwrap_or(Value::Null),
        "state.inc" => {
            let by = context.get("by").and_then(Value::as_f64).unwrap_or(1.0);
            let n = now.as_f64().unwrap_or(0.0) + by;
            #[allow(
                clippy::cast_possible_truncation,
                reason = "whole and well inside i64: a counter stays an integer"
            )]
            if n.fract() == 0.0 && n.abs() < 9e15 {
                json!(n as i64)
            } else {
                json!(n)
            }
        }
        _ => {
            let mut list = now.as_array().cloned().unwrap_or_default();
            list.push(context.get("value").cloned().unwrap_or(Value::Null));
            Value::Array(list)
        }
    };
    set_at(model, &path, Some(next))?;
    Ok(path)
}

/// What a rule's `if` and `do` read: `/event`, `/state`, `/settings`, `/host`
/// of `model`.
#[must_use]
pub fn scope(model: &Value, event: Value) -> Value {
    json!({ "event": event, "state": model["state"], "settings": model["settings"], "host": model["host"] })
}

/// When `rule`'s `if` holds over `scope`: its actions as `(name, context)`,
/// each context read from the scope. A rule never decides a tool call and
/// never sends a prompt ([`check`] refused that at load).
#[must_use]
pub fn rule_actions(rule: &Rule, scope: &Value) -> Option<Vec<(String, Value)>> {
    if let Some(cond) = &rule.when
        && !orrery_bind::truthy(&orrery_bind::eval(cond, scope, "", now_ms()))
    {
        return None;
    }
    Some(
        rule.actions
            .iter()
            .map(|a| {
                let name = a
                    .pointer("/event/name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                let context = a
                    .pointer("/event/context")
                    .map_or_else(|| json!({}), |c| orrery_bind::eval(c, scope, "", now_ms()));
                (name, context)
            })
            .collect(),
    )
}

/// Where a mod's state is kept: `<state>/mods/<workspace>/<ext>.<id>.json`.
#[must_use]
pub fn state_file(state_dir: &Path, workspace: &Path, ext: &str, id: &str) -> PathBuf {
    // FNV-1a of the workspace path: a short, stable folder name.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in workspace.to_string_lossy().bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    state_dir
        .join("mods")
        .join(format!("{h:016x}"))
        .join(format!("{ext}.{id}.json"))
}

/// Keep `state` at `path`: written whole, then renamed, so a crash halfway
/// keeps the old state.
///
/// # Errors
///
/// The folder or the file could not be written.
pub fn keep_state(path: &Path, state: &Value) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, state.to_string()).and_then(|()| std::fs::rename(&tmp, path))
}

/// The state kept at `path`, when there is one and it is an object.
#[must_use]
pub fn saved_state(path: &Path) -> Option<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(Value::is_object)
}

#[cfg(test)]
mod tests;

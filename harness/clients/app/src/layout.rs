//! `config-ade.toml` (decision 0146 §2), read by `orrery_config::ade` (both
//! layers, or what stands in for a file that does not read, decision 0200); what the app asks of it.

use std::path::Path;

use orrery_config::ade;
use orrery_ext_api::ViewHeight;

/// The app's setup, both layers read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdeConfig {
    pub file: ade::AdeConfig,
    pub leader: String,
}

impl AdeConfig {
    /// `~/.orrery/config-ade.toml`, then `<workspace>/.orrery/config-ade.toml`, as they are in force: it never fails.
    /// With it, the file that does not read, and a note for each key that is ignored.
    pub fn load(workspace: &Path) -> (Self, Option<ade::Trouble>, Vec<String>) {
        let now = ade::in_force(Some(workspace));
        let (config, heights) = Self::checked(now.config);
        let mut notes = now.unknown;
        notes.extend(heights);
        (config, now.trouble, notes)
    }

    /// `file` less the values that the file's own keys cannot check and that do not hold, and a note for each.
    fn checked(mut file: ade::AdeConfig) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        // The file checks the keys; a height's value is the manifest's own kind (decision 0191 §3).
        file.layout
            .height
            .retain(|key, h| match h.parse::<ViewHeight>() {
                Ok(_) => true,
                Err(why) => {
                    notes.push(format!("layout.height.{key}: {why}"));
                    false
                }
            });
        let config = Self {
            leader: file.leader().to_owned(),
            file,
        };
        (config, notes)
    }

    /// Where `key` (`changes:panel`) goes: the person's layout first, then the manifest's `place`, and its order among its neighbours.
    pub fn place(&self, key: &str, manifest: &str) -> (String, usize) {
        let l = &self.file.layout;
        for (place, list) in [
            ("pane.right", &l.right),
            ("pane.left", &l.left),
            ("below", &l.below),
            ("sidebar.top", &l.sidebar_top),
            ("sidebar.bottom", &l.sidebar_bottom),
        ] {
            if let Some(i) = list.as_ref().and_then(|l| l.iter().position(|k| k == key)) {
                return (place.to_owned(), i);
            }
        }
        (manifest.to_owned(), usize::MAX)
    }

    /// A sidebar section's height: `[layout.height]` first (checked by [`Self::load`]), then the manifest's, then 25%.
    pub fn height(&self, key: &str, manifest: Option<ViewHeight>) -> ViewHeight {
        self.file
            .layout
            .height
            .get(key)
            .and_then(|h| h.parse().ok())
            .or(manifest)
            .unwrap_or_default()
    }

    /// Columns (sides) or rows (below) of a block, with the screens' defaults
    /// (decision 0146).
    /// `[layout] hidden` lists `key`: its block stays off screen.
    pub fn hidden(&self, key: &str) -> bool {
        self.file
            .layout
            .hidden
            .as_ref()
            .is_some_and(|h| h.iter().any(|k| k == key))
    }

    pub fn sizes(&self) -> (u16, u16, u16) {
        let s = &self.file.layout.size;
        (
            s.right.unwrap_or(39),
            s.left.unwrap_or(32),
            s.below.unwrap_or(10),
        )
    }
}

/// Layout mode's Done (decision 0146 §2): `[layout] right/left/below` and
/// `[layout.size]` from `draft` (`{ right: [keys], left, below, size: { right,
/// left, below } }`), written to the workspace's file when it already places
/// views, else to the person's. Writing the same keys by hand does the same.
///
/// # Errors
///
/// A value the file refuses, or a file that cannot be written, with the fix.
pub fn save(workspace: &Path, draft: &serde_json::Value) -> Result<std::path::PathBuf, String> {
    let ws = ade::workspace_path(workspace);
    let places_views = ade::AdeConfig::read(&ws).is_ok_and(|f| {
        let l = f.layout;
        l.right.is_some()
            || l.left.is_some()
            || l.below.is_some()
            || l.sidebar_top.is_some()
            || l.sidebar_bottom.is_some()
    });
    let path = if places_views {
        ws
    } else {
        let user =
            ade::user_path().ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?;
        crate::config_watch::writable(&user)?;
        user
    };
    let fail = |e: ade::AdeError| e.to_string();
    for region in ["right", "left", "below"] {
        let keys: toml_edit::Array = draft[region]
            .as_array()
            .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
            .unwrap_or_default();
        ade::set(&path, &["layout", region], toml_edit::value(keys)).map_err(fail)?;
        if let Some(n) = draft["size"][region]
            .as_u64()
            .filter(|n| (1..=500).contains(n))
        {
            ade::set(
                &path,
                &["layout", "size", region],
                toml_edit::value(i64::try_from(n).unwrap_or(1)),
            )
            .map_err(fail)?;
        }
    }
    // Hide lasts across restarts; Commands' Show <view> takes it out again.
    let hidden: toml_edit::Array = draft["hidden"]
        .as_array()
        .map(|a| a.iter().filter_map(serde_json::Value::as_str).collect())
        .unwrap_or_default();
    ade::set(&path, &["layout", "hidden"], toml_edit::value(hidden)).map_err(fail)?;
    Ok(path)
}

/// A setting a screen may write (the desktop's Settings): its key in `config-ade.toml`, and the value to write
/// (`"true"` / `"false"` become a TOML boolean for a switch). Anything else is refused: the shell never writes a
/// key this list does not name.
///
/// # Errors
///
/// The key is not one a screen writes, or the value does not hold; each says what to write.
fn semver_like(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 40
        && v.starts_with(|c: char| c.is_ascii_digit())
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

/// One key a screen writes, checked: what goes into the file for it.
///
/// # Errors
///
/// The key is not one a screen writes, or the value does not hold; each says what to write.
pub fn setting(key: &[&str], value: &str) -> Result<toml_edit::Item, String> {
    let text = || -> Result<toml_edit::Item, String> { Ok(toml_edit::value(value)) };
    match key {
        ["keys", "leader"] => parse_leader(value)
            .ok_or_else(|| {
                format!("`{value}` is not a key: write it like `ctrl+space` or `ctrl+b`")
            })
            .and_then(|_| text()),
        ["keys", "preset"] if ["orrery", "vscode", "intellij", "mac"].contains(&value) => text(),
        ["keys", "preset"] => Err(format!(
            "`{value}` is not a key preset: orrery, vscode, intellij or mac"
        )),
        // An empty chord takes the bind out: the preset's chord is back.
        ["keys", "bind", _] if value.is_empty() => Ok(toml_edit::Item::None),
        ["keys", "bind", command] if !ade::KEY_COMMANDS.contains(command) => Err(format!(
            "`{command}` is not a command a chord runs: {}",
            ade::KEY_COMMANDS.join(", ")
        )),
        ["keys", "bind", _] => ade::parse_chord(value).map(toml_edit::value),
        // The whole list, commas between (Settings' "In a terminal" switches); empty writes `terminal = []`, since
        // unset is not empty: it leaves close's ctrl+w to a terminal (the desktop's `TERMINAL_DEFAULT`).
        ["keys", "terminal"] => {
            let list: Vec<&str> = value
                .split(',')
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .collect();
            match list
                .iter()
                .find(|c| **c == "find" || !ade::KEY_COMMANDS.contains(c))
            {
                Some(&"find") => {
                    Err("`find` already runs only while a terminal has the keys".to_owned())
                }
                Some(c) => Err(format!(
                    "`{c}` is not a command a chord runs: {}",
                    ade::KEY_COMMANDS.join(", ")
                )),
                None => Ok(toml_edit::value(
                    list.into_iter().collect::<toml_edit::Array>(),
                )),
            }
        }
        ["look", "theme"] if ["dark", "light", "system"].contains(&value) => text(),
        ["look", "theme"] => Err(format!("`{value}` is not a theme: dark, light or system")),
        // The sidebar's folded sections, the whole list, commas between; empty: every section open.
        ["layout", "folded"] => {
            let list: Vec<&str> = value
                .split(',')
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .collect();
            match list.iter().find(|k| {
                k.split_once(':')
                    .is_none_or(|(e, s)| e.is_empty() || s.is_empty() || s.contains(':'))
            }) {
                Some(k) => Err(format!(
                    "`{k}` is not a view: write each as <extension>:<surface>, like backlog:list"
                )),
                None => Ok(toml_edit::value(
                    list.into_iter().collect::<toml_edit::Array>(),
                )),
            }
        }
        ["layout", "rail"] if ["full", "icons"].contains(&value) => text(),
        ["layout", "rail"] => Err(format!("`{value}` is not a rail: full or icons")),
        ["layout", "mode"] if ["ide", "agent"].contains(&value) => text(),
        ["layout", "mode"] => Err(format!("`{value}` is not a mode: ide or agent")),
        ["layout", "motion"] if ["system", "on", "off"].contains(&value) => text(),
        ["layout", "motion"] => Err(format!("`{value}` is not a motion: system, on or off")),
        // How an ending opens (decision 0212); empty takes the line out.
        ["layout", "open", ending] => {
            orrery_ext_api::file_ending(ending)
                .map_err(|why| format!("`layout.open.{ending}`: {why}"))?;
            let viewer = value
                .split_once(':')
                .is_some_and(|(e, p)| !e.is_empty() && !p.is_empty() && !p.contains(':'));
            if value.is_empty() {
                Ok(toml_edit::Item::None)
            } else if value == "text" || viewer {
                text()
            } else {
                Err(format!(
                    "`{value}` is not how a file opens: \"text\", or a viewer as <extension>:<pane>, like tables:table"
                ))
            }
        }
        ["welcome", "seen"] => match value {
            "true" => Ok(toml_edit::value(true)),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!("`{value}` is not true or false for [welcome] seen")),
        },
        // A version as the app prints it: digits and dots, with an optional pre-release.
        ["welcome", "version"] if semver_like(value) => text(),
        ["welcome", "version"] => Err(format!("`{value}` is not a version: write it like 0.30.0")),
        ["notifications", k @ ("needs-you" | "done" | "sound")] => match value {
            "true" => Ok(toml_edit::value(true)),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!(
                "`{value}` is not on or off for [notifications] {k}: true or false"
            )),
        },
        ["notifications", "cue"] if value == "system" || ade::NotifyCue::OWN.contains(&value) => {
            text()
        }
        ["notifications", "cue"] => Err(format!(
            "`{value}` is not a sound: system, {}",
            ade::NotifyCue::OWN.join(", ")
        )),
        ["notifications", "volume"] => match value.parse::<u8>() {
            Ok(v) if v <= 100 => Ok(toml_edit::value(i64::from(v))),
            _ => Err(format!(
                "`{value}` is not a volume: a whole number from 0 to 100"
            )),
        },
        ["updates", "extensions"] => match value {
            "true" => Ok(toml_edit::value(true)),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!(
                "`{value}` is not on or off for [updates] extensions: true or false"
            )),
        },
        ["feedback", "errors"] => match value {
            "true" => Ok(toml_edit::value(true)),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!(
                "`{value}` is not on or off for [feedback] errors: true or false"
            )),
        },
        ["terminal", "copy-on-select"] => match value {
            "true" => Ok(toml_edit::value(true)),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!(
                "`{value}` is not on or off for [terminal] copy-on-select: true or false"
            )),
        },
        ["log", "trace"] => match value {
            "true" => Ok(toml_edit::value(true)),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!(
                "`{value}` is not on or off for [log] trace: true or false"
            )),
        },
        ["notifications", "when"] if ["unfocused", "always", "never"].contains(&value) => text(),
        ["notifications", "when"] => Err(format!(
            "`{value}` is not when to notify: unfocused, always or never"
        )),
        ["updates", "mode"] if ["auto", "notify", "off"].contains(&value) => text(),
        ["updates", "mode"] => Err(format!(
            "`{value}` is not an update mode: auto, notify or off"
        )),
        ["updates", "channel"] if ["stable", "beta"].contains(&value) => text(),
        ["updates", "channel"] => Err(format!(
            "`{value}` is not an update channel: stable or beta"
        )),
        ["updates", "service"] if ["restart", "ask"].contains(&value) => text(),
        ["updates", "service"] => Err(format!(
            "`{value}` is not a service after an update: restart or ask"
        )),
        ["new-session", "ask", "on"] => match value {
            "true" => Ok(toml_edit::value(true)),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!(
                "`{value}` is not on or off for [new-session.ask] on: true or false"
            )),
        },
        ["new-session", "ask", "timeout"] => match value.parse::<u16>() {
            Ok(v) if ade::ASK_TIMEOUT.contains(&v) => Ok(toml_edit::value(i64::from(v))),
            _ => Err(format!(
                "`{value}` is not how long a question may take: whole seconds from {} to {}",
                ade::ASK_TIMEOUT.start(),
                ade::ASK_TIMEOUT.end()
            )),
        },
        ["new-session", "ask", "lines"] if ["finish", "start", "never"].contains(&value) => text(),
        ["new-session", "ask", "lines"] => Err(format!(
            "`{value}` is not when a line is written: finish, start or never"
        )),
        // Empty takes the key out: no agent said yes to, or the launcher's own proposal.
        ["new-session", "ask", "agent"]
        | [
            "new-session",
            "ask",
            "simple" | "intelligent",
            "agent" | "model" | "effort",
        ] => {
            if value.is_empty() {
                Ok(toml_edit::Item::None)
            } else if value.trim() == value && !value.chars().any(char::is_control) {
                text()
            } else {
                Err(format!(
                    "`{value}` is not a name: write it as its launcher lists it, like claude, haiku or low"
                ))
            }
        }
        // On is how a folder is with no key.
        ["folders", _, "ask"] => match value {
            "true" => Ok(toml_edit::Item::None),
            "false" => Ok(toml_edit::value(false)),
            _ => Err(format!(
                "`{value}` is not on or off for a folder's lines by your agent: true or false"
            )),
        },
        other => Err(format!(
            "`{}` is not a setting this screen writes: edit config-ade.toml by hand",
            other.join(".")
        )),
    }
}

/// When the shell asks for a written line (decision 0213): `None` while nothing may be asked or no agent has the yes, so
/// that it does not even call.
fn writes(ask: Option<ade::AgentAsk>) -> Option<ade::AskLines> {
    let ask = ask?;
    ask.simple.agent.or(ask.agent)?;
    Some(ask.lines.unwrap_or_default())
}

/// What `orrery.about` answers: where things are, and each setting as it is in force.
fn about(c: &crate::host::Core) -> serde_json::Value {
    let node = c.node.lock().is_some();
    let now = ade::in_force(Some(&c.workspace));
    // A file that does not read is not a first start: Welcome could not even record that it was seen.
    let seen = now.trouble.is_some() || now.config.welcome.seen == Some(true);
    let file = now.config;
    // The person's alone: what a folder brings never says how a file opens.
    let open = ade::in_force(None).config.layout.open;
    serde_json::json!({
        "version": crate::version(),
        "home": orrery_config::layer::user_dir().map(|d| d.display().to_string()),
        "userFile": ade::user_path().map(|p| p.display().to_string()),
        "workspaceFile": ade::workspace_path(&c.workspace).display().to_string(),
        "leader": file.leader(),
        "keys": {
            "preset": file.keys.preset.unwrap_or_default(),
            "bind": file.keys.bind,
            "terminal": file.keys.terminal,
        },
        "look": { "theme": file.look.theme.unwrap_or_default() },
        "welcome": { "seen": seen, "version": file.welcome.version },
        // As the file names them, installed or not: the Layout dialog lists a view that is not installed too.
        "layout": {
            "right": file.layout.right, "left": file.layout.left,
            "below": file.layout.below, "hidden": file.layout.hidden,
            "folded": file.layout.folded.unwrap_or_default(),
            "rail": file.layout.rail.unwrap_or_default(),
            "mode": file.layout.mode.unwrap_or_default(),
            "motion": file.layout.motion.unwrap_or_default(),
            "open": open,
        },
        "terminal": { "copyOnSelect": file.terminal.copy_on_select.unwrap_or(true) },
        "updates": {
            "mode": file.updates.mode.unwrap_or_default(),
            "channel": file.updates.channel.unwrap_or_default(),
            "service": file.updates.service.unwrap_or_default(),
            "extensions": file.updates.extensions.unwrap_or(true),
        },
        "notifications": {
            "needs-you": file.notifications.needs_you.unwrap_or(true),
            "done": file.notifications.done.unwrap_or(true),
            "when": file.notifications.when.unwrap_or_default(),
            "sound": file.notifications.sound.unwrap_or(true),
            "cue": file.notifications.cue.unwrap_or_default().as_str(),
            "volume": file.notifications.volume.unwrap_or(ade::DEFAULT_VOLUME),
        },
        // What is in force: a workspace's `[log] trace` counts too.
        "log": { "trace": crate::log::tracing() },
        "feedback": { "errors": file.feedback.errors != Some(false), "on": file.feedback.target().is_some() },
        "node": { "running": node },
        "writes": writes(ade::asking()),
    })
}

/// The shell's `orrery.layout`: saves the draft and has the views placed again.
pub fn serve(core: &crate::host::Core) {
    // `[log] trace` as the files have it at start; Settings' switch changes it at once (below).
    crate::log::set_trace(ade::in_force(Some(&core.workspace)).config.log.trace == Some(true));
    // `orrery.setting { key: [..], value }`: one key of the person's config-ade.toml, as writing it by hand.
    core.shell.handle("orrery.setting", move |call| {
        let key: Vec<String> = call.data()["key"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|k| k.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let key: Vec<&str> = key.iter().map(String::as_str).collect();
        let value = call.data()["value"].as_str().unwrap_or_default().to_owned();
        let written = setting(&key, &value).and_then(|item| {
            let path = ade::user_path()
                .ok_or("no home directory: set ORRERY_HOME, or HOME / USERPROFILE")?;
            crate::config_watch::writable(&path)?;
            ade::set(&path, &key, item).map_err(|e| e.to_string())?;
            Ok(path)
        });
        match written {
            Ok(path) => {
                if key == ["log", "trace"] {
                    crate::log::set_trace(value == "true");
                }
                if key == ["feedback", "errors"] {
                    crate::log::errors_switched(value == "true");
                }
                call.resolve(serde_json::json!({ "file": path.display().to_string() }));
            }
            Err(why) => call.reject(why),
        }
    });
    // `orrery.about`: where things are, for the Settings screen.
    let c = core.clone();
    core.shell
        .handle("orrery.about", move |call| call.resolve(about(&c)));
    let c = core.clone();
    core.shell.handle("orrery.layout", move |call| {
        match save(&c.workspace, call.data()) {
            Ok(path) => {
                c.shared.lock().rescan = true;
                call.resolve(serde_json::json!({ "file": path.display().to_string() }));
            }
            Err(why) => call.reject(why),
        }
    });
    // `orrery.extSetting { id, key, value? }`: an extension's own setting, `[extensions.<id>] <key>` in config.toml
    // (Settings' Changes list): written when `value` is given, else read; `{ value }` either way.
    let c = core.clone();
    core.shell.handle("orrery.extSetting", move |call| {
        let d = call.data().clone();
        let (id, key) = (
            d["id"].as_str().unwrap_or_default(),
            d["key"].as_str().unwrap_or_default(),
        );
        match d["value"].as_str() {
            Some(value) => match ext_setting(&c.workspace, id, key, value) {
                Ok(file) => call.resolve(
                    serde_json::json!({ "value": value, "file": file.display().to_string() }),
                ),
                Err(why) => call.reject(why),
            },
            None => call.resolve(serde_json::json!({ "value": crate::host::settings(id)[key] })),
        }
    });
}

/// A refusal the shell's `explain` (and the kit's `saveSetting`) reads back as `why. fix`.
fn refused(why: impl Into<String>, fix: impl Into<String>) -> String {
    serde_json::json!({ "refused": { "why": why.into(), "fix": fix.into() } }).to_string()
}

/// The values extension `id` declares for its setting `key`: `[settings] <key> = ["a", "b"]` in its `orrery.toml`.
fn declared(workspace: &Path, id: &str, key: &str) -> Option<Vec<String>> {
    let ext = crate::extensions::with_views(workspace)
        .into_iter()
        .find(|i| i.id == id)?;
    let text = std::fs::read_to_string(ext.dir.join("orrery.toml")).ok()?;
    let table = toml::from_str::<toml::Table>(&text).ok()?;
    let values = table.get("settings")?.get(key)?.as_array()?;
    Some(
        values
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
    )
}

/// Writes `[extensions.<id>] <key> = "<value>"` in the home's config.toml, as writing it by hand does: only a key
/// the extension declares under `[settings]`, with one of its values; comments and every other key are kept.
///
/// # Errors
///
/// A refusal (`{ refused: { why, fix } }`): the key is not declared, the value not one of its values, the file
/// cannot be read, parsed or written.
pub fn ext_setting(
    workspace: &Path,
    id: &str,
    key: &str,
    value: &str,
) -> Result<std::path::PathBuf, String> {
    allowed(declared(workspace, id, key), id, key, value)?;
    let home = orrery_config::layer::user_dir().ok_or_else(|| {
        refused(
            "No Orrery home was found",
            "Set ORRERY_HOME, or HOME / USERPROFILE",
        )
    })?;
    let path = home.join(orrery_config::CONFIG_FILE);
    write_ext(&path, id, key, value)?;
    Ok(path)
}

/// Whether `value` may be written to `key`: the key is declared (`values`) and the value is one of them.
fn allowed(values: Option<Vec<String>>, id: &str, key: &str, value: &str) -> Result<(), String> {
    let Some(values) = values else {
        return Err(refused(
            format!("`{key}` is not a setting `{id}` declares"),
            format!(
                "Declare it in its orrery.toml ([settings] {key} = [\"…\"]), or edit [extensions.{id}] in config.toml by hand"
            ),
        ));
    };
    if !values.iter().any(|v| v == value) {
        return Err(refused(
            format!("`{value}` is not a value of {id}'s `{key}`"),
            format!("Write one of: {}", values.join(", ")),
        ));
    }
    Ok(())
}

/// `[extensions.<id>] <key> = "<value>"` into the config.toml at `path`, everything else in it kept.
fn write_ext(path: &Path, id: &str, key: &str, value: &str) -> Result<(), String> {
    let shown = path.display().to_string();
    orrery_config::atomic::locked(path, || -> Result<(), String> {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                return Err(refused(
                    format!("{shown} could not be read ({e})"),
                    "Check who holds it, then try again",
                ));
            }
        };
        let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| {
            refused(
                format!("{shown} does not parse ({e})"),
                "Fix the file, then try again",
            )
        })?;
        let all = doc.entry("extensions").or_insert_with(|| {
            let mut t = toml_edit::Table::new();
            // Only `[extensions.<id>]` is written, never an empty `[extensions]` above it.
            t.set_implicit(true);
            toml_edit::Item::Table(t)
        });
        let all = all.as_table_like_mut().ok_or_else(|| {
            refused(
                format!("`extensions` in {shown} is the older list"),
                "Write it as [extensions.<id>] tables, then try again",
            )
        })?;
        let table = all
            .entry(id)
            .or_insert(toml_edit::table())
            .as_table_like_mut()
            .ok_or_else(|| {
                refused(
                    format!("`extensions.{id}` in {shown} is not a table"),
                    "Fix the file, then try again",
                )
            })?;
        table.insert(key, toml_edit::value(value));
        orrery_config::atomic::write(path, doc.to_string()).map_err(|e| {
            refused(
                format!("{shown} could not be written ({e})"),
                "Check who holds it, then try again",
            )
        })
    })
    .map_err(|e| refused(format!("{shown} could not be locked ({e})"), "Try again"))?
}

/// `ctrl+space` -> (ctrl, alt, the key as the terminal names it).
pub fn parse_leader(spec: &str) -> Option<(bool, bool, String)> {
    let mut ctrl = false;
    let mut alt = false;
    let mut key = None;
    for part in spec.split('+') {
        match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "meta" => alt = true,
            "space" => key = Some(" ".to_owned()),
            k if k.chars().count() == 1 => key = Some(k.to_owned()),
            _ => return None,
        }
    }
    Some((ctrl, alt, key?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window reads its settings here: a no the file holds is said back, and so it is while the file cannot be read.
    #[test]
    fn about_says_the_no_of_the_file_and_of_one_it_cannot_read() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let ws = tempfile::tempdir().unwrap();
        ade::trust_in_process(ws.path());
        let core = crate::host::Core::new(rt.handle().clone(), ws.path().to_path_buf());
        let path = ade::workspace_path(ws.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let said = |text: &str| {
            std::fs::write(&path, text).unwrap();
            let a = about(&core);
            (
                a["feedback"]["errors"].clone(),
                a["updates"]["extensions"].clone(),
            )
        };
        let both = |b: bool| (serde_json::json!(b), serde_json::json!(b));
        let no = "[feedback]\nerrors = false\n[updates]\nextensions = false\n";
        assert_eq!(said(no), both(false));
        assert_eq!(said("[updates\n"), both(false), "broken");
        assert_eq!(about(&core)["welcome"]["seen"], true, "no first start");
        let slip = said("[updates]\nextension = 1\n");
        assert_eq!(slip.1, false, "it may be a no with a slip in it");
        assert_eq!(said(""), both(true));
    }

    #[test]
    fn an_open_choice_is_written_and_taken_back_and_the_file_alone_does_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ade::FILE);
        let write = |value: &str| {
            let key = ["layout", "open", "csv"];
            ade::set(&path, &key, setting(&key, value).unwrap()).unwrap();
            ade::AdeConfig::read(&path).unwrap().layout.open
        };
        assert_eq!(write("tables:table")["csv"], "tables:table");
        assert_eq!(write("text")["csv"], "text");
        assert!(write("").is_empty());
        // By hand, inline: read the same, and a press writes into it.
        std::fs::write(&path, "[layout]\nopen = { csv = \"tables:table\" }\n").unwrap();
        assert_eq!(
            ade::AdeConfig::read(&path).unwrap().layout.open["csv"],
            "tables:table"
        );
        assert_eq!(write("text")["csv"], "text");
    }

    #[test]
    fn an_open_choice_refuses_a_bad_ending_and_a_bad_viewer() {
        for ending in ["CSV", ".csv", "drawio.svg", ""] {
            let e = setting(&["layout", "open", ending], "text").unwrap_err();
            assert!(e.contains("like \"csv\""), "{e}");
        }
        for value in ["tables", "Text", ":table", "a:b:c"] {
            let e = setting(&["layout", "open", "csv"], value).unwrap_err();
            assert!(e.contains("like tables:table"), "{e}");
        }
    }

    #[test]
    fn who_is_asked_is_written_and_taken_back_and_the_file_alone_does_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(ade::FILE);
        let write = |key: &[&str], value: &str| {
            ade::set(&path, key, setting(key, value).unwrap()).unwrap();
            ade::AdeConfig::read(&path).unwrap()
        };
        let ask = |k: &'static str| ["new-session", "ask", k];
        write(&ask("agent"), "claude");
        write(&ask("on"), "true");
        write(&ask("timeout"), "90");
        write(&ask("lines"), "start");
        write(&["new-session", "ask", "simple", "model"], "haiku");
        let c = write(&["new-session", "ask", "intelligent", "effort"], "high");
        let hand = ade::AdeConfig::parse(
            "[new-session.ask]\nagent = \"claude\"\non = true\ntimeout = 90\nlines = \"start\"\nsimple.model = \"haiku\"\nintelligent.effort = \"high\"\n",
            "t",
        )
        .unwrap();
        assert_eq!(c.new_session.ask, hand.new_session.ask);
        assert_eq!(
            writes(Some(hand.new_session.ask)),
            Some(ade::AskLines::Start)
        );
        let c = write(&ask("agent"), "");
        assert_eq!(c.new_session.ask.agent, None);
        assert_eq!(writes(Some(c.new_session.ask)), None, "no yes, no call");
        assert_eq!(writes(None), None);
        // A folder's own switch: its row only, and no key when it is on.
        std::fs::write(
            &path,
            "[[folders]]\nname = \"a\"\n[[folders]]\nname = \"b\"\n",
        )
        .unwrap();
        let c = write(&["folders", "b", "ask"], "false");
        assert_eq!((c.folders[0].ask, c.folders[1].ask), (None, Some(false)));
        assert_eq!(write(&["folders", "b", "ask"], "true").folders[1].ask, None);
        for (key, value, says) in [
            (&ask("on")[..], "yes", "true or false"),
            (&ask("timeout"), "4", "from 5 to 300"),
            (&ask("timeout"), "a while", "from 5 to 300"),
            (&ask("lines"), "always", "finish, start or never"),
            (&ask("agent"), " ", "like claude"),
            (
                &["new-session", "ask", "simple", "model"],
                "a\nb",
                "like claude",
            ),
            (&["folders", "a", "ask"], "no", "true or false"),
            (&["folders", "a", "view"], "x:y", "by hand"),
            (&["new-session", "ask", "simple", "on"], "true", "by hand"),
        ] {
            let e = setting(key, value).unwrap_err();
            assert!(e.contains(says), "{key:?}: {e}");
        }
    }

    #[test]
    fn a_folders_open_table_is_not_the_persons_choice() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let ws = tempfile::tempdir().unwrap();
        ade::trust_in_process(ws.path());
        let core = crate::host::Core::new(rt.handle().clone(), ws.path().to_path_buf());
        let path = ade::workspace_path(ws.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "[layout.open]\nzzfolder = \"tables:table\"\n").unwrap();
        assert!(about(&core)["layout"]["open"].get("zzfolder").is_none());
    }

    #[test]
    fn an_extension_writes_only_a_declared_setting_with_a_declared_value_and_keeps_the_rest() {
        let list = || Some(vec!["tree".to_owned(), "flat".to_owned()]);
        assert!(allowed(list(), "changes", "list", "flat").is_ok());
        assert!(
            allowed(list(), "changes", "list", "grid")
                .unwrap_err()
                .contains("tree, flat")
        );
        assert!(
            allowed(None, "changes", "colour", "red")
                .unwrap_err()
                .contains("not a setting `changes` declares")
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(
            &path,
            "# mine
[extensions.changes]
other = 1
",
        )
        .unwrap();
        write_ext(&path, "changes", "list", "flat").unwrap();
        write_ext(&path, "changes", "list", "tree").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("# mine")
                && text.contains("other = 1")
                && text.contains("list = \"tree\""),
            "{text}"
        );
        assert!(
            !text.contains("flat")
                && !text.contains(
                    "[extensions]
"
                ),
            "{text}"
        );
    }

    #[test]
    fn a_screen_writes_only_the_settings_it_is_given_and_only_values_that_hold() {
        assert!(setting(&["keys", "leader"], "ctrl+b").is_ok());
        assert!(
            setting(&["keys", "leader"], "nonsense key")
                .unwrap_err()
                .contains("ctrl+space")
        );
        assert!(setting(&["updates", "mode"], "off").is_ok());
        assert!(
            setting(&["updates", "mode"], "sometimes")
                .unwrap_err()
                .contains("auto, notify or off")
        );
        assert!(setting(&["updates", "channel"], "beta").is_ok());
        assert!(setting(&["updates", "service"], "ask").is_ok());
        assert!(setting(&["updates", "extensions"], "false").is_ok());
        assert!(
            setting(&["updates", "extensions"], "no")
                .unwrap_err()
                .contains("true or false")
        );
        assert!(
            setting(&["updates", "service"], "now")
                .unwrap_err()
                .contains("restart or ask")
        );
        // A switch is written as a TOML boolean, so the file reads it back.
        assert_eq!(
            setting(&["notifications", "done"], "false")
                .unwrap()
                .as_bool(),
            Some(false)
        );
        assert_eq!(
            setting(&["notifications", "needs-you"], "true")
                .unwrap()
                .as_bool(),
            Some(true)
        );
        assert!(
            setting(&["notifications", "done"], "yes")
                .unwrap_err()
                .contains("true or false")
        );
        assert_eq!(
            setting(&["notifications", "when"], "always")
                .unwrap()
                .as_str(),
            Some("always")
        );
        assert!(
            setting(&["notifications", "when"], "sometimes")
                .unwrap_err()
                .contains("unfocused, always or never")
        );
        assert_eq!(
            setting(&["notifications", "cue"], "chime")
                .unwrap()
                .as_str(),
            Some("chime")
        );
        assert!(
            setting(&["notifications", "cue"], "beep")
                .unwrap_err()
                .contains("system, ping, chime")
        );
        assert_eq!(
            setting(&["notifications", "volume"], "40")
                .unwrap()
                .as_integer(),
            Some(40)
        );
        assert!(
            setting(&["notifications", "volume"], "101")
                .unwrap_err()
                .contains("0 to 100")
        );
        assert_eq!(
            setting(&["log", "trace"], "true").unwrap().as_bool(),
            Some(true)
        );
        assert_eq!(
            setting(&["feedback", "errors"], "false").unwrap().as_bool(),
            Some(false)
        );
        assert!(
            setting(&["feedback", "errors"], "off")
                .unwrap_err()
                .contains("true or false")
        );
        assert!(
            setting(&["log", "trace"], "on")
                .unwrap_err()
                .contains("true or false")
        );
        assert!(setting(&["keys", "preset"], "intellij").is_ok());
        assert_eq!(
            setting(&["keys", "preset"], "mac").unwrap().as_str(),
            Some("mac")
        );
        assert!(
            setting(&["keys", "preset"], "emacs")
                .unwrap_err()
                .contains("orrery, vscode, intellij or mac")
        );
        assert_eq!(
            setting(&["keys", "bind", "goto"], "Ctrl+P")
                .unwrap()
                .as_str(),
            Some("ctrl+p")
        );
        assert!(
            setting(&["keys", "bind", "goto"], "").unwrap().is_none(),
            "empty: the bind goes"
        );
        assert!(
            setting(&["keys", "bind", "fly"], "ctrl+f")
                .unwrap_err()
                .contains("not a command")
        );
        assert!(
            setting(&["keys", "bind", "goto"], "p")
                .unwrap_err()
                .contains("add ctrl")
        );
        let list = setting(&["keys", "terminal"], "back, forward").unwrap();
        assert_eq!(
            list.as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>()),
            Some(vec!["back", "forward"])
        );
        let empty = setting(&["keys", "terminal"], "").unwrap();
        assert_eq!(
            empty.as_array().map(toml_edit::Array::len),
            Some(0),
            "empty: `terminal = []`, every chord taken, close's too"
        );
        assert!(
            setting(&["keys", "terminal"], "back,fly")
                .unwrap_err()
                .contains("not a command")
        );
        assert!(
            setting(&["keys", "terminal"], "find")
                .unwrap_err()
                .contains("already runs only")
        );
        assert!(setting(&["look", "theme"], "system").is_ok());
        assert!(setting(&["welcome", "seen"], "true").is_ok());
        assert!(
            setting(&["welcome", "seen"], "yes")
                .unwrap_err()
                .contains("true or false")
        );
        assert!(setting(&["welcome", "version"], "0.30.1-beta.2").is_ok());
        assert!(
            setting(&["welcome", "version"], "latest\n[keys]")
                .unwrap_err()
                .contains("0.30.0")
        );
        assert!(
            setting(&["look", "theme"], "pink")
                .unwrap_err()
                .contains("dark, light or system")
        );
        assert_eq!(
            setting(&["layout", "rail"], "icons").unwrap().as_str(),
            Some("icons")
        );
        assert!(
            setting(&["layout", "rail"], "tiny")
                .unwrap_err()
                .contains("full or icons")
        );
        assert_eq!(
            setting(&["layout", "mode"], "agent").unwrap().as_str(),
            Some("agent")
        );
        assert!(
            setting(&["layout", "mode"], "deck")
                .unwrap_err()
                .contains("ide or agent")
        );
        assert_eq!(
            setting(&["layout", "motion"], "off").unwrap().as_str(),
            Some("off")
        );
        assert!(
            setting(&["layout", "motion"], "slow")
                .unwrap_err()
                .contains("system, on or off")
        );
        assert_eq!(
            setting(&["terminal", "copy-on-select"], "false")
                .unwrap()
                .as_bool(),
            Some(false)
        );
        assert!(
            setting(&["terminal", "copy-on-select"], "maybe")
                .unwrap_err()
                .contains("true or false")
        );
        // Anything else is the person's to write by hand: a screen cannot reach it.
        assert!(
            setting(&["machines", "x", "ssh"], "a@b")
                .unwrap_err()
                .contains("by hand")
        );
    }

    #[test]
    fn about_answers_the_rail_as_the_file_has_it_and_full_when_unset() {
        // As `orrery.about` writes it: the word the file takes back.
        let rail = |t: &str| {
            serde_json::json!(
                ade::AdeConfig::parse(t, "t")
                    .unwrap()
                    .layout
                    .rail
                    .unwrap_or_default()
            )
        };
        assert_eq!(
            rail(
                "[layout]
rail = \"icons\"
"
            ),
            "icons"
        );
        assert_eq!(rail(""), "full");
        let mode = |t: &str| {
            serde_json::json!(
                ade::AdeConfig::parse(t, "t")
                    .unwrap()
                    .layout
                    .mode
                    .unwrap_or_default()
            )
        };
        assert_eq!(
            mode(
                "[layout]
mode = \"agent\"
"
            ),
            "agent"
        );
        assert_eq!(mode(""), "ide");
        let motion = |t: &str| {
            serde_json::json!(
                ade::AdeConfig::parse(t, "t")
                    .unwrap()
                    .layout
                    .motion
                    .unwrap_or_default()
            )
        };
        assert_eq!(
            motion(
                "[layout]
motion = \"off\"
"
            ),
            "off"
        );
        assert_eq!(motion(""), "system");
        assert!(
            ade::AdeConfig::parse(
                "[layout]
motion = \"fast\"
",
                "t"
            )
            .is_err(),
            "an unknown motion is refused"
        );
    }

    #[test]
    fn the_layout_places_a_view_before_its_manifest_does() {
        let file = ade::AdeConfig::parse("[layout]\nright = [\"changes:panel\"]\nleft = [\"files:tree\"]\n[layout.size]\nright = 40\n", "t").unwrap();
        let c = AdeConfig {
            leader: file.leader().to_owned(),
            file,
        };
        assert_eq!(
            c.place("changes:panel", "pane.left"),
            ("pane.right".into(), 0)
        );
        assert_eq!(c.place("files:tree", "pane.right"), ("pane.left".into(), 0));
        assert_eq!(c.place("ci:board", "tab").0, "tab");
        assert_eq!(c.sizes().0, 40);
        assert_eq!(c.leader, "ctrl+space");
    }

    #[test]
    fn a_sidebar_view_is_placed_and_sized_by_the_layout_first() {
        let file = ade::AdeConfig::parse(
            "[layout]\nsidebar-bottom = [\"files:tree\"]\nleft = [\"prs:list\"]\n[layout.height]\n\"backlog:list\" = \"240px\"\n",
            "t",
        )
        .unwrap();
        let c = AdeConfig {
            leader: String::new(),
            file,
        };
        // The manifest's place, or the layout's move to or from the sidebar.
        assert_eq!(
            c.place("backlog:list", "sidebar.top"),
            ("sidebar.top".into(), usize::MAX)
        );
        assert_eq!(
            c.place("files:tree", "pane.left"),
            ("sidebar.bottom".into(), 0)
        );
        assert_eq!(c.place("prs:list", "sidebar.top"), ("pane.left".into(), 0));
        // The height: the layout's, the manifest's, then a quarter.
        assert_eq!(
            c.height("backlog:list", Some(ViewHeight::Percent(30))),
            ViewHeight::Pixels(240)
        );
        assert_eq!(
            c.height("prs:list", Some(ViewHeight::Percent(30))),
            ViewHeight::Percent(30)
        );
        assert_eq!(c.height("prs:list", None), ViewHeight::Percent(25));
        // Folding is written as the list the file takes; a wrong key is refused with the fix.
        let folded = setting(&["layout", "folded"], "backlog:list, prs:list").unwrap();
        assert_eq!(folded.as_array().map(toml_edit::Array::len), Some(2));
        assert_eq!(
            setting(&["layout", "folded"], "")
                .unwrap()
                .as_array()
                .map(toml_edit::Array::len),
            Some(0)
        );
        assert!(
            setting(&["layout", "folded"], "backlog")
                .unwrap_err()
                .contains("<extension>:<surface>")
        );
    }

    #[test]
    fn a_wrong_layout_height_is_dropped_with_a_note_and_the_rest_applies() {
        let file = ade::AdeConfig::parse(
            "[keys]\nleader = \"ctrl+b\"\n[layout.height]\n\"backlog:list\" = \"tall\"\n\"prs:list\" = \"30%\"\n",
            "config-ade.toml",
        )
        .unwrap();
        let (c, notes) = AdeConfig::checked(file);
        assert_eq!(c.leader, "ctrl+b");
        assert_eq!(c.height("prs:list", None), ViewHeight::Percent(30));
        assert!(!c.file.layout.height.contains_key("backlog:list"));
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0].starts_with("layout.height.backlog:list: \"tall\"")
                && notes[0].contains("240px"),
            "{notes:?}"
        );
    }

    #[test]
    fn layout_mode_s_done_writes_the_keys_a_person_would() {
        let ws = tempfile::tempdir().unwrap();
        // A workspace that already places views gets the change itself.
        std::fs::create_dir_all(ws.path().join(".orrery")).unwrap();
        std::fs::write(
            ade::workspace_path(ws.path()),
            "# mine\n[layout]\nright = [\"changes:panel\"]\n",
        )
        .unwrap();
        let draft = serde_json::json!({
            "right": [], "left": ["changes:panel"], "below": ["ci-board:runs"],
            "size": { "right": 39, "left": 33, "below": 0 },
            "hidden": ["ci-board:runs"],
        });
        let path = save(ws.path(), &draft).unwrap();
        assert_eq!(path, ade::workspace_path(ws.path()));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine"), "{text}");
        let file = ade::AdeConfig::parse(&text, "t").unwrap();
        assert_eq!(file.layout.left, Some(vec!["changes:panel".to_owned()]));
        assert_eq!(file.layout.right, Some(vec![]));
        assert_eq!(file.layout.below, Some(vec!["ci-board:runs".to_owned()]));
        assert_eq!(file.layout.size.left, Some(33));
        assert_eq!(file.layout.hidden, Some(vec!["ci-board:runs".to_owned()]));
        let read = AdeConfig {
            leader: file.leader().to_owned(),
            file: file.clone(),
        };
        assert!(read.hidden("ci-board:runs") && !read.hidden("changes:panel"));
        // 0 is not a size: left out, never written.
        assert_eq!(file.layout.size.below, None);
        // A key the file refuses is refused with its fix, nothing written.
        let bad = serde_json::json!({ "right": ["nocolon"] });
        assert!(
            save(ws.path(), &bad)
                .unwrap_err()
                .contains("<extension>:<surface>")
        );
    }

    #[test]
    fn a_leader_reads_as_its_keys() {
        assert_eq!(parse_leader("ctrl+space"), Some((true, false, " ".into())));
        assert_eq!(parse_leader("alt+a"), Some((false, true, "a".into())));
        assert_eq!(parse_leader("ctrl+nope"), None);
    }
}

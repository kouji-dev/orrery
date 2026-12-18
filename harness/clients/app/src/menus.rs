//! Named menus (decision 0190): what `[[menu]]` in the installed extensions' manifests adds to the app's menus and to
//! the menus views publish, checked against each menu's subject, the typed thing pressed.
//!
//! - `orrery.menuItems` (the shell): every item added to an app menu, `{ items, refused }`. An item names its menu, its
//!   extension, title, icon, action, the input fields its action takes (the shell fills them from the subject), its
//!   fixed `when`, and `stopped` when its extension is turned off (`[extensions.<id>] enabled = false`).
//! - `menu` (a view's `publishMenu`, `orrery.app`): `{ name, subject }` publishes `<extension>.<name>` and answers its
//!   items the same way; `{ name, subject, run, input }` runs one of them, caller `{ kind: "menu", menu }`.
//!
//! An item's action must fit the menu's subject: each input field it needs is one the subject always has, of the same
//! type; an optional one, when the subject has it, of the same type. A misfit leaves the item out and is listed in
//! `refused` (and logged), naming the key and the fix. `app.*` needs an action that fits every app menu, else it is refused and added to none.
//!
//! Limits: read from disk when asked (the shell asks again when the views change), never from a running extension;
//! `enabled` is read from the person's and the workspace's `config.toml` only (not a managed or an org layer); a
//! published menu's items are checked only when its view publishes it, so a name nobody publishes shows nowhere.

use std::{collections::HashSet, path::PathBuf};

use orrery_ext_api::{
    action::{ActionDescriptor, FieldKind},
    manifest::{APP_MENUS, MenuDecl},
};
use serde_json::{Value, json};

use crate::{extensions::Installed, host::Core};

/// One field of a subject: its name, its type, and whether every subject of that menu has it.
pub type Field = (String, FieldKind, bool);

/// The app menus' subjects, as the shell fills them (`desktop/ui/menus.ts`, `SUBJECTS`). A new app menu gets its row
/// here and in `APP_MENUS` in the same change.
type Fields = &'static [(&'static str, FieldKind, bool)];
const APP_SUBJECTS: &[(&str, Fields)] = &[
    // A session (its tab's menu): its name, folder, directory, the launcher it runs, its machine, and
    // `running`/`stopped`/… as the rail shows it.
    (
        "app.session",
        &[
            ("session", FieldKind::String, true),
            ("state", FieldKind::String, true),
            ("folder", FieldKind::String, false),
            ("dir", FieldKind::String, false),
            ("agent", FieldKind::String, false),
            ("machine", FieldKind::String, false),
        ],
    ),
    // A folder of sessions (a sidebar row, a top-bar tab): its name.
    ("app.folder", &[("folder", FieldKind::String, true)]),
    // A tab of the strip: its id, its title, what it holds (`session`, `group`, `view`, `file`), its session alone.
    (
        "app.tab",
        &[
            ("tab", FieldKind::String, true),
            ("name", FieldKind::String, true),
            ("kind", FieldKind::String, true),
            ("session", FieldKind::String, false),
        ],
    ),
    // A view's tab in a side or bottom pane: its key (`<ext>:<surface>`), extension and title.
    (
        "app.pane-tab",
        &[
            ("view", FieldKind::String, true),
            ("ext", FieldKind::String, true),
            ("title", FieldKind::String, true),
        ],
    ),
    // The overflow of a strip: the ids it lists, and the one shown.
    (
        "app.overflow",
        &[
            ("items", FieldKind::Array, true),
            ("shown", FieldKind::String, false),
        ],
    ),
    // The caret beside New session: nothing pressed.
    ("app.caret", &[]),
];

/// The subject of the app menu `name`.
#[must_use]
pub fn app_subject(name: &str) -> Option<Vec<Field>> {
    APP_SUBJECTS.iter().find(|(n, _)| *n == name).map(|(_, f)| {
        f.iter()
            .map(|(n, k, a)| ((*n).to_owned(), *k, *a))
            .collect()
    })
}

/// A published subject as a view gives it: `{ field: "string" }`, or `{ field: { type, optional } }` (the kit's
/// `ActionField`). A wrong one is refused with the fix.
pub fn subject_of(v: &Value) -> Result<Vec<Field>, String> {
    let Some(o) = v.as_object() else {
        return Err(
            "a menu's subject is an object of fields, like `{ path: \"string\" }`".to_owned(),
        );
    };
    o.iter()
        .map(|(name, f)| {
            let (kind, optional) = match f {
                Value::String(s) => (s.as_str(), false),
                Value::Object(t) => (
                    t.get("type").and_then(Value::as_str).unwrap_or_default(),
                    t.get("optional") == Some(&Value::Bool(true)),
                ),
                _ => ("", false),
            };
            let kind = serde_json::from_value::<FieldKind>(json!(kind)).map_err(|_| {
                format!(
                    "the subject's field `{name}` has no type: use one of {}",
                    FieldKind::ALL.join(", ")
                )
            })?;
            Ok((name.clone(), kind, !optional))
        })
        .collect()
}

/// Why `action` does not fit `subject` (of the menu `menu`), naming the input field and the fix; `None` when it fits.
#[must_use]
pub fn misfit(menu: &str, subject: &[Field], action: &ActionDescriptor) -> Option<String> {
    for (name, field) in &action.input {
        let have = subject.iter().find(|(n, _, _)| n == name);
        let why = match have {
            Some((_, kind, _)) if *kind != field.kind => {
                format!(
                    "its input `{name}` is a {}, and `{menu}` gives a {}",
                    field.kind.as_str(),
                    kind.as_str()
                )
            }
            Some((_, _, false)) if !field.optional => {
                format!("it needs `{name}`, which `{menu}` does not always have")
            }
            None if !field.optional => format!("it needs `{name}`, which `{menu}` does not give"),
            _ => continue,
        };
        let gives = subject
            .iter()
            .map(|(n, k, _)| format!("{n} ({})", k.as_str()))
            .collect::<Vec<_>>();
        let gives = if gives.is_empty() {
            "nothing".to_owned()
        } else {
            gives.join(", ")
        };
        return Some(format!(
            "`{}` does not fit `{menu}`: {why}. `{menu}` gives {gives}: take `{menu}` out of its `[[menu]] on`, or make `input.{name}` optional",
            action.id
        ));
    }
    None
}

/// One item of `decl` on `menu`, as the shell and the kit read it.
fn item(
    ext: &Installed,
    decl: &MenuDecl,
    menu: &str,
    action: &ActionDescriptor,
    stopped: bool,
) -> Value {
    json!({
        "menu": menu,
        "ext": ext.id,
        "extTitle": ext.manifest.listing.title.clone().unwrap_or_else(|| crate::extensions::title_case(&ext.id)),
        "title": decl.title,
        "icon": decl.icon,
        "action": decl.action,
        "input": action.input.keys().collect::<Vec<_>>(),
        "when": decl.when,
        "stopped": stopped,
    })
}

/// A refusal of one `[[menu]]` item, `{ ext, why, fix }`.
fn refused(ext: &str, n: usize, why: String) -> Value {
    let (why, fix) = why
        .split_once(": take ")
        .map_or((why.clone(), String::new()), |(w, f)| {
            (w.to_owned(), format!("Take {f}"))
        });
    json!({ "ext": ext, "item": n + 1, "why": why, "fix": fix })
}

/// Every item `installed` adds to the menus `wanted` (each with its subject), in the extensions' order then their
/// manifests'. `app.*` reads as every app menu in `wanted`, when the action fits them all. `off`: extensions turned off.
#[must_use]
pub fn items(
    installed: &[Installed],
    off: &HashSet<String>,
    wanted: &[(String, Vec<Field>)],
) -> Value {
    let (mut items, mut refusals) = (Vec::new(), Vec::new());
    for ext in installed {
        for (n, decl) in ext.manifest.menus.iter().enumerate() {
            let Some(action) = ext.manifest.described.iter().find(|a| a.id == decl.action) else {
                continue;
            };
            let stopped = off.contains(&ext.id);
            let star = decl.on.iter().any(|o| o == "app.*");
            // Decision 0190: `app.*` needs an action that fits every app menu, else it is added to none.
            let star_misfit = star
                .then(|| {
                    wanted
                        .iter()
                        .filter(|(m, _)| APP_MENUS.contains(&m.as_str()))
                        .find_map(|(m, s)| misfit(m, s, action).map(|_| m.clone()))
                })
                .flatten();
            if let Some(menu) = &star_misfit {
                refusals.push(json!({
                    "ext": ext.id, "item": n + 1,
                    "why": format!("`{}` does not fit `{menu}`, so `app.*` adds it nowhere", decl.action),
                    "fix": "Name the menus it fits in `on`, or make its input fields optional",
                }));
            }
            for (menu, subject) in wanted {
                let named = decl.on.iter().any(|o| o == menu);
                let starred = star && star_misfit.is_none() && APP_MENUS.contains(&menu.as_str());
                if !named && !starred {
                    continue;
                }
                match misfit(menu, subject, action) {
                    None => items.push(item(ext, decl, menu, action, stopped)),
                    Some(why) if named => refusals.push(refused(&ext.id, n, why)),
                    Some(_) => {}
                }
            }
        }
    }
    json!({ "items": items, "refused": refusals })
}

/// Every app menu and its subject.
#[must_use]
pub fn app_menus() -> Vec<(String, Vec<Field>)> {
    APP_MENUS
        .iter()
        .filter_map(|m| app_subject(m).map(|s| ((*m).to_owned(), s)))
        .collect()
}

/// The extensions turned off by `[extensions.<id>] enabled` in the person's then the workspace's `config.toml` (the
/// later one wins).
#[must_use]
pub fn turned_off(files: &[PathBuf]) -> HashSet<String> {
    let mut off = HashSet::new();
    for file in files {
        let Some(t) = std::fs::read_to_string(file)
            .ok()
            .and_then(|s| s.parse::<toml::Table>().ok())
        else {
            continue;
        };
        for (id, v) in t
            .get("extensions")
            .and_then(toml::Value::as_table)
            .into_iter()
            .flatten()
        {
            match v.get("enabled").and_then(toml::Value::as_bool) {
                Some(false) => off.insert(id.clone()),
                Some(true) => off.remove(id),
                None => false,
            };
        }
    }
    off
}

fn config_files(core: &Core) -> Vec<PathBuf> {
    let user = orrery_config::layer::user_dir().map(|d| d.join(orrery_config::CONFIG_FILE));
    let ws = core
        .workspace
        .join(orrery_config::layer::CONFIG_DIR)
        .join(orrery_config::CONFIG_FILE);
    user.into_iter().chain(std::iter::once(ws)).collect()
}

/// What is installed now, and what is turned off.
fn read(core: &Core) -> (Vec<Installed>, HashSet<String>) {
    (
        crate::extensions::with_views(&core.workspace),
        turned_off(&config_files(core)),
    )
}

/// Logs each refusal: a person who wrote the manifest finds it in the log file.
fn log_refused(v: &Value) {
    for r in v["refused"].as_array().into_iter().flatten() {
        crate::log::warn(
            "menus",
            &format!(
                "{} [[menu]] {}: {} {}",
                r["ext"].as_str().unwrap_or_default(),
                r["item"],
                r["why"].as_str().unwrap_or_default(),
                r["fix"].as_str().unwrap_or_default()
            ),
        );
    }
}

/// `orrery.menuItems` on the shell's channel.
pub fn serve(core: &Core) {
    let c = core.clone();
    core.shell.handle("orrery.menuItems", move |call| {
        let c = c.clone();
        // The extensions are read from disk: not on the UI thread.
        std::thread::spawn(move || {
            let (installed, off) = read(&c);
            let v = items(&installed, &off, &app_menus());
            log_refused(&v);
            call.resolve(v);
        });
    });
}

/// A view's `menu` op (`publishMenu` in the kit): `{ name, subject }` answers the items added to `<ext>.<name>`;
/// `{ name, subject, run, input }` runs one of them for a menu caller. Only an item a manifest puts on that menu runs.
pub fn view_menu(core: &Core, ext: &str, d: &Value, reply: crate::host::Reply) {
    let name = d["name"].as_str().unwrap_or_default();
    let menu = format!("{ext}.{name}");
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return reply(Err(json!({ "refused": { "why": format!("`{name}` is not a menu name"), "fix": "name it in lowercase words joined by `-`, like `file`" } }).to_string()));
    }
    let subject = match subject_of(&d["subject"]) {
        Ok(s) => s,
        Err(why) => return reply(Err(json!({ "refused": { "why": why, "fix": "give each field a type: string, number, boolean, object or array" } }).to_string())),
    };
    let (installed, off) = read(core);
    let v = items(&installed, &off, &[(menu.clone(), subject)]);
    log_refused(&v);
    let Some(id) = d["run"].as_str() else {
        return reply(Ok(v));
    };
    let listed = v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|i| i["action"] == id)
        .cloned();
    match listed {
        None => reply(Err(json!({ "refused": { "why": format!("no item on `{menu}` runs `{id}`"), "fix": "run an item `publishMenu` listed" } }).to_string())),
        Some(i) if i["stopped"] == true => reply(Err(json!({ "refused": {
            "why": format!("{} is turned off", i["extTitle"].as_str().unwrap_or(ext)),
            "fix": "turn it on in Extensions, then try again",
        } }).to_string())),
        Some(_) => core.run_action(id, d["input"].clone(), json!({ "kind": "menu", "menu": menu }), reply),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_ext_api::ExtensionManifest;

    const ACTIONS: &str = "[action.prs]\ntitle = \"Open PRs\"\ndescription = \"Opens the folder's pull requests.\"\ninput = { folder = \"string\" }\n\
        [action.about]\ntitle = \"About\"\ndescription = \"Says what this is about.\"\n\
        [action.line]\ntitle = \"Line\"\ndescription = \"Opens a line.\"\ninput = { line = \"number\" }\n";

    fn ext(id: &str, menus: &str) -> Installed {
        let text = format!(
            "[extension]\napi = \"orrery-ext/2\"\nname = \"{id}\"\nversion = \"0.1.0\"\n{ACTIONS}{menus}"
        );
        let manifest = ExtensionManifest::from_toml_str(&text, "orrery.toml").unwrap();
        Installed {
            id: id.to_owned(),
            dir: PathBuf::new(),
            dev: false,
            manifest,
        }
    }

    fn menus_of(v: &Value) -> Vec<(String, String)> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                (
                    i["menu"].as_str().unwrap().to_owned(),
                    i["action"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn every_app_menu_has_a_subject() {
        for m in APP_MENUS {
            assert!(app_subject(m).is_some(), "{m} has no subject");
        }
        assert_eq!(APP_SUBJECTS.len(), APP_MENUS.len());
    }

    #[test]
    fn an_item_goes_on_its_menu_when_its_action_fits() {
        let pr = ext(
            "pr",
            "[[menu]]\non = \"app.folder\"\ntitle = \"Open its pull requests\"\nicon = \"git\"\naction = \"prs\"\n",
        );
        let v = items(&[pr], &HashSet::new(), &app_menus());
        assert_eq!(
            menus_of(&v),
            [("app.folder".to_owned(), "pr.prs".to_owned())]
        );
        assert_eq!(v["items"][0]["input"], json!(["folder"]));
        assert_eq!(v["refused"], json!([]));
    }

    #[test]
    fn a_misfit_is_refused_naming_the_key_and_the_fix() {
        let pr = ext(
            "pr",
            "[[menu]]\non = [\"app.caret\", \"app.folder\"]\ntitle = \"PRs\"\nicon = \"git\"\naction = \"prs\"\n",
        );
        let v = items(&[pr], &HashSet::new(), &app_menus());
        assert_eq!(
            menus_of(&v),
            [("app.folder".to_owned(), "pr.prs".to_owned())],
            "the menu it fits keeps it"
        );
        let r = &v["refused"][0];
        assert!(
            r["why"]
                .as_str()
                .unwrap()
                .contains("needs `folder`, which `app.caret` does not give"),
            "{r}"
        );
        assert!(
            r["fix"]
                .as_str()
                .unwrap()
                .contains("make `input.folder` optional"),
            "{r}"
        );
        // A type that differs.
        let line = ext(
            "ln",
            "[[menu]]\non = \"app.tab\"\ntitle = \"L\"\nicon = \"x\"\naction = \"line\"\n",
        );
        let v = items(&[line], &HashSet::new(), &app_menus());
        assert!(
            v["refused"][0]["why"]
                .as_str()
                .unwrap()
                .contains("needs `line`"),
            "{v}"
        );
        // A field the subject only sometimes has.
        let s = app_subject("app.tab").unwrap();
        let mut a = ext("x", "")
            .manifest
            .described
            .into_iter()
            .find(|a| a.id == "x.prs")
            .unwrap();
        a.input = [("session".to_owned(), a.input["folder"].clone())].into();
        assert!(
            misfit("app.tab", &s, &a)
                .unwrap()
                .contains("does not always have")
        );
    }

    #[test]
    fn app_star_needs_an_action_that_fits_every_app_menu() {
        let all = ext(
            "pr",
            "[[menu]]\non = \"app.*\"\ntitle = \"About\"\nicon = \"info\"\naction = \"about\"\n[[menu]]\non = \"app.*\"\ntitle = \"PRs\"\nicon = \"git\"\naction = \"prs\"\n",
        );
        let v = items(&[all], &HashSet::new(), &app_menus());
        let got = menus_of(&v);
        assert_eq!(
            got.iter().filter(|(_, a)| a == "pr.about").count(),
            APP_MENUS.len(),
            "no input fits every menu"
        );
        assert_eq!(
            got.iter().filter(|(_, a)| a == "pr.prs").count(),
            0,
            "an action that misses one app menu is added to none"
        );
        let why = v["refused"][0]["why"].as_str().unwrap();
        assert!(
            why.contains("does not fit `app.") && why.contains("adds it nowhere"),
            "{v}"
        );
    }

    #[test]
    fn a_published_menu_takes_items_named_for_it_only() {
        let f = ext(
            "pr",
            "[[menu]]\non = [\"app.*\", \"files.file\"]\ntitle = \"About\"\nicon = \"info\"\naction = \"about\"\n",
        );
        let subject = subject_of(
            &json!({ "path": "string", "line": { "type": "number", "optional": true } }),
        )
        .unwrap();
        let v = items(&[f], &HashSet::new(), &[("files.file".to_owned(), subject)]);
        assert_eq!(
            menus_of(&v),
            [("files.file".to_owned(), "pr.about".to_owned())]
        );
        assert!(
            subject_of(&json!({ "path": "text" }))
                .unwrap_err()
                .contains("`path` has no type")
        );
    }

    #[test]
    fn a_turned_off_extensions_items_say_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let (user, ws) = (dir.path().join("user.toml"), dir.path().join("ws.toml"));
        std::fs::write(
            &user,
            "[extensions.pr]\nenabled = false\n[extensions.git]\nenabled = false\n",
        )
        .unwrap();
        std::fs::write(&ws, "[extensions.git]\nenabled = true\n").unwrap();
        let off = turned_off(&[user, ws]);
        assert_eq!(
            off,
            HashSet::from(["pr".to_owned()]),
            "the workspace's word wins"
        );
        let pr = ext(
            "pr",
            "[[menu]]\non = \"app.caret\"\ntitle = \"About\"\nicon = \"info\"\naction = \"about\"\n",
        );
        assert_eq!(
            items(&[pr], &off, &app_menus())["items"][0]["stopped"],
            true
        );
    }
}

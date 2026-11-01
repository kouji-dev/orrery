//! `orrery ui preview <component> --data x.json --width 80`: draw a component
//! headless, the way the TUI draws it (plan 42, DX check).
//!
//! The host's pipeline, in its order: `orrery_bind::check_structure`, the
//! schema's `default`s, the schema check (the host's own
//! [`orrery_harness::facades::check_schema`]), `bind_checked`, then the
//! catalog drawer the TUI draws with (`orrery-cells`). A component from a
//! manifest also has its actions checked against `[provides.actions]` (the
//! host's load check). A pointer the data never resolves is a warning, not a
//! failure: the binder draws it empty, and the host would too.
//!
//! Limits:
//! - A bare structure file has no manifest: no schema, no action check.
//! - `limits.componentBytes` and `limits.dataBytes` are not checked here.
//! - Colour is the ANSI-16 palette, not the TUI's truecolor themes; no focus
//!   is drawn and nothing is interactive.
//! - The dangling-pointer check reads `each` against every item it has; an
//!   empty list checks nothing inside its template.

use std::path::Path;

use orrery_ext_api::manifest::{ComponentDecl, ExtensionManifest};
use orrery_harness::orrery_cells::{Line, Seg, catalog};
use serde_json::{Value, json};

use crate::args::{Cli, UiCommand};
use crate::cmd::layers;
use crate::exit::{Exit, fail_with};
use crate::style::{self, Report};

/// `orrery ui …`.
pub fn dispatch(cli: &Cli, command: &UiCommand) -> ! {
    let UiCommand::Preview {
        component,
        name,
        data,
        width,
        mono,
        fixture,
        now,
    } = command;
    let found =
        find(cli, component, name.as_deref()).unwrap_or_else(|r| fail_with(Exit::Usage, &r));
    let data = match data {
        Some(p) => read_json(p, "data").unwrap_or_else(|r| fail_with(Exit::Usage, &r)),
        None => json!({}),
    };
    let now = now.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
    });
    let Found {
        id,
        structure,
        schema,
        manifest,
    } = found;

    if let Err(e) = orrery_bind::check_structure(&structure, orrery_proto::CATALOG_IDS) {
        fail_with(
            Exit::Usage,
            &Report::failure(format!("`{id}`: the structure is refused at {e}"))
                .note("fix the structure at that JSON path; the catalog is listed in docs-site/extend/catalog.md"),
        );
    }
    // Only a declared extension (`runtime = "none"`) must declare its actions: a
    // process extension hears every action as `ui/event` (decision 0092 §3).
    if let Some(m) = manifest
        .as_ref()
        .filter(|m| m.runtime == orrery_ext_api::manifest::RuntimeKind::Declared)
    {
        let missing = orrery_harness::missing_actions(&structure, m);
        if let Some(first) = missing.first() {
            fail_with(
                Exit::Usage,
                &Report::failure(format!(
                    "`{id}` names the action{} {} that `{}` does not declare",
                    if missing.len() > 1 { "s" } else { "" },
                    missing.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", "),
                    m.name
                ))
                .note(format!(
                    "add [provides.actions.{first}] with `send = \"…\"` or `command = \"/…\"` to its orrery.toml"
                )),
            );
        }
    }
    let data = match &schema {
        Some(s) => orrery_bind::apply_defaults(s, &data),
        None => data,
    };
    if let Some(s) = &schema
        && let Err(why) = orrery_harness::facades::check_schema(s, &data)
    {
        fail_with(Exit::Usage, &Report::failure(format!("`{id}`: {why}")));
    }
    for (at, pointer) in dangling(&structure, &data) {
        Report::warning(format!(
            "`{id}`: the pointer `{pointer}` resolves to nothing in the data"
        ))
        .note(format!(
            "at `{at}` in the structure; it draws empty. Add it to the data, or fix the pointer"
        ))
        .eprint();
    }
    let node = match orrery_bind::bind_checked(&structure, &data, &orrery_bind::BindCtx::new(now)) {
        Ok(n) => n,
        Err(e) => fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`{id}`: the structure cannot bind this data, at {e}"
            ))
            .note("fix the data the structure reads there, or the structure"),
        ),
    };

    if let Some(path) = fixture {
        let text = scenario(&id, &structure, &data).unwrap_or_else(|r| fail_with(Exit::Kernel, &r));
        if let Err(e) = std::fs::write(path, text) {
            fail_with(
                Exit::Usage,
                &Report::failure(format!("could not write {} ({e})", path.display()))
                    .note("pass a --fixture path in a folder you can write"),
            );
        }
        Report::success(format!("wrote the scenario {}", path.display())).eprint();
    }

    let Some(node) = node else {
        Report::warning(format!(
            "`{id}` is hidden: its root's `visible` is false for this data"
        ))
        .eprint();
        Exit::Ok.exit()
    };
    let colour = !mono && style::enabled();
    let lines = catalog::draw(
        &node,
        &catalog::View::default(),
        false,
        usize::from(*width),
        *mono,
    );
    let mut out = String::new();
    for l in &lines {
        let row = if colour {
            painted(l)
        } else {
            orrery_harness::orrery_cells::plain(l)
        };
        out.push_str(row.trim_end());
        out.push('\n');
    }
    print!("{out}");
    Exit::Ok.exit()
}

/// A component to preview: its name, structure and, from a manifest, its
/// schema and the manifest.
struct Found {
    id: String,
    structure: Value,
    schema: Option<Value>,
    manifest: Option<ExtensionManifest>,
}

fn find(cli: &Cli, component: &str, name: Option<&str>) -> Result<Found, Report> {
    let path = Path::new(component);
    if path.is_file() {
        if path.extension().is_some_and(|e| e == "toml") {
            let manifest = read_manifest(path)?;
            let Some(name) = name else {
                return Err(Report::failure(format!(
                    "{component} is a manifest: say which component"
                ))
                .step(
                    "name one",
                    format!("orrery ui preview {component} --name <name>"),
                )
                .note(format!("it declares: {}", names(&manifest))));
            };
            return from_manifest(manifest, path, name);
        }
        let stem = path
            .file_stem()
            .map_or_else(|| "component".into(), |s| s.to_string_lossy().into_owned());
        return Ok(Found {
            id: format!("preview.{stem}"),
            structure: read_json(path, "structure")?,
            schema: None,
            manifest: None,
        });
    }
    let Some((ext, comp)) = component.split_once('.') else {
        return Err(unknown(component));
    };
    let resolved = layers::resolve(cli);
    for s in orrery_harness::extension_sources(&resolved) {
        let Ok(manifest) = read_manifest(&s.manifest_path) else {
            continue;
        };
        if manifest.name.to_string() == ext {
            return from_manifest(manifest, &s.manifest_path, comp);
        }
    }
    Err(unknown(component))
}

fn unknown(component: &str) -> Report {
    Report::failure(format!(
        "unknown component `{component}`: no such file, and no installed extension declares it"
    ))
    .step(
        "preview a structure file",
        "orrery ui preview ./structure.json --data data.json",
    )
    .step(
        "or one from a manifest",
        "orrery ui preview ./orrery.toml --name <name>",
    )
    .step("or see what is installed", "orrery ext list")
}

fn names(m: &ExtensionManifest) -> String {
    let n: Vec<&str> = m
        .provides
        .components
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    if n.is_empty() {
        "no components".into()
    } else {
        n.join(", ")
    }
}

fn from_manifest(manifest: ExtensionManifest, file: &Path, name: &str) -> Result<Found, Report> {
    let ext = manifest.name.to_string();
    let Some(decl) = manifest
        .provides
        .components
        .iter()
        .find(|c| c.name == name)
        .cloned()
    else {
        return Err(Report::failure(format!(
            "unknown component `{ext}.{name}`: {} declares no `{name}`",
            file.display()
        ))
        .note(format!("it declares: {}", names(&manifest))));
    };
    let ComponentDecl {
        structure,
        file: rel,
        schema,
        ..
    } = decl;
    let structure = match (structure, rel) {
        (Some(s), _) => s,
        (None, Some(rel)) => {
            let dir = file.parent().unwrap_or(Path::new("."));
            orrery_harness::facades::Ports::structure_file(dir, &rel)
                .map_err(|why| Report::failure(format!("`{ext}.{name}`: {why}")))?
        }
        (None, None) => {
            return Err(Report::failure(format!(
                "`{ext}.{name}` has neither `structure` nor `file`"
            )));
        }
    };
    Ok(Found {
        id: format!("{ext}.{name}"),
        structure,
        schema,
        manifest: Some(manifest),
    })
}

fn read_manifest(path: &Path) -> Result<ExtensionManifest, Report> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Report::failure(format!("could not read {} ({e})", path.display())))?;
    ExtensionManifest::from_toml_str(&text, path.display().to_string()).map_err(|e| {
        Report::failure(e.to_string()).note("fix the manifest; `orrery ext test <dir>` checks it")
    })
}

fn read_json(path: &Path, what: &str) -> Result<Value, Report> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        Report::failure(format!(
            "could not read the {what} file {} ({e})",
            path.display()
        ))
    })?;
    serde_json::from_str(&text).map_err(|e| {
        Report::failure(format!(
            "the {what} file {} is not valid JSON: {e}",
            path.display()
        ))
        .note("fix the JSON at that line and column")
    })
}

/// Every pointer in `structure` the data does not resolve, with where it is
/// written: `$data` bindings and `${/x}` in strings, `each` templates read
/// against each item.
fn dangling(structure: &Value, data: &Value) -> Vec<(String, String)> {
    fn walk(v: &Value, scope: &Value, at: &str, out: &mut Vec<(String, String)>) {
        let mut miss = |p: &str| {
            let hit = (at.to_owned(), p.to_owned());
            if !out.contains(&hit) {
                out.push(hit);
            }
        };
        match v {
            Value::String(s) => {
                // `$${` is a literal `${`, not a pointer.
                let mut rest = s.replace("$${", "");
                while let Some(i) = rest.find("${") {
                    let Some(end) = rest[i + 2..].find('}') else {
                        break;
                    };
                    let p = &rest[i + 2..i + 2 + end];
                    if scope.pointer(p).is_none() {
                        miss(p);
                    }
                    rest = rest[i + 3 + end..].to_owned();
                }
            }
            Value::Object(m) => {
                if let Some(Value::String(p)) = m.get("$data") {
                    let found = scope.pointer(p);
                    if found.is_none() {
                        miss(p);
                    }
                    if let (Some(each), Some(Value::Array(items))) = (m.get("each"), found) {
                        for item in items {
                            walk(each, item, &format!("{at}/each"), out);
                        }
                    }
                }
                for (k, x) in m {
                    if k != "$data" && k != "each" {
                        walk(x, scope, &format!("{at}/{k}"), out);
                    }
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, scope, &format!("{at}/{i}"), out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(structure, data, "", &mut out);
    out
}

/// A conformance scenario (`harness/clients/conformance/catalog-*.jsonl`):
/// a snapshot with the component in the thread and its data, and the store
/// state it must give, computed by the store every client is held to.
fn scenario(id: &str, structure: &Value, data: &Value) -> Result<String, Report> {
    let (owner, name) = id.split_once('.').unwrap_or(("preview", id));
    let pointer = format!(
        "{}/{}/{}",
        orrery_proto::DATA_ROOT,
        orrery_proto::ui::escape(owner),
        orrery_proto::ui::escape(name)
    );
    let ui = json!({
        "root": "root",
        "nodes": {
            "root": {"type": "layout", "mode": "fullscreen", "children": ["banner", "thread", "input", "footer"]},
            "banner": {"type": "banner", "name": "Orrery", "version": "0.1.0", "logo": "orrery", "workspace": "~/projects/app", "trusted": true},
            "thread": {"type": "thread", "children": ["preview"]},
            "input": {"type": "input", "placeholder": "Type a message, or / for commands", "mode": "prompt", "commands": []},
            "footer": {"type": "footer", "children": ["status"]},
            "status": {"type": "status", "state": "idle", "title": "ready", "since_ms": 0},
            "preview": {"type": "component", "component": id, "data": pointer}
        },
        "components": {id: structure}
    });
    let ev = json!({"seq": 1, "type": "STATE_SNAPSHOT", "snapshot": {"ui": ui, "data": {owner: {name: data}}}});
    let frame: orrery_agui::Frame = serde_json::from_value(ev.clone())
        .map_err(|e| Report::failure(format!("the scenario's snapshot is not a frame ({e})")))?;
    let mut store = orrery_client::store::SurfaceStore::new();
    store.apply(&frame);
    let expect = serde_json::to_string(store.state())
        .map_err(|e| Report::failure(format!("the store state does not serialise ({e})")))?;
    Ok(format!(
        "# {id} - written by `orrery ui preview`: the component `{id}` in the thread, bound to its data\n\
         # under `{pointer}`. To add it to the set, put it in harness/clients/conformance and bump\n\
         # SCENARIO_COUNT in orrery-client and @getorrery/client.\n\
         {{\"ev\":{ev}}}\n{{\"expect\":{expect}}}\n"
    ))
}

/// A line in ANSI-16 SGR.
// shortcut: mirrors orrery-ratatui's ansi-16 paint for the common classes;
// upgrade if preview must match a truecolor theme.
fn painted(l: &Line) -> String {
    let mut o = String::new();
    for s in l {
        let (text, cls) = match s {
            Seg::T(t, c) => (t.clone(), c.as_str()),
            Seg::Spin(c) => ("✻".to_owned(), c.as_str()),
            Seg::Px(_) => ("  ".to_owned(), ""),
            Seg::Blank(w) => (" ".repeat(*w), ""),
        };
        let has = |k: &str| cls.split_whitespace().any(|c| c == k);
        let mut sgr: Vec<&str> = Vec::new();
        for (k, code) in [
            ("d", "2"),
            ("b", "1"),
            ("it", "3"),
            ("u", "4"),
            ("hl2", "4"),
            ("st", "9"),
            ("inv", "7"),
        ] {
            if has(k) {
                sgr.push(code);
            }
        }
        let fg = [
            ("dd", "90"),
            ("ok", "32"),
            ("er", "31"),
            ("at", "33"),
            ("lv", "36"),
            ("ch", "34"),
            ("ac", "35"),
            ("code", "35"),
            ("addb", "32"),
            ("delb", "31"),
        ]
        .iter()
        .rev()
        .find(|(k, _)| has(k))
        .map(|(_, c)| *c);
        let bg = [
            ("sel", "100"),
            ("chip", "100"),
            ("sel2", "47"),
            ("btn", "45"),
            ("hl", "43"),
        ]
        .iter()
        .rev()
        .find(|(k, _)| has(k))
        .map(|(_, c)| *c);
        // On a filled background the text is black, as the TUI draws it.
        let fg = if bg.is_some_and(|b| b != "100") {
            Some("30")
        } else {
            fg
        };
        sgr.extend(fg);
        sgr.extend(bg);
        if sgr.is_empty() {
            o.push_str(&text);
        } else {
            o.push_str(&format!("\x1b[{}m{text}\x1b[0m", sgr.join(";")));
        }
    }
    o
}
